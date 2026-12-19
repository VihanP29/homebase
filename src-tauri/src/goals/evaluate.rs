//! Pure habit frequency evaluation (no database). Every date is a local date
//! in the habit's own time zone, so a DST transition never moves a log to
//! another day or week: days are calendar days, weeks run Monday–Sunday.
//!
//! Wording rule: there is no "missed" or "failed" status. A scheduled day
//! without a log is `open`; a paused day is `paused`; a day the rule does not
//! ask for is `rest`.

use std::collections::BTreeMap;

use jiff::civil::Date;
use serde::Serialize;

use super::Frequency;
use crate::{time, Result};

/// Upper bound on days walked by a streak or history query (about 10 years).
pub const MAX_DAYS: i64 = 3_700;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub frequency: Frequency,
    pub target_count: i64,
    /// Bit 0 = Monday … bit 6 = Sunday (only for `Days`).
    pub weekdays: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DayStatus {
    /// The day's target was reached (any log, for a weekly habit).
    Done,
    /// Logged, but below the day's target.
    Partial,
    /// A scheduled day with no log yet.
    Open,
    /// Not a day the rule asks for.
    Rest,
    /// Inside a pause: never counted against the habit.
    Paused,
    /// Before the habit existed.
    Before,
    Future,
}

/// Local days covered by pauses, as inclusive ranges.
#[derive(Debug, Clone, Default)]
pub struct Pauses(pub Vec<(Date, Date)>);

impl Pauses {
    pub fn contains(&self, date: Date) -> bool {
        self.0.iter().any(|(from, to)| *from <= date && date <= *to)
    }
}

pub fn weekday_bit(date: Date) -> u8 {
    1 << (date.weekday().to_monday_zero_offset() as u8)
}

/// Monday of the date's week.
pub fn week_start(date: Date) -> Result<Date> {
    let offset = i64::from(date.weekday().to_monday_zero_offset());
    time::add_days(date, -offset)
}

pub fn is_scheduled(rule: &Rule, date: Date) -> bool {
    match rule.frequency {
        Frequency::Daily | Frequency::Weekly => true,
        Frequency::Days => rule.weekdays & weekday_bit(date) != 0,
    }
}

pub struct Context<'a> {
    pub rule: Rule,
    pub counts: &'a BTreeMap<Date, i64>,
    pub today: Date,
    /// The local day the habit was created.
    pub start: Date,
    pub pauses: &'a Pauses,
}

impl Context<'_> {
    pub fn count(&self, date: Date) -> i64 {
        self.counts.get(&date).copied().unwrap_or(0)
    }

    pub fn day_status(&self, date: Date) -> DayStatus {
        if date > self.today {
            return DayStatus::Future;
        }
        let count = self.count(date);
        let daily_target = match self.rule.frequency {
            Frequency::Weekly => 1,
            _ => self.rule.target_count,
        };
        if count >= daily_target {
            return DayStatus::Done;
        }
        if count > 0 {
            return DayStatus::Partial;
        }
        if self.pauses.contains(date) {
            return DayStatus::Paused;
        }
        if date < self.start {
            return DayStatus::Before;
        }
        if self.rule.frequency == Frequency::Weekly || !is_scheduled(&self.rule, date) {
            return DayStatus::Rest;
        }
        DayStatus::Open
    }

    /// Completions logged in the week starting `monday`.
    pub fn week_count(&self, monday: Date) -> Result<i64> {
        let end = time::add_days(monday, 7)?;
        Ok(self.counts.range(monday..end).map(|(_, count)| count).sum())
    }

    fn week_has_pause(&self, monday: Date) -> Result<bool> {
        for offset in 0..7 {
            if self.pauses.contains(time::add_days(monday, offset)?) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Consecutive met days (daily, chosen weekdays) or weeks (weekly) up to
    /// today. The current day or week still in progress never breaks it, and
    /// paused or rest days are skipped rather than counted.
    pub fn streak(&self) -> Result<u32> {
        let mut streak = 0;
        if self.rule.frequency == Frequency::Weekly {
            let current = week_start(self.today)?;
            let first = week_start(self.start)?;
            let mut monday = current;
            for _ in 0..(MAX_DAYS / 7) {
                if monday < first && self.week_count(monday)? == 0 {
                    break;
                }
                if self.week_count(monday)? >= self.rule.target_count {
                    streak += 1;
                } else if monday != current && !self.week_has_pause(monday)? {
                    break;
                }
                monday = time::add_days(monday, -7)?;
            }
            return Ok(streak);
        }
        let mut date = self.today;
        for _ in 0..MAX_DAYS {
            match self.day_status(date) {
                DayStatus::Done if is_scheduled(&self.rule, date) => streak += 1,
                // An extra log on a rest day neither adds nor breaks.
                DayStatus::Done | DayStatus::Rest | DayStatus::Paused => {}
                DayStatus::Before => break,
                DayStatus::Partial | DayStatus::Open if date == self.today => {}
                DayStatus::Partial | DayStatus::Open | DayStatus::Future => break,
            }
            date = time::add_days(date, -1)?;
        }
        Ok(streak)
    }

    /// Whether a day still asks for a log (for reminders and the widget).
    /// Pauses are the caller's concern: an active habit is due on the day it
    /// was resumed, even though that day also counts as paused in history.
    pub fn due_on(&self, date: Date) -> Result<bool> {
        if !is_scheduled(&self.rule, date) {
            return Ok(false);
        }
        Ok(match self.rule.frequency {
            Frequency::Weekly => self.week_count(week_start(date)?)? < self.rule.target_count,
            _ => self.count(date) < self.rule.target_count,
        })
    }
}

/// The weekday mask is non-empty and within the seven days.
pub fn valid_mask(mask: i64) -> bool {
    (1..=127).contains(&mask)
}

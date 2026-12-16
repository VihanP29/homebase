//! Recurrence rules for tasks: a handwritten subset of RFC 5545 (M2 plan).
//!
//! Rules produce local calendar dates only, so DST never moves an
//! occurrence. Supported: DAILY, WEEKLY with weekdays, MONTHLY by day of month,
//! YEARLY by month and day; INTERVAL, COUNT and UNTIL.
//!
//! Policy: a monthly or yearly day that does not exist in a period (the 31st
//! in April, February 29 in a common year) falls on that period's last day,
//! so "every month on the 31st" means "on the last day" in shorter months.
//! COUNT counts rule dates from the start date, including dates that were
//! never materialized.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{time, AppError, Result};

pub const MAX_INTERVAL: u16 = 365;
pub const MAX_COUNT: u32 = 1000;
/// Weekday bits, Monday = 1 ... Sunday = 64.
pub const ALL_WEEKDAYS: u8 = 0b111_1111;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Frequency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }

    pub fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "daily" => Self::Daily,
            "weekly" => Self::Weekly,
            "monthly" => Self::Monthly,
            "yearly" => Self::Yearly,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

/// A rule as stored and exchanged. Dates are `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleSpec {
    pub frequency: Frequency,
    #[serde(default = "one")]
    pub interval: u16,
    /// Weekly only: bitmask, Monday = 1 ... Sunday = 64.
    #[serde(default)]
    pub weekdays: u8,
    /// Monthly and yearly: 1–31.
    #[serde(default)]
    pub month_day: Option<u8>,
    /// Yearly: 1–12.
    #[serde(default)]
    pub month: Option<u8>,
    pub start_date: String,
    #[serde(default)]
    pub until_date: Option<String>,
    #[serde(default)]
    pub count: Option<u32>,
}

fn one() -> u16 {
    1
}

/// A validated rule ready for date generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub frequency: Frequency,
    pub interval: i64,
    pub weekdays: u8,
    pub month_day: i8,
    pub month: i8,
    pub start: Date,
    pub until: Option<Date>,
    pub count: Option<u32>,
}

impl RuleSpec {
    pub fn validate(&self) -> Result<Rule> {
        if !(1..=MAX_INTERVAL).contains(&self.interval) {
            return Err(AppError::validation("interval"));
        }
        let start = time::date(&self.start_date, "startDate")?;
        let until = match &self.until_date {
            Some(value) => {
                let until = time::date(value, "untilDate")?;
                if until < start {
                    return Err(AppError::validation("untilDate"));
                }
                Some(until)
            }
            None => None,
        };
        if let Some(count) = self.count {
            if !(1..=MAX_COUNT).contains(&count) {
                return Err(AppError::validation("count"));
            }
        }
        let weekly = self.frequency == Frequency::Weekly;
        if weekly != (self.weekdays != 0) || self.weekdays > ALL_WEEKDAYS {
            return Err(AppError::validation("weekdays"));
        }
        let by_day = matches!(self.frequency, Frequency::Monthly | Frequency::Yearly);
        let month_day = match self.month_day {
            Some(day @ 1..=31) if by_day => day,
            None if !by_day => 0,
            _ => return Err(AppError::validation("monthDay")),
        };
        let yearly = self.frequency == Frequency::Yearly;
        let month = match self.month {
            Some(month @ 1..=12) if yearly => month,
            None if !yearly => 0,
            _ => return Err(AppError::validation("month")),
        };
        if yearly && month_day > days_in(2024, month as i8) as u8 {
            // February 30 never exists, even in a leap year.
            return Err(AppError::validation("monthDay"));
        }
        Ok(Rule {
            frequency: self.frequency,
            interval: i64::from(self.interval),
            weekdays: self.weekdays,
            month_day: month_day as i8,
            month: month as i8,
            start,
            until,
            count: self.count,
        })
    }
}

/// Days since 1970-01-01 (proleptic Gregorian), for date differences.
pub fn day_number(date: Date) -> i64 {
    let (y, m, d) = (
        i64::from(date.year()),
        i64::from(date.month()),
        i64::from(date.day()),
    );
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in(year: i16, month: i8) -> i8 {
    Date::new(year, month, 1)
        .map(|date| date.days_in_month())
        .unwrap_or(28)
}

/// Monday-zero weekday offset.
fn weekday(date: Date) -> i64 {
    i64::from(date.weekday().to_monday_zero_offset())
}

/// The `month_day` of `(year, month)`, clamped to the month's last day.
fn clamped(year: i64, month: i64, day: i8) -> Option<Date> {
    let year = i16::try_from(year).ok()?;
    let month = i8::try_from(month).ok()?;
    let last = days_in(year, month);
    Date::new(year, month, day.min(last)).ok()
}

impl Rule {
    /// Rule dates in period `period` (ascending), not yet filtered by start.
    fn period(&self, period: i64) -> Vec<Date> {
        let step = period * self.interval;
        match self.frequency {
            Frequency::Daily => time::add_days(self.start, step).into_iter().collect(),
            Frequency::Weekly => {
                let Ok(monday) = time::add_days(self.start, -weekday(self.start) + step * 7) else {
                    return Vec::new();
                };
                (0..7)
                    .filter(|day| self.weekdays & (1 << day) != 0)
                    .filter_map(|day| time::add_days(monday, day).ok())
                    .collect()
            }
            Frequency::Monthly => {
                let months =
                    i64::from(self.start.year()) * 12 + i64::from(self.start.month()) - 1 + step;
                clamped(
                    months.div_euclid(12),
                    months.rem_euclid(12) + 1,
                    self.month_day,
                )
                .into_iter()
                .collect()
            }
            Frequency::Yearly => clamped(
                i64::from(self.start.year()) + step,
                i64::from(self.month),
                self.month_day,
            )
            .into_iter()
            .collect(),
        }
    }

    /// First period that can contain a date after `after` (counting from 0).
    fn first_period_after(&self, after: Date) -> i64 {
        if after < self.start {
            return 0;
        }
        let elapsed = match self.frequency {
            Frequency::Daily => day_number(after) - day_number(self.start),
            Frequency::Weekly => {
                (day_number(after) - weekday(after) - day_number(self.start) + weekday(self.start))
                    / 7
            }
            Frequency::Monthly => {
                (i64::from(after.year()) - i64::from(self.start.year())) * 12
                    + i64::from(after.month())
                    - i64::from(self.start.month())
            }
            Frequency::Yearly => i64::from(after.year()) - i64::from(self.start.year()),
        };
        (elapsed / self.interval).max(0)
    }

    /// Rule dates `d` with `after < d <= through`, ascending, at most `limit`.
    /// `after = None` starts at the rule's start date.
    pub fn dates_between(&self, after: Option<Date>, through: Date, limit: usize) -> Vec<Date> {
        let mut out = Vec::new();
        let last = match self.until {
            Some(until) if until < through => until,
            _ => through,
        };
        if last < self.start || limit == 0 {
            return out;
        }
        // With COUNT, the index of each date matters: walk from the start
        // (bounded by MAX_COUNT dates). Otherwise jump close to `after`.
        let mut period = match (self.count, after) {
            (None, Some(after)) => self.first_period_after(after),
            _ => 0,
        };
        let mut seen: u32 = 0;
        // Each period yields at least one date, except monthly/yearly never
        // skip (clamping), so this bound only guards against bugs.
        for _ in 0..200_000 {
            let dates = self.period(period);
            if dates.is_empty() {
                break;
            }
            for date in dates {
                if date < self.start {
                    continue;
                }
                if date > last {
                    return out;
                }
                seen += 1;
                if self.count.is_some_and(|count| seen > count) {
                    return out;
                }
                if after.is_none_or(|after| date > after) {
                    out.push(date);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
            period += 1;
        }
        out
    }

    /// The first rule date after `after`, if the rule has one.
    pub fn next_after(&self, after: Date) -> Option<Date> {
        let horizon = time::add_days(after, 366 * i64::from(MAX_INTERVAL) + 400).ok()?;
        self.dates_between(Some(after), horizon, 1).pop()
    }

    /// Whether `date` is one of the rule's dates.
    pub fn includes(&self, date: Date) -> bool {
        let Ok(before) = time::add_days(date, -1) else {
            return false;
        };
        self.dates_between(Some(before), date, 1).first() == Some(&date)
    }
}

/// What one materialization pass should create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub dates: Vec<Date>,
    /// New `materialized_through` value.
    pub through: Date,
}

/// Bounded materialization (pure). Considers rule dates after `cursor`
/// (the previous `materialized_through`) through `today + horizon_days`:
/// - dates before today are not back-filled, except the most recent one, so
///   work missed while Homebase was closed shows up once as overdue instead
///   of flooding the list;
/// - when `has_upcoming` is false and the window holds no date from today
///   on, the next rule date is added even beyond the window (a monthly or
///   yearly series always shows its next occurrence);
/// - at most `max_new` dates are returned; the cursor stops at the last one
///   so the remainder is picked up by the next pass.
pub fn plan(
    rule: &Rule,
    cursor: Option<Date>,
    today: Date,
    horizon_days: i64,
    has_upcoming: bool,
    max_new: usize,
) -> Result<Plan> {
    let window_end = time::add_days(today, horizon_days)?;
    let mut through = cursor.map_or(window_end, |cursor| cursor.max(window_end));
    let candidates = rule.dates_between(cursor, window_end, 10_000);
    let mut dates: Vec<Date> = Vec::new();
    if let Some(missed) = candidates.iter().rev().find(|date| **date < today) {
        dates.push(*missed);
    }
    dates.extend(candidates.iter().filter(|date| **date >= today));
    if !has_upcoming && !dates.iter().any(|date| *date >= today) {
        let from = cursor.map_or(window_end, |cursor| cursor.max(window_end));
        if let Some(next) = rule.next_after(from) {
            dates.push(next);
            through = next;
        }
    }
    if dates.len() > max_new {
        dates.truncate(max_new);
        if let Some(last) = dates.last() {
            through = *last;
        }
    }
    Ok(Plan { dates, through })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(value: &str) -> Date {
        time::date(value, "d").unwrap()
    }

    fn spec(frequency: Frequency, start: &str) -> RuleSpec {
        RuleSpec {
            frequency,
            interval: 1,
            weekdays: 0,
            month_day: None,
            month: None,
            start_date: start.into(),
            until_date: None,
            count: None,
        }
    }

    fn list(rule: &Rule, through: &str) -> Vec<String> {
        rule.dates_between(None, d(through), 100)
            .into_iter()
            .map(time::format_date)
            .collect()
    }

    #[test]
    fn daily_rules_honor_interval_count_and_until() {
        let mut every_other = spec(Frequency::Daily, "2027-01-30");
        every_other.interval = 2;
        let rule = every_other.validate().unwrap();
        assert_eq!(
            list(&rule, "2027-02-05"),
            ["2027-01-30", "2027-02-01", "2027-02-03", "2027-02-05"]
        );
        every_other.count = Some(2);
        assert_eq!(
            list(&every_other.validate().unwrap(), "2027-03-01"),
            ["2027-01-30", "2027-02-01"]
        );
        every_other.count = None;
        every_other.until_date = Some("2027-02-02".into());
        assert_eq!(
            list(&every_other.validate().unwrap(), "2027-03-01"),
            ["2027-01-30", "2027-02-01"]
        );
    }

    #[test]
    fn weekly_rules_use_weekday_masks_from_the_start_week() {
        // 2027-01-13 is a Wednesday. Mondays and Wednesdays (1 | 4).
        let mut weekly = spec(Frequency::Weekly, "2027-01-13");
        weekly.weekdays = 0b101;
        let rule = weekly.validate().unwrap();
        assert_eq!(
            list(&rule, "2027-01-25"),
            ["2027-01-13", "2027-01-18", "2027-01-20", "2027-01-25"]
        );
        weekly.interval = 2;
        let rule = weekly.validate().unwrap();
        assert_eq!(
            list(&rule, "2027-02-10"),
            [
                "2027-01-13",
                "2027-01-25",
                "2027-01-27",
                "2027-02-08",
                "2027-02-10"
            ]
        );
        // Jumping ahead without COUNT gives the same dates as walking.
        assert_eq!(
            rule.dates_between(Some(d("2027-01-26")), d("2027-02-10"), 10),
            vec![d("2027-01-27"), d("2027-02-08"), d("2027-02-10")]
        );
        assert!(rule.includes(d("2027-02-08")));
        assert!(!rule.includes(d("2027-02-01")));
    }

    #[test]
    fn monthly_and_yearly_days_clamp_to_the_last_day() {
        let mut monthly = spec(Frequency::Monthly, "2027-01-31");
        monthly.month_day = Some(31);
        let rule = monthly.validate().unwrap();
        assert_eq!(
            list(&rule, "2027-05-01"),
            ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"]
        );
        let mut yearly = spec(Frequency::Yearly, "2028-02-29");
        yearly.month = Some(2);
        yearly.month_day = Some(29);
        let rule = yearly.validate().unwrap();
        assert_eq!(
            list(&rule, "2032-03-01"),
            [
                "2028-02-29",
                "2029-02-28",
                "2030-02-28",
                "2031-02-28",
                "2032-02-29"
            ]
        );
        // A monthly day earlier than the start day begins next month.
        let mut later = spec(Frequency::Monthly, "2027-01-20");
        later.month_day = Some(5);
        assert_eq!(
            list(&later.validate().unwrap(), "2027-03-10"),
            ["2027-02-05", "2027-03-05"]
        );
        assert_eq!(rule.next_after(d("2032-02-29")), Some(d("2033-02-28")));
    }

    #[test]
    fn rejects_invalid_rules() {
        let field = |spec: RuleSpec| spec.validate().unwrap_err().field;
        let mut bad = spec(Frequency::Weekly, "2027-01-13");
        assert_eq!(field(bad.clone()), Some("weekdays"));
        bad.weekdays = 0b1000_0000;
        assert_eq!(field(bad.clone()), Some("weekdays"));
        let mut daily = spec(Frequency::Daily, "2027-01-13");
        daily.interval = 0;
        assert_eq!(field(daily.clone()), Some("interval"));
        daily.interval = 1;
        daily.weekdays = 1;
        assert_eq!(field(daily.clone()), Some("weekdays"));
        daily.weekdays = 0;
        daily.until_date = Some("2027-01-12".into());
        assert_eq!(field(daily.clone()), Some("untilDate"));
        daily.until_date = None;
        daily.count = Some(0);
        assert_eq!(field(daily.clone()), Some("count"));
        daily.count = None;
        daily.month_day = Some(3);
        assert_eq!(field(daily), Some("monthDay"));
        let mut monthly = spec(Frequency::Monthly, "2027-01-13");
        assert_eq!(field(monthly.clone()), Some("monthDay"));
        monthly.month_day = Some(32);
        assert_eq!(field(monthly), Some("monthDay"));
        let mut yearly = spec(Frequency::Yearly, "2027-01-13");
        yearly.month_day = Some(30);
        assert_eq!(field(yearly.clone()), Some("month"));
        yearly.month = Some(2);
        assert_eq!(field(yearly), Some("monthDay"));
        let mut start = spec(Frequency::Daily, "2027-02-30");
        assert_eq!(field(start.clone()), Some("startDate"));
        start.start_date = "2027-02-28".into();
        assert!(start.validate().is_ok());
    }

    #[test]
    fn plans_are_bounded_and_back_fill_only_the_latest_missed_date() {
        let rule = spec(Frequency::Daily, "2027-01-01").validate().unwrap();
        // First pass on 2027-01-10: 01-09 is the latest missed date.
        let first = plan(&rule, None, d("2027-01-10"), 3, false, 50).unwrap();
        assert_eq!(
            first.dates,
            vec![
                d("2027-01-09"),
                d("2027-01-10"),
                d("2027-01-11"),
                d("2027-01-12"),
                d("2027-01-13")
            ]
        );
        assert_eq!(first.through, d("2027-01-13"));
        // The same day again creates nothing (idempotent).
        let again = plan(&rule, Some(first.through), d("2027-01-10"), 3, true, 50).unwrap();
        assert!(again.dates.is_empty());
        assert_eq!(again.through, d("2027-01-13"));
        // A cap stops the cursor at the last planned date.
        let capped = plan(&rule, None, d("2027-01-10"), 3, false, 2).unwrap();
        assert_eq!(capped.dates.len(), 2);
        assert_eq!(capped.through, d("2027-01-10"));
    }

    #[test]
    fn plans_always_include_the_next_occurrence_of_sparse_rules() {
        let mut monthly = spec(Frequency::Monthly, "2027-01-15");
        monthly.month_day = Some(15);
        let rule = monthly.validate().unwrap();
        let first = plan(&rule, None, d("2027-01-16"), 7, false, 50).unwrap();
        // 01-15 was missed (kept once); 02-15 is beyond the window but next.
        assert_eq!(first.dates, vec![d("2027-01-15"), d("2027-02-15")]);
        assert_eq!(first.through, d("2027-02-15"));
        let later = plan(&rule, Some(first.through), d("2027-01-20"), 7, true, 50).unwrap();
        assert!(later.dates.is_empty());
        // A finished rule plans nothing.
        let mut once = spec(Frequency::Daily, "2027-01-01");
        once.count = Some(1);
        let rule = once.validate().unwrap();
        let done = plan(&rule, Some(d("2027-01-01")), d("2027-03-01"), 7, false, 50).unwrap();
        assert!(done.dates.is_empty());
    }

    #[test]
    fn day_numbers_match_the_calendar() {
        assert_eq!(day_number(d("1970-01-01")), 0);
        assert_eq!(day_number(d("2000-03-01")) - day_number(d("2000-02-28")), 2);
        assert_eq!(day_number(d("2027-03-15")) - day_number(d("2027-03-14")), 1);
    }
}

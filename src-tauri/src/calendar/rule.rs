//! Event recurrence: the RRULE subset the brief needs (M2_PLAN rules).
//!
//! Supported: `FREQ=DAILY|WEEKLY|MONTHLY|YEARLY`, `INTERVAL`, `COUNT`,
//! `UNTIL` (an inclusive local date) and, for WEEKLY, `BYDAY` with plain
//! weekday codes. MONTHLY repeats on the start's day of month and skips
//! months without it (RFC 5545); YEARLY repeats on the start's month and day
//! (29 February only in leap years). Weeks start on Monday.
//!
//! Expansion works on local dates only. The caller resolves each date's wall
//! time in the event's zone (`time.rs`), so a 09:00 series stays at 09:00
//! across DST. Expansion is bounded: callers pass a window and every loop has
//! a hard iteration cap.

use serde::{Deserialize, Serialize};

use crate::{AppError, Result};

pub const MAX_INTERVAL: u32 = 365;
pub const MAX_COUNT: u32 = 1000;
/// Safety bound on loop iterations for any single expansion.
const MAX_ITERATIONS: u32 = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Frequency {
    fn code(self) -> &'static str {
        match self {
            Self::Daily => "DAILY",
            Self::Weekly => "WEEKLY",
            Self::Monthly => "MONTHLY",
            Self::Yearly => "YEARLY",
        }
    }
}

pub const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

/// Structured rule, as sent by the client and stored canonically as RRULE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recurrence {
    pub frequency: Frequency,
    #[serde(default = "one")]
    pub interval: u32,
    /// WEEKLY only: weekday codes `MO`..`SU`. Empty means the start's weekday.
    #[serde(default)]
    pub by_day: Vec<String>,
    #[serde(default)]
    pub count: Option<u32>,
    /// Last local date (inclusive) an occurrence may start on.
    #[serde(default)]
    pub until: Option<String>,
}

fn one() -> u32 {
    1
}

/// Proleptic Gregorian civil date as a day number (days since 1970-01-01).
pub type DayNumber = i64;

/// Days since 1970-01-01 (H. Hinnant's `days_from_civil`).
pub fn day_number(year: i64, month: i64, day: i64) -> DayNumber {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`day_number`].
pub fn civil(number: DayNumber) -> (i64, i64, i64) {
    let z = number + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Monday = 0 … Sunday = 6.
pub fn weekday(number: DayNumber) -> i64 {
    (number + 3).rem_euclid(7)
}

pub fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(year) => 29,
        _ => 28,
    }
}

/// Parses `YYYY-MM-DD` (already validated elsewhere or here).
pub fn parse_date(value: &str) -> Option<DayNumber> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = value[0..4].parse().ok()?;
    let month: i64 = value[5..7].parse().ok()?;
    let day: i64 = value[8..10].parse().ok()?;
    if year < 1 || !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some(day_number(year, month, day))
}

pub fn format_date(number: DayNumber) -> String {
    let (year, month, day) = civil(number);
    format!("{year:04}-{month:02}-{day:02}")
}

fn weekday_index(code: &str) -> Option<i64> {
    WEEKDAYS
        .iter()
        .position(|day| *day == code)
        .map(|index| index as i64)
}

/// A validated rule bound to its series start date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub frequency: Frequency,
    pub interval: u32,
    /// Sorted Monday-first weekday indexes (WEEKLY only, never empty).
    pub by_day: Vec<i64>,
    pub count: Option<u32>,
    pub until: Option<DayNumber>,
}

impl Rule {
    /// Validates a client rule for a series starting on `start`.
    pub fn from_recurrence(input: &Recurrence, start: DayNumber) -> Result<Self> {
        if !(1..=MAX_INTERVAL).contains(&input.interval) {
            return Err(AppError::validation("recurrence.interval"));
        }
        let mut by_day = Vec::new();
        for code in &input.by_day {
            let index = weekday_index(code).ok_or(AppError::validation("recurrence.byDay"))?;
            if !by_day.contains(&index) {
                by_day.push(index);
            }
        }
        if input.frequency != Frequency::Weekly && !by_day.is_empty() {
            return Err(AppError::validation("recurrence.byDay"));
        }
        if input.frequency == Frequency::Weekly && by_day.is_empty() {
            by_day.push(weekday(start));
        }
        by_day.sort_unstable();
        if let Some(count) = input.count {
            if !(1..=MAX_COUNT).contains(&count) {
                return Err(AppError::validation("recurrence.count"));
            }
        }
        let until = match &input.until {
            Some(value) => {
                let until = parse_date(value).ok_or(AppError::validation("recurrence.until"))?;
                if until < start {
                    return Err(AppError::validation("recurrence.until"));
                }
                Some(until)
            }
            None => None,
        };
        if until.is_some() && input.count.is_some() {
            return Err(AppError::validation("recurrence.count"));
        }
        Ok(Self {
            frequency: input.frequency,
            interval: input.interval,
            by_day,
            count: input.count,
            until,
        })
    }

    pub fn to_recurrence(&self) -> Recurrence {
        Recurrence {
            frequency: self.frequency,
            interval: self.interval,
            by_day: if self.frequency == Frequency::Weekly {
                self.by_day
                    .iter()
                    .map(|index| WEEKDAYS[*index as usize].to_owned())
                    .collect()
            } else {
                Vec::new()
            },
            count: self.count,
            until: self.until.map(format_date),
        }
    }

    /// Canonical stored form, e.g. `FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;COUNT=6`.
    /// `UNTIL` is stored as a local date `YYYYMMDD`.
    pub fn to_rrule(&self) -> String {
        let mut text = format!("FREQ={};INTERVAL={}", self.frequency.code(), self.interval);
        if self.frequency == Frequency::Weekly {
            let days: Vec<&str> = self
                .by_day
                .iter()
                .map(|index| WEEKDAYS[*index as usize])
                .collect();
            text.push_str(";BYDAY=");
            text.push_str(&days.join(","));
        }
        if let Some(count) = self.count {
            text.push_str(&format!(";COUNT={count}"));
        }
        if let Some(until) = self.until {
            text.push_str(";UNTIL=");
            text.push_str(&format_date(until).replace('-', ""));
        }
        text
    }

    /// Parses the canonical stored form written by [`Rule::to_rrule`].
    pub fn from_rrule(text: &str) -> Option<Self> {
        let mut frequency = None;
        let mut interval = 1;
        let mut by_day = Vec::new();
        let mut count = None;
        let mut until = None;
        for part in text.split(';') {
            let (key, value) = part.split_once('=')?;
            match key {
                "FREQ" => {
                    frequency = Some(match value {
                        "DAILY" => Frequency::Daily,
                        "WEEKLY" => Frequency::Weekly,
                        "MONTHLY" => Frequency::Monthly,
                        "YEARLY" => Frequency::Yearly,
                        _ => return None,
                    })
                }
                "INTERVAL" => interval = value.parse().ok()?,
                "BYDAY" => {
                    for code in value.split(',') {
                        by_day.push(weekday_index(code)?);
                    }
                }
                "COUNT" => count = Some(value.parse().ok()?),
                "UNTIL" if value.len() == 8 => {
                    until = Some(parse_date(&format!(
                        "{}-{}-{}",
                        &value[0..4],
                        &value[4..6],
                        &value[6..8]
                    ))?)
                }
                _ => return None,
            }
        }
        by_day.sort_unstable();
        Some(Self {
            frequency: frequency?,
            interval,
            by_day,
            count,
            until,
        })
    }

    /// Same pattern with weekdays rotated by `days` (moving a whole series).
    pub fn shifted(&self, days: i64) -> Self {
        let mut next = self.clone();
        if self.frequency == Frequency::Weekly {
            next.by_day = self
                .by_day
                .iter()
                .map(|day| (day + days).rem_euclid(7))
                .collect();
            next.by_day.sort_unstable();
            next.by_day.dedup();
        }
        if let Some(until) = self.until {
            next.until = Some(until + days);
        }
        next
    }

    /// Original start dates of occurrences in `[from, to)`, in order, for a
    /// series starting on `start`. At most `limit` dates.
    pub fn dates(
        &self,
        start: DayNumber,
        from: DayNumber,
        to: DayNumber,
        limit: usize,
    ) -> Vec<DayNumber> {
        let mut output = Vec::new();
        let last = match self.until {
            Some(until) => to.min(until + 1),
            None => to,
        };
        if last <= from.max(start) {
            return output;
        }
        self.walk(start, from, |date| {
            if date >= last {
                return false;
            }
            if date >= from {
                output.push(date);
            }
            output.len() < limit
        });
        output
    }

    /// Whether `date` is an occurrence start date of the series.
    pub fn includes(&self, start: DayNumber, date: DayNumber) -> bool {
        self.dates(start, date, date + 1, 1).first() == Some(&date)
    }

    /// Number of occurrences starting before `date`.
    pub fn count_before(&self, start: DayNumber, date: DayNumber) -> u32 {
        let mut count = 0;
        self.walk(start, start, |candidate| {
            if candidate >= date || self.until.is_some_and(|until| candidate > until) {
                return false;
            }
            count += 1;
            true
        });
        count
    }

    /// Start date of the last occurrence, or `None` for an unbounded series.
    pub fn last_date(&self, start: DayNumber) -> Option<DayNumber> {
        if self.count.is_none() {
            return self.until;
        }
        let mut last = None;
        self.walk(start, start, |date| {
            if self.until.is_some_and(|until| date > until) {
                return false;
            }
            last = Some(date);
            true
        });
        last
    }

    /// Visits occurrence dates in order (respecting COUNT, not UNTIL) until
    /// `visit` returns false. When there is no COUNT, periods before `hint`
    /// are skipped arithmetically so old series stay cheap.
    fn walk(&self, start: DayNumber, hint: DayNumber, mut visit: impl FnMut(DayNumber) -> bool) {
        let interval = i64::from(self.interval);
        let limit = self.count.map_or(u32::MAX, |count| count);
        let mut emitted: u32 = 0;
        let mut emit = |date: DayNumber, emitted: &mut u32| -> bool {
            if *emitted >= limit {
                return false;
            }
            *emitted += 1;
            visit(date)
        };
        let skip = self.count.is_none() && hint > start;
        match self.frequency {
            Frequency::Daily => {
                let mut k = if skip { (hint - start) / interval } else { 0 };
                for _ in 0..MAX_ITERATIONS {
                    if !emit(start + k * interval, &mut emitted) {
                        return;
                    }
                    k += 1;
                }
            }
            Frequency::Weekly => {
                let week0 = start - weekday(start);
                let step = 7 * interval;
                let mut period = if skip {
                    ((hint - week0) / step - 1).max(0)
                } else {
                    0
                };
                for _ in 0..MAX_ITERATIONS {
                    let week = week0 + period * step;
                    for day in &self.by_day {
                        let date = week + day;
                        if date >= start && !emit(date, &mut emitted) {
                            return;
                        }
                    }
                    period += 1;
                }
            }
            Frequency::Monthly => {
                let (year, month, day) = civil(start);
                let base = year * 12 + (month - 1);
                let mut period = if skip {
                    let (hy, hm, _) = civil(hint);
                    ((hy * 12 + hm - 1 - base) / interval - 1).max(0)
                } else {
                    0
                };
                for _ in 0..MAX_ITERATIONS {
                    let index = base + period * interval;
                    let (y, m) = (index.div_euclid(12), index.rem_euclid(12) + 1);
                    if day <= days_in_month(y, m) && !emit(day_number(y, m, day), &mut emitted) {
                        return;
                    }
                    period += 1;
                }
            }
            Frequency::Yearly => {
                let (year, month, day) = civil(start);
                let mut period = if skip {
                    let (hy, _, _) = civil(hint);
                    ((hy - year) / interval - 1).max(0)
                } else {
                    0
                };
                for _ in 0..MAX_ITERATIONS {
                    let y = year + period * interval;
                    if day <= days_in_month(y, month)
                        && !emit(day_number(y, month, day), &mut emitted)
                    {
                        return;
                    }
                    period += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(value: &str) -> DayNumber {
        parse_date(value).unwrap()
    }

    fn rule(json: serde_json::Value, start: &str) -> Rule {
        let input: Recurrence = serde_json::from_value(json).unwrap();
        Rule::from_recurrence(&input, d(start)).unwrap()
    }

    fn dates(rule: &Rule, start: &str, from: &str, to: &str) -> Vec<String> {
        rule.dates(d(start), d(from), d(to), 500)
            .into_iter()
            .map(format_date)
            .collect()
    }

    #[test]
    fn civil_day_numbers_round_trip() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(weekday(0), 3, "1970-01-01 was a Thursday");
        for number in [-800_000, -1, 0, 59, 11_016, 20_000, 2_000_000] {
            let (y, m, day) = civil(number);
            assert_eq!(day_number(y, m, day), number);
        }
        assert_eq!(format_date(d("2028-02-29")), "2028-02-29");
        assert!(parse_date("2027-02-29").is_none());
        assert!(parse_date("2027-13-01").is_none());
        assert_eq!(weekday(d("2027-01-11")), 0, "a Monday");
    }

    #[test]
    fn daily_weekly_monthly_yearly() {
        let daily = rule(
            serde_json::json!({"frequency": "daily", "interval": 2, "count": 4}),
            "2027-01-01",
        );
        assert_eq!(
            dates(&daily, "2027-01-01", "2026-12-01", "2027-02-01"),
            ["2027-01-01", "2027-01-03", "2027-01-05", "2027-01-07"]
        );
        let weekly = rule(
            serde_json::json!({"frequency": "weekly", "byDay": ["WE", "MO"], "until": "2027-01-27"}),
            "2027-01-13",
        );
        assert_eq!(weekly.by_day, vec![0, 2]);
        assert_eq!(
            dates(&weekly, "2027-01-13", "2027-01-01", "2027-03-01"),
            [
                "2027-01-13",
                "2027-01-18",
                "2027-01-20",
                "2027-01-25",
                "2027-01-27"
            ]
        );
        let biweekly = rule(
            serde_json::json!({"frequency": "weekly", "interval": 2}),
            "2027-01-13",
        );
        assert_eq!(biweekly.by_day, vec![2]);
        assert_eq!(
            dates(&biweekly, "2027-01-13", "2027-02-01", "2027-03-01"),
            ["2027-02-10", "2027-02-24"]
        );
        let monthly = rule(serde_json::json!({"frequency": "monthly"}), "2027-01-31");
        assert_eq!(
            dates(&monthly, "2027-01-31", "2027-01-01", "2027-06-01"),
            ["2027-01-31", "2027-03-31", "2027-05-31"],
            "months without day 31 are skipped"
        );
        let yearly = rule(serde_json::json!({"frequency": "yearly"}), "2028-02-29");
        assert_eq!(
            dates(&yearly, "2028-02-29", "2028-01-01", "2033-12-31"),
            ["2028-02-29", "2032-02-29"]
        );
    }

    #[test]
    fn count_applies_from_the_series_start_and_skipping_is_exact() {
        let weekly = rule(
            serde_json::json!({"frequency": "weekly", "byDay": ["MO", "FR"], "count": 5}),
            "2027-01-13",
        );
        // Starts on a Wednesday: Fri 15, Mon 18, Fri 22, Mon 25, Fri 29.
        assert_eq!(
            dates(&weekly, "2027-01-13", "2027-01-20", "2027-03-01"),
            ["2027-01-22", "2027-01-25", "2027-01-29"]
        );
        assert_eq!(weekly.last_date(d("2027-01-13")), Some(d("2027-01-29")));
        assert_eq!(weekly.count_before(d("2027-01-13"), d("2027-01-25")), 3);

        // An unbounded series far in the past expands only near the window.
        let daily = rule(
            serde_json::json!({"frequency": "daily", "interval": 3}),
            "1990-01-01",
        );
        let window = dates(&daily, "1990-01-01", "2027-01-01", "2027-01-10");
        let expected: Vec<String> = (d("2027-01-01")..d("2027-01-10"))
            .filter(|n| (n - d("1990-01-01")) % 3 == 0)
            .map(format_date)
            .collect();
        assert_eq!(window, expected);
        for frequency in ["weekly", "monthly", "yearly"] {
            let r = rule(
                serde_json::json!({"frequency": frequency, "interval": 2}),
                "1990-03-07",
            );
            let fast = dates(&r, "1990-03-07", "2026-01-01", "2027-12-31");
            let slow: Vec<String> = {
                let mut brute = r.clone();
                brute.count = Some(MAX_COUNT);
                brute
                    .dates(d("1990-03-07"), d("2026-01-01"), d("2027-12-31"), 500)
                    .into_iter()
                    .map(format_date)
                    .collect()
            };
            assert_eq!(fast, slow, "{frequency}");
            assert!(!fast.is_empty(), "{frequency}");
            assert!(r.includes(d("1990-03-07"), d("1990-03-07")));
        }
    }

    #[test]
    fn canonical_rrule_round_trips_and_validates() {
        let r = rule(
            serde_json::json!({"frequency": "weekly", "interval": 2, "byDay": ["FR", "MO"], "until": "2027-06-30"}),
            "2027-01-11",
        );
        let text = r.to_rrule();
        assert_eq!(text, "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;UNTIL=20270630");
        assert_eq!(Rule::from_rrule(&text), Some(r.clone()));
        assert_eq!(
            r.to_recurrence().by_day,
            vec!["MO".to_owned(), "FR".to_owned()]
        );
        let bad = |json: serde_json::Value| {
            let input: Recurrence = serde_json::from_value(json).unwrap();
            Rule::from_recurrence(&input, d("2027-01-11"))
                .unwrap_err()
                .field
        };
        assert_eq!(
            bad(serde_json::json!({"frequency": "daily", "interval": 0})),
            Some("recurrence.interval")
        );
        assert_eq!(
            bad(serde_json::json!({"frequency": "daily", "byDay": ["MO"]})),
            Some("recurrence.byDay")
        );
        assert_eq!(
            bad(serde_json::json!({"frequency": "weekly", "byDay": ["XX"]})),
            Some("recurrence.byDay")
        );
        assert_eq!(
            bad(serde_json::json!({"frequency": "daily", "count": 1001})),
            Some("recurrence.count")
        );
        assert_eq!(
            bad(serde_json::json!({"frequency": "daily", "until": "2027-01-10"})),
            Some("recurrence.until")
        );
        assert_eq!(
            bad(serde_json::json!({"frequency": "daily", "count": 2, "until": "2027-02-01"})),
            Some("recurrence.count")
        );
        let shifted = r.shifted(1);
        assert_eq!(shifted.by_day, vec![1, 5]);
        assert_eq!(shifted.until, Some(d("2027-07-01")));
    }
}

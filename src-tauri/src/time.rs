//! Shared time semantics (lead-owned contract, ADR-018 and ADR-033).
//!
//! - Instants are UTC epoch milliseconds (`i64`).
//! - Local dates are `YYYY-MM-DD`; wall times are `HH:MM` (minute precision).
//! - Zones are IANA identifiers resolved from jiff's bundled database, so
//!   rules are identical in tests and on every installation.
//! - Wall time to instant uses the "compatible" policy (RFC 5545): a time in a
//!   DST gap moves forward by the gap length; an ambiguous time in a fold
//!   takes the earlier (pre-transition) offset.
//! - Intervals are half-open `[start, end)` with `end > start`.

use jiff::{
    civil::{Date, DateTime, Time},
    tz::TimeZone,
    Span, Timestamp,
};
use serde::{Deserialize, Serialize};

use crate::{AppError, Result};

pub const MAX_ZONE_CHARS: usize = 64;

/// Validated IANA zone name, e.g. `America/New_York` or `UTC`.
pub fn zone(name: &str, field: &'static str) -> Result<TimeZone> {
    if name.is_empty() || name.len() > MAX_ZONE_CHARS {
        return Err(AppError::validation(field));
    }
    TimeZone::get(name).map_err(|_| AppError::validation(field))
}

pub fn date(value: &str, field: &'static str) -> Result<Date> {
    if value.len() != 10 {
        return Err(AppError::validation(field));
    }
    value
        .parse::<Date>()
        .ok()
        .filter(|parsed| parsed.year() >= 1 && format_date(*parsed) == value)
        .ok_or(AppError::validation(field))
}

/// `HH:MM`, 00:00–23:59.
pub fn wall_time(value: &str, field: &'static str) -> Result<Time> {
    let bytes = value.as_bytes();
    let valid = bytes.len() == 5
        && bytes[2] == b':'
        && [0, 1, 3, 4].iter().all(|&i| bytes[i].is_ascii_digit());
    if !valid {
        return Err(AppError::validation(field));
    }
    let hour: i8 = value[0..2]
        .parse()
        .map_err(|_| AppError::validation(field))?;
    let minute: i8 = value[3..5]
        .parse()
        .map_err(|_| AppError::validation(field))?;
    Time::new(hour, minute, 0, 0).map_err(|_| AppError::validation(field))
}

pub fn format_date(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub fn format_time(time: Time) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

pub fn add_days(date: Date, days: i64) -> Result<Date> {
    date.checked_add(Span::new().days(days))
        .map_err(|_| AppError::validation("date"))
}

/// Instant of a local wall time in a zone (compatible disambiguation).
pub fn to_instant(date: Date, time: Time, zone: &TimeZone) -> Result<i64> {
    let timestamp = zone
        .to_ambiguous_timestamp(DateTime::from_parts(date, time))
        .compatible()
        .map_err(|_| AppError::validation("time"))?;
    Ok(timestamp.as_millisecond())
}

/// Start of a local day in a zone (the first instant of that date).
pub fn start_of_day(date: Date, zone: &TimeZone) -> Result<i64> {
    to_instant(date, Time::midnight(), zone)
}

/// Local date and wall time (minute precision) of an instant in a zone.
pub fn to_local(instant_ms: i64, zone: &TimeZone) -> Result<(Date, Time)> {
    let timestamp =
        Timestamp::from_millisecond(instant_ms).map_err(|_| AppError::validation("instant"))?;
    let local = zone.to_datetime(timestamp);
    let time = Time::new(local.hour(), local.minute(), 0, 0)
        .map_err(|_| AppError::validation("instant"))?;
    Ok((local.date(), time))
}

/// Half-open interval of instants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interval {
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Interval {
    pub fn new(start_ms: i64, end_ms: i64) -> Result<Self> {
        if end_ms <= start_ms {
            return Err(AppError::validation("end"));
        }
        Ok(Self { start_ms, end_ms })
    }

    pub fn overlaps(&self, other: &Interval) -> bool {
        self.start_ms < other.end_ms && other.start_ms < self.end_ms
    }
}

/// Instants covering local dates `[from, to)` in a zone, for range queries.
pub fn day_range(from: Date, to: Date, zone: &TimeZone) -> Result<Interval> {
    Interval::new(start_of_day(from, zone)?, start_of_day(to, zone)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ny() -> TimeZone {
        zone("America/New_York", "tz").unwrap()
    }

    #[test]
    fn parses_dates_times_and_zones_strictly() {
        assert!(date("2028-02-29", "d").is_ok());
        for bad in ["2027-02-29", "2027-1-01", "27-01-01", "2027-01-01T00"] {
            assert!(date(bad, "d").is_err(), "{bad}");
        }
        assert_eq!(format_time(wall_time("09:05", "t").unwrap()), "09:05");
        for bad in ["9:05", "24:00", "12:60", "12-00"] {
            assert!(wall_time(bad, "t").is_err(), "{bad}");
        }
        assert!(zone("Europe/Berlin", "tz").is_ok());
        assert!(zone("Mars/Olympus", "tz").is_err());
        assert!(zone("", "tz").is_err());
    }

    #[test]
    fn dst_gap_moves_forward_and_fold_takes_earlier_offset() {
        let tz = ny();
        // 2027-03-14 02:30 does not exist in New York: it becomes 03:30 EDT.
        let gap = to_instant(
            date("2027-03-14", "d").unwrap(),
            wall_time("02:30", "t").unwrap(),
            &tz,
        )
        .unwrap();
        assert_eq!(
            to_local(gap, &tz).unwrap().1,
            wall_time("03:30", "t").unwrap()
        );
        // 2027-11-07 01:30 happens twice: the first (EDT, UTC-4) is chosen.
        let fold = to_instant(
            date("2027-11-07", "d").unwrap(),
            wall_time("01:30", "t").unwrap(),
            &tz,
        )
        .unwrap();
        let utc = to_local(fold, &zone("UTC", "tz").unwrap()).unwrap();
        assert_eq!(format_time(utc.1), "05:30");
        // A DST day is 23 hours long.
        let range = day_range(
            date("2027-03-14", "d").unwrap(),
            date("2027-03-15", "d").unwrap(),
            &tz,
        )
        .unwrap();
        assert_eq!(range.end_ms - range.start_ms, 23 * 3_600_000);
    }

    #[test]
    fn intervals_are_half_open() {
        let a = Interval::new(0, 10).unwrap();
        assert!(!a.overlaps(&Interval::new(10, 20).unwrap()));
        assert!(a.overlaps(&Interval::new(9, 20).unwrap()));
        assert!(Interval::new(5, 5).is_err());
    }
}

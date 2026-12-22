//! Calendar events (owner: Agent E, M2). Migration `010_calendar.sql`.
//!
//! An event is either timed (local start/end wall times in an IANA zone plus
//! resolved instants) or all-day (dates only, end exclusive). A recurring
//! event stores one canonical rule ([`rule`]) and per-occurrence exceptions
//! keyed by the occurrence's original local start date: cancellations
//! (EXDATE) and overrides (moved, resized or retitled occurrences).
//!
//! Policy:
//! - Every edit names the revision it read; exception changes bump the series
//!   revision, so one revision guards the whole series.
//! - Creates use client ids and are idempotent; a retried "this and
//!   following" split returns the series it already created.
//! - Range queries are bounded (62 local days) and expansion is capped.
//! - Wall-clock recurrence: each occurrence resolves its start wall time on
//!   its own date through `time.rs`, so a 09:00 series stays at 09:00 across
//!   DST; the duration is the series' elapsed duration.
//! - Deleting an event never deletes its related task or area.

use std::collections::HashMap;

pub mod external;
#[cfg(test)]
mod external_tests;
pub mod ics;
pub mod rule;
#[cfg(test)]
mod tests;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::{
    tasks,
    time::{self, Interval},
    AppError, ErrorCode, Result,
};
use rule::{DayNumber, Recurrence, Rule};

pub const MAX_RANGE_DAYS: i64 = 62;
/// Most occurrences one range query returns (`truncated` is set beyond it).
pub const MAX_OCCURRENCES: usize = 2000;
const MAX_REVISION: i64 = 9_007_199_254_740_991;
const MAX_TIMED_MS: i64 = 31 * 86_400_000;
const MAX_ALL_DAY_DAYS: i64 = 366;
const DAY_MS: i64 = 86_400_000;

// ---- Requests ----

/// Local placement of an event or occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Timing {
    pub all_day: bool,
    pub start_date: String,
    /// `HH:MM`, required for timed events, absent for all-day ones.
    #[serde(default)]
    pub start_time: Option<String>,
    /// Timed: local end date. All-day: the exclusive end date.
    pub end_date: String,
    #[serde(default)]
    pub end_time: Option<String>,
    pub time_zone: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEvent {
    /// Client-generated so a retried create returns the same event.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub area_id: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
    pub timing: Timing,
    #[serde(default)]
    pub recurrence: Option<Recurrence>,
}

/// Which part of a recurring event an edit, move or delete applies to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Series,
    /// One occurrence, named by `occurrenceDate`.
    Occurrence,
    /// `occurrenceDate` and every later occurrence (splits the series).
    Following,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventEdit {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub scope: Scope,
    /// Original local start date of the occurrence (occurrence/following).
    #[serde(default)]
    pub occurrence_date: Option<String>,
    /// Client id of the new series created by a `following` split.
    #[serde(default)]
    pub new_id: Option<String>,
    pub title: String,
    pub notes: String,
    pub location: String,
    /// Series-level; ignored for a single occurrence.
    pub area_id: Option<String>,
    /// Series-level; ignored for a single occurrence.
    pub task_id: Option<String>,
    pub timing: Timing,
    /// Series-level; ignored for a single occurrence.
    pub recurrence: Option<Recurrence>,
}

/// Drag or keyboard move/resize: timing only, other fields kept.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventMove {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default)]
    pub occurrence_date: Option<String>,
    #[serde(default)]
    pub new_id: Option<String>,
    pub timing: Timing,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventDelete {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default)]
    pub occurrence_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RangeQuery {
    /// First local date, inclusive.
    pub from: String,
    /// Last local date, exclusive.
    pub to: String,
    pub time_zone: String,
}

// ---- Responses ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventException {
    pub occurrence_date: String,
    pub cancelled: bool,
    pub title: Option<String>,
    pub notes: Option<String>,
    pub location: Option<String>,
    pub time_zone: Option<String>,
    pub start_date: Option<String>,
    pub start_time: Option<String>,
    pub end_date: Option<String>,
    pub end_time: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub notes: String,
    pub location: String,
    pub area_id: Option<String>,
    pub task_id: Option<String>,
    pub all_day: bool,
    pub time_zone: String,
    pub start_date: String,
    pub start_time: Option<String>,
    pub end_date: String,
    pub end_time: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub recurrence: Option<Recurrence>,
    pub exceptions: Vec<EventException>,
    pub ics_uid: Option<String>,
    pub imported_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_source: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

/// One drawn instance of an event in a range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    pub event_id: String,
    /// Original local start date (the occurrence key); the start date for a
    /// single event.
    pub occurrence_date: String,
    pub title: String,
    pub notes: String,
    pub location: String,
    pub area_id: Option<String>,
    pub task_id: Option<String>,
    pub all_day: bool,
    pub time_zone: String,
    pub start_date: String,
    pub start_time: Option<String>,
    pub end_date: String,
    pub end_time: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub recurring: bool,
    pub overridden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_source: Option<String>,
    /// The series revision, to send with edits.
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OccurrenceRange {
    pub occurrences: Vec<Occurrence>,
    /// Whether the occurrence cap cut the result short.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventResult {
    /// The edited series, or the new series after a `following` split.
    pub event: CalendarEvent,
    /// Whether this call changed anything (false for a pure retry).
    pub changed: bool,
}

// ---- Resolved timing ----

/// Validated, normalized timing (local intent + instants).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Span {
    pub all_day: bool,
    pub time_zone: String,
    pub start_date: String,
    pub start_time: Option<String>,
    pub end_date: String,
    pub end_time: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

impl Span {
    pub fn start_day(&self) -> DayNumber {
        rule::parse_date(&self.start_date).unwrap_or_default()
    }

    fn to_timing(&self) -> Timing {
        Timing {
            all_day: self.all_day,
            start_date: self.start_date.clone(),
            start_time: self.start_time.clone(),
            end_date: self.end_date.clone(),
            end_time: self.end_time.clone(),
            time_zone: self.time_zone.clone(),
        }
    }
}

fn day_of(value: &str, field: &'static str) -> Result<DayNumber> {
    time::date(value, field)?;
    rule::parse_date(value).ok_or(AppError::validation(field))
}

fn jiff_date(number: DayNumber) -> Result<jiff::civil::Date> {
    time::date(&rule::format_date(number), "date")
}

pub(crate) fn resolve(timing: &Timing) -> Result<Span> {
    let zone = time::zone(&timing.time_zone, "timing.timeZone")?;
    let start_day = day_of(&timing.start_date, "timing.startDate")?;
    let end_day = day_of(&timing.end_date, "timing.endDate")?;
    if timing.all_day {
        if timing.start_time.is_some() || timing.end_time.is_some() {
            return Err(AppError::validation("timing.startTime"));
        }
        if end_day <= start_day || end_day - start_day > MAX_ALL_DAY_DAYS {
            return Err(AppError::validation("timing.endDate"));
        }
        return Ok(Span {
            all_day: true,
            time_zone: timing.time_zone.clone(),
            start_date: timing.start_date.clone(),
            start_time: None,
            end_date: timing.end_date.clone(),
            end_time: None,
            start_ms: None,
            end_ms: None,
        });
    }
    let start_time = time::wall_time(
        timing
            .start_time
            .as_deref()
            .ok_or(AppError::validation("timing.startTime"))?,
        "timing.startTime",
    )?;
    let end_time = time::wall_time(
        timing
            .end_time
            .as_deref()
            .ok_or(AppError::validation("timing.endTime"))?,
        "timing.endTime",
    )?;
    let start_ms = time::to_instant(jiff_date(start_day)?, start_time, &zone)?;
    let end_ms = time::to_instant(jiff_date(end_day)?, end_time, &zone)?;
    if end_ms <= start_ms {
        return Err(AppError::validation("timing.endTime"));
    }
    if end_ms - start_ms > MAX_TIMED_MS {
        return Err(AppError::validation("timing.endDate"));
    }
    timed_span(start_ms, end_ms, &timing.time_zone)
}

/// Timed span from instants, with local fields as shown in `zone` (a time in
/// a DST gap is stored as the shifted wall time actually shown).
fn timed_span(start_ms: i64, end_ms: i64, zone_name: &str) -> Result<Span> {
    let zone = time::zone(zone_name, "timing.timeZone")?;
    let (start_date, start_time) = time::to_local(start_ms, &zone)?;
    let (end_date, end_time) = time::to_local(end_ms, &zone)?;
    Ok(Span {
        all_day: false,
        time_zone: zone_name.to_owned(),
        start_date: time::format_date(start_date),
        start_time: Some(time::format_time(start_time)),
        end_date: time::format_date(end_date),
        end_time: Some(time::format_time(end_time)),
        start_ms: Some(start_ms),
        end_ms: Some(end_ms),
    })
}

// ---- Stored rows ----

#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub id: String,
    pub title: String,
    pub notes: String,
    pub location: String,
    pub area_id: Option<String>,
    pub task_id: Option<String>,
    pub span: Span,
    pub rule: Option<Rule>,
    pub ics_uid: Option<String>,
    pub external_source: Option<String>,
    pub imported_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

const COLUMNS: &str = "id, title, notes, location, area_id, task_id, all_day, time_zone, \
     start_date, start_time, end_date, end_time, start_ms, end_ms, rrule, ics_uid, imported_at, \
     created_at, updated_at, revision";

fn stored_row(row: &Row<'_>) -> rusqlite::Result<Stored> {
    let rrule: Option<String> = row.get(14)?;
    let rule = match rrule {
        Some(text) => Some(Rule::from_rrule(&text).ok_or(rusqlite::Error::InvalidQuery)?),
        None => None,
    };
    Ok(Stored {
        id: row.get(0)?,
        title: row.get(1)?,
        notes: row.get(2)?,
        location: row.get(3)?,
        area_id: row.get(4)?,
        task_id: row.get(5)?,
        span: Span {
            all_day: row.get(6)?,
            time_zone: row.get(7)?,
            start_date: row.get(8)?,
            start_time: row.get(9)?,
            end_date: row.get(10)?,
            end_time: row.get(11)?,
            start_ms: row.get(12)?,
            end_ms: row.get(13)?,
        },
        rule,
        ics_uid: row.get(15)?,
        external_source: None,
        imported_at: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
        revision: row.get(19)?,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredException {
    pub occurrence_date: String,
    /// `None` when cancelled.
    pub replacement: Option<(String, String, String, Span)>,
}

impl StoredException {
    fn view(&self) -> EventException {
        let (title, notes, location, span) = match &self.replacement {
            Some((title, notes, location, span)) => (
                Some(title.clone()),
                Some(notes.clone()),
                Some(location.clone()),
                Some(span.clone()),
            ),
            None => (None, None, None, None),
        };
        EventException {
            occurrence_date: self.occurrence_date.clone(),
            cancelled: self.replacement.is_none(),
            title,
            notes,
            location,
            time_zone: span.as_ref().map(|s| s.time_zone.clone()),
            start_date: span.as_ref().map(|s| s.start_date.clone()),
            start_time: span.as_ref().and_then(|s| s.start_time.clone()),
            end_date: span.as_ref().map(|s| s.end_date.clone()),
            end_time: span.as_ref().and_then(|s| s.end_time.clone()),
            start_ms: span.as_ref().and_then(|s| s.start_ms),
            end_ms: span.as_ref().and_then(|s| s.end_ms),
        }
    }
}

pub(crate) fn load_exceptions(connection: &Connection, id: &str) -> Result<Vec<StoredException>> {
    let mut statement = connection.prepare_cached(
        "SELECT occurrence_date, cancelled, title, notes, location, time_zone, start_date,
                start_time, end_date, end_time, start_ms, end_ms
         FROM calendar_event_exceptions WHERE event_id = ?1 ORDER BY occurrence_date",
    )?;
    let rows = statement
        .query_map([id], |row| {
            let cancelled: bool = row.get(1)?;
            let replacement = if cancelled {
                None
            } else {
                let start_time: Option<String> = row.get(7)?;
                Some((
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    Span {
                        all_day: start_time.is_none(),
                        time_zone: row.get(5)?,
                        start_date: row.get(6)?,
                        start_time,
                        end_date: row.get(8)?,
                        end_time: row.get(9)?,
                        start_ms: row.get(10)?,
                        end_ms: row.get(11)?,
                    },
                ))
            };
            Ok(StoredException {
                occurrence_date: row.get(0)?,
                replacement,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn get_stored(connection: &Connection, id: &str) -> Result<Option<Stored>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM calendar_events WHERE id = ?1"),
            [id],
            stored_row,
        )
        .optional()?)
}

pub(crate) fn view(connection: &Connection, stored: Stored) -> Result<CalendarEvent> {
    let exceptions = if stored.rule.is_some() {
        load_exceptions(connection, &stored.id)?
            .iter()
            .map(StoredException::view)
            .collect()
    } else {
        Vec::new()
    };
    Ok(event_view(stored, exceptions))
}

fn event_view(stored: Stored, exceptions: Vec<EventException>) -> CalendarEvent {
    CalendarEvent {
        id: stored.id,
        title: stored.title,
        notes: stored.notes,
        location: stored.location,
        area_id: stored.area_id,
        task_id: stored.task_id,
        all_day: stored.span.all_day,
        time_zone: stored.span.time_zone,
        start_date: stored.span.start_date,
        start_time: stored.span.start_time,
        end_date: stored.span.end_date,
        end_time: stored.span.end_time,
        start_ms: stored.span.start_ms,
        end_ms: stored.span.end_ms,
        recurrence: stored.rule.map(|rule| rule.to_recurrence()),
        exceptions,
        ics_uid: stored.ics_uid,
        imported_at: stored.imported_at,
        external_source: stored.external_source,
        created_at: stored.created_at,
        updated_at: stored.updated_at,
        revision: stored.revision,
    }
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<CalendarEvent>> {
    tasks::uuid(id, "id")?;
    match get_stored(connection, id)? {
        Some(stored) => Ok(Some(view(connection, stored)?)),
        None => Ok(external::get(connection, id)?.map(|(stored, exceptions)| {
            event_view(
                stored,
                exceptions.iter().map(StoredException::view).collect(),
            )
        })),
    }
}

/// Events linked to a task (task inspector, planner), ordered by start.
pub fn for_task(connection: &Connection, task_id: &str) -> Result<Vec<CalendarEvent>> {
    tasks::uuid(task_id, "taskId")?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM calendar_events WHERE task_id = ?1 ORDER BY start_date, start_time, id"
    ))?;
    let rows = statement
        .query_map([task_id], stored_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter().map(|row| view(connection, row)).collect()
}

/// Every event, for export.
pub(crate) fn all_stored(connection: &Connection) -> Result<Vec<Stored>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM calendar_events ORDER BY start_date, start_time, id"
    ))?;
    let rows = statement
        .query_map([], stored_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

// ---- Validation helpers ----

pub(crate) fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn notes(value: &str) -> Result<String> {
    if value.chars().count() > 10_000 {
        return Err(AppError::validation("notes"));
    }
    Ok(value.to_owned())
}

pub(crate) fn location(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > 500 {
        return Err(AppError::validation("location"));
    }
    Ok(trimmed.to_owned())
}

/// An active area, or the unchanged current value.
fn area(
    connection: &Connection,
    id: Option<&str>,
    current: Option<&str>,
) -> Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    if Some(id) == current {
        return Ok(Some(id.to_owned()));
    }
    tasks::uuid(id, "areaId")?;
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM areas WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if exists {
        Ok(Some(id.to_owned()))
    } else {
        Err(AppError::validation("areaId"))
    }
}

/// An unarchived task, or the unchanged current value.
fn task(
    connection: &Connection,
    id: Option<&str>,
    current: Option<&str>,
) -> Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    if Some(id) == current {
        return Ok(Some(id.to_owned()));
    }
    tasks::uuid(id, "taskId")?;
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if exists {
        Ok(Some(id.to_owned()))
    } else {
        Err(AppError::validation("taskId"))
    }
}

fn require_current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Stored> {
    tasks::uuid(id, "id")?;
    let stored = get_stored(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if stored.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if stored.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(stored)
}

fn occurrence_day<'a>(stored: &'a Stored, value: Option<&str>) -> Result<(DayNumber, &'a Rule)> {
    let rule = stored.rule.as_ref().ok_or(AppError::validation("scope"))?;
    let date = day_of(
        value.ok_or(AppError::validation("occurrenceDate"))?,
        "occurrenceDate",
    )?;
    if !rule.includes(stored.span.start_day(), date) {
        return Err(AppError::validation("occurrenceDate"));
    }
    Ok((date, rule))
}

// ---- Writes ----

pub(crate) struct Fields {
    pub title: String,
    pub notes: String,
    pub location: String,
    pub area_id: Option<String>,
    pub task_id: Option<String>,
}

fn series_end(rule: Option<&Rule>, start: DayNumber) -> Option<String> {
    rule.and_then(|rule| rule.last_date(start))
        .map(rule::format_date)
}

pub(crate) fn insert(
    transaction: &Transaction<'_>,
    id: &str,
    fields: &Fields,
    span: &Span,
    rule: Option<&Rule>,
    (ics_uid, imported_at): (Option<&str>, Option<i64>),
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO calendar_events (id, title, notes, location, area_id, task_id, all_day,
             time_zone, start_date, start_time, end_date, end_time, start_ms, end_ms, rrule,
             series_end_date, ics_uid, imported_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
             ?18, ?19, ?19)",
        params![
            id,
            fields.title,
            fields.notes,
            fields.location,
            fields.area_id,
            fields.task_id,
            span.all_day,
            span.time_zone,
            span.start_date,
            span.start_time,
            span.end_date,
            span.end_time,
            span.start_ms,
            span.end_ms,
            rule.map(Rule::to_rrule),
            series_end(rule, span.start_day()),
            ics_uid,
            imported_at,
            now_ms,
        ],
    )?;
    Ok(())
}

pub(crate) fn update(
    transaction: &Transaction<'_>,
    id: &str,
    fields: &Fields,
    span: &Span,
    rule: Option<&Rule>,
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "UPDATE calendar_events SET title = ?1, notes = ?2, location = ?3, area_id = ?4,
             task_id = ?5, all_day = ?6, time_zone = ?7, start_date = ?8, start_time = ?9,
             end_date = ?10, end_time = ?11, start_ms = ?12, end_ms = ?13, rrule = ?14,
             series_end_date = ?15, updated_at = ?16, revision = revision + 1
         WHERE id = ?17",
        params![
            fields.title,
            fields.notes,
            fields.location,
            fields.area_id,
            fields.task_id,
            span.all_day,
            span.time_zone,
            span.start_date,
            span.start_time,
            span.end_date,
            span.end_time,
            span.start_ms,
            span.end_ms,
            rule.map(Rule::to_rrule),
            series_end(rule, span.start_day()),
            now_ms,
            id
        ],
    )?;
    Ok(())
}

fn set_rule(
    transaction: &Transaction<'_>,
    stored: &Stored,
    rule: &Rule,
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "UPDATE calendar_events SET rrule = ?1, series_end_date = ?2, updated_at = ?3,
             revision = revision + 1 WHERE id = ?4",
        params![
            rule.to_rrule(),
            series_end(Some(rule), stored.span.start_day()),
            now_ms,
            stored.id
        ],
    )?;
    Ok(())
}

fn touch(transaction: &Transaction<'_>, id: &str, now_ms: i64) -> Result<()> {
    transaction.execute(
        "UPDATE calendar_events SET updated_at = ?1, revision = revision + 1 WHERE id = ?2",
        params![now_ms, id],
    )?;
    Ok(())
}

pub(crate) fn put_exception(
    transaction: &Transaction<'_>,
    id: &str,
    exception: &StoredException,
    now_ms: i64,
) -> Result<()> {
    let (title, notes, location, span) = match &exception.replacement {
        Some((title, notes, location, span)) => (
            Some(title.as_str()),
            Some(notes.as_str()),
            Some(location.as_str()),
            Some(span),
        ),
        None => (None, None, None, None),
    };
    transaction.execute(
        "INSERT INTO calendar_event_exceptions (event_id, occurrence_date, cancelled, title,
             notes, location, time_zone, start_date, start_time, end_date, end_time, start_ms,
             end_ms, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)
         ON CONFLICT (event_id, occurrence_date) DO UPDATE SET cancelled = excluded.cancelled,
             title = excluded.title, notes = excluded.notes, location = excluded.location,
             time_zone = excluded.time_zone, start_date = excluded.start_date,
             start_time = excluded.start_time, end_date = excluded.end_date,
             end_time = excluded.end_time, start_ms = excluded.start_ms,
             end_ms = excluded.end_ms, updated_at = excluded.updated_at",
        params![
            id,
            exception.occurrence_date,
            exception.replacement.is_none(),
            title,
            notes,
            location,
            span.map(|s| s.time_zone.as_str()),
            span.map(|s| s.start_date.as_str()),
            span.and_then(|s| s.start_time.as_deref()),
            span.map(|s| s.end_date.as_str()),
            span.and_then(|s| s.end_time.as_deref()),
            span.and_then(|s| s.start_ms),
            span.and_then(|s| s.end_ms),
            now_ms,
        ],
    )?;
    Ok(())
}

pub(crate) fn clear_exceptions(transaction: &Transaction<'_>, id: &str) -> Result<()> {
    transaction.execute(
        "DELETE FROM calendar_event_exceptions WHERE event_id = ?1",
        [id],
    )?;
    Ok(())
}

/// The generated (unedited) span of a series' occurrence on `date`.
pub(crate) fn generated(stored: &Stored, date: DayNumber) -> Result<Span> {
    let span = &stored.span;
    if span.all_day {
        let length = rule::parse_date(&span.end_date).unwrap_or_default() - span.start_day();
        return Ok(Span {
            start_date: rule::format_date(date),
            end_date: rule::format_date(date + length),
            ..span.clone()
        });
    }
    let zone = time::zone(&span.time_zone, "timing.timeZone")?;
    let wall = time::wall_time(
        span.start_time.as_deref().unwrap_or("00:00"),
        "timing.startTime",
    )?;
    let start_ms = time::to_instant(jiff_date(date)?, wall, &zone)?;
    let duration = span.end_ms.unwrap_or_default() - span.start_ms.unwrap_or_default();
    timed_span(start_ms, start_ms + duration.max(60_000), &span.time_zone)
}

/// The same wall-clock timing `days` later (or earlier).
fn shift_span(span: &Span, days: i64) -> Result<Span> {
    if days == 0 {
        return Ok(span.clone());
    }
    let shift = |value: &str| rule::parse_date(value).map(|day| rule::format_date(day + days));
    resolve(&Timing {
        start_date: shift(&span.start_date).ok_or(AppError::validation("timing.startDate"))?,
        end_date: shift(&span.end_date).ok_or(AppError::validation("timing.endDate"))?,
        ..span.to_timing()
    })
}

fn same_pattern(a: &Rule, b: &Rule) -> bool {
    a.frequency == b.frequency && a.interval == b.interval && a.by_day == b.by_day
}

/// Rewrites exceptions after a series' start or rule changed: keys shift by
/// `delta` days when the pattern moved with the start, and exceptions that no
/// longer name an occurrence are dropped.
#[allow(clippy::too_many_arguments)]
fn rekey_exceptions(
    transaction: &Transaction<'_>,
    id: &str,
    existing: Vec<StoredException>,
    rule: &Rule,
    start: DayNumber,
    delta: i64,
    all_day: bool,
    now_ms: i64,
) -> Result<()> {
    clear_exceptions(transaction, id)?;
    for mut exception in existing {
        let Some(date) = rule::parse_date(&exception.occurrence_date) else {
            continue;
        };
        let date = date + delta;
        if !rule.includes(start, date) {
            continue;
        }
        if let Some((_, _, _, span)) = &exception.replacement {
            if span.all_day != all_day {
                continue;
            }
        }
        exception.occurrence_date = rule::format_date(date);
        put_exception(transaction, id, &exception, now_ms)?;
    }
    Ok(())
}

fn result(connection: &Connection, id: &str, changed: bool) -> Result<EventResult> {
    let stored = get_stored(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    Ok(EventResult {
        event: view(connection, stored)?,
        changed,
    })
}

pub fn create(connection: &mut Connection, new: NewEvent, now_ms: i64) -> Result<EventResult> {
    tasks::uuid(&new.id, "id")?;
    let span = resolve(&new.timing)?;
    let rule = new
        .recurrence
        .as_ref()
        .map(|input| Rule::from_recurrence(input, span.start_day()))
        .transpose()?;
    let title = title(&new.title)?;
    let notes = notes(&new.notes)?;
    let location = location(&new.location)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get_stored(&transaction, &new.id)? {
        // A retried create after a lost reply. Different content is a conflict.
        let same = existing.title == title && existing.span == span && existing.rule == rule;
        if !same {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let outcome = result(&transaction, &new.id, false)?;
        transaction.commit()?;
        return Ok(outcome);
    }
    let fields = Fields {
        title,
        notes,
        location,
        area_id: area(&transaction, new.area_id.as_deref(), None)?,
        task_id: task(&transaction, new.task_id.as_deref(), None)?,
    };
    insert(
        &transaction,
        &new.id,
        &fields,
        &span,
        rule.as_ref(),
        (None, None),
        now_ms,
    )?;
    let outcome = result(&transaction, &new.id, true)?;
    transaction.commit()?;
    Ok(outcome)
}

pub fn edit(connection: &mut Connection, edit: EventEdit, now_ms: i64) -> Result<EventResult> {
    let span = resolve(&edit.timing)?;
    let title = title(&edit.title)?;
    let notes = notes(&edit.notes)?;
    let location = location(&edit.location)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if edit.scope == Scope::Following {
        if let Some(new_id) = edit.new_id.as_deref() {
            tasks::uuid(new_id, "newId")?;
            if let Some(existing) = get_stored(&transaction, new_id)? {
                // A retried split: the new series already exists.
                if existing.title != title || existing.span != span {
                    return Err(AppError::new(ErrorCode::Conflict));
                }
                let outcome = result(&transaction, new_id, false)?;
                transaction.commit()?;
                return Ok(outcome);
            }
        }
    }
    let current = require_current(&transaction, &edit.id, edit.expected_revision)?;
    // A series edit made from an occurrence carries that occurrence's timing:
    // move the series start by the same number of days.
    let span = match (edit.scope, edit.occurrence_date.as_deref(), &current.rule) {
        (Scope::Series, Some(date), Some(_)) => {
            let delta = current.span.start_day() - day_of(date, "occurrenceDate")?;
            shift_span(&span, delta)?
        }
        _ => span,
    };
    let outcome = match edit.scope {
        Scope::Occurrence => {
            let (date, _) = occurrence_day(&current, edit.occurrence_date.as_deref())?;
            edit_occurrence(
                &transaction,
                &current,
                date,
                (title, notes, location),
                span,
                now_ms,
            )?
        }
        scope => {
            let fields = Fields {
                title,
                notes,
                location,
                area_id: area(
                    &transaction,
                    edit.area_id.as_deref(),
                    current.area_id.as_deref(),
                )?,
                task_id: task(
                    &transaction,
                    edit.task_id.as_deref(),
                    current.task_id.as_deref(),
                )?,
            };
            let rule = edit
                .recurrence
                .as_ref()
                .map(|input| Rule::from_recurrence(input, span.start_day()))
                .transpose()?;
            let split = match scope {
                Scope::Following => {
                    let (date, _) = occurrence_day(&current, edit.occurrence_date.as_deref())?;
                    (date != current.span.start_day()).then_some(date)
                }
                _ => None,
            };
            match split {
                Some(date) => {
                    let new_id = edit
                        .new_id
                        .as_deref()
                        .ok_or(AppError::validation("newId"))?;
                    edit_following(
                        &transaction,
                        &current,
                        date,
                        new_id,
                        fields,
                        span,
                        rule,
                        now_ms,
                    )?
                }
                None => edit_series(&transaction, &current, fields, span, rule, now_ms)?,
            }
        }
    };
    transaction.commit()?;
    Ok(outcome)
}

fn edit_series(
    transaction: &Transaction<'_>,
    current: &Stored,
    fields: Fields,
    span: Span,
    rule: Option<Rule>,
    now_ms: i64,
) -> Result<EventResult> {
    let unchanged = fields.title == current.title
        && fields.notes == current.notes
        && fields.location == current.location
        && fields.area_id == current.area_id
        && fields.task_id == current.task_id
        && span == current.span
        && rule == current.rule;
    if unchanged {
        return result(transaction, &current.id, false);
    }
    update(
        transaction,
        &current.id,
        &fields,
        &span,
        rule.as_ref(),
        now_ms,
    )?;
    match (&rule, &current.rule) {
        (Some(rule), Some(old)) => {
            let delta = span.start_day() - current.span.start_day();
            let shift = if same_pattern(rule, &old.shifted(delta)) {
                delta
            } else {
                0
            };
            let existing = load_exceptions(transaction, &current.id)?;
            rekey_exceptions(
                transaction,
                &current.id,
                existing,
                rule,
                span.start_day(),
                shift,
                span.all_day,
                now_ms,
            )?;
        }
        _ => clear_exceptions(transaction, &current.id)?,
    }
    result(transaction, &current.id, true)
}

fn edit_occurrence(
    transaction: &Transaction<'_>,
    current: &Stored,
    date: DayNumber,
    (title, notes, location): (String, String, String),
    span: Span,
    now_ms: i64,
) -> Result<EventResult> {
    if span.all_day != current.span.all_day {
        return Err(AppError::validation("timing.allDay"));
    }
    let key = rule::format_date(date);
    let existing = load_exceptions(transaction, &current.id)?
        .into_iter()
        .find(|exception| exception.occurrence_date == key);
    let plain = title == current.title
        && notes == current.notes
        && location == current.location
        && span == generated(current, date)?;
    let next = StoredException {
        occurrence_date: key.clone(),
        replacement: Some((title, notes, location, span)),
    };
    if plain {
        // Same as the generated occurrence: drop any override.
        if existing.is_none() {
            return result(transaction, &current.id, false);
        }
        transaction.execute(
            "DELETE FROM calendar_event_exceptions WHERE event_id = ?1 AND occurrence_date = ?2",
            params![current.id, key],
        )?;
    } else {
        if existing.as_ref() == Some(&next) {
            return result(transaction, &current.id, false);
        }
        put_exception(transaction, &current.id, &next, now_ms)?;
    }
    touch(transaction, &current.id, now_ms)?;
    result(transaction, &current.id, true)
}

/// Ends `current` before `date` and starts a new series there.
#[allow(clippy::too_many_arguments)]
fn edit_following(
    transaction: &Transaction<'_>,
    current: &Stored,
    date: DayNumber,
    new_id: &str,
    fields: Fields,
    span: Span,
    rule: Option<Rule>,
    now_ms: i64,
) -> Result<EventResult> {
    tasks::uuid(new_id, "newId")?;
    let old = current.rule.as_ref().ok_or(AppError::validation("scope"))?;
    let start = current.span.start_day();
    let mut rule = rule;
    if let (Some(next), Some(count)) = (rule.as_mut(), old.count) {
        if next.count == Some(count) {
            next.count = Some(count.saturating_sub(old.count_before(start, date)).max(1));
        }
    }
    let mut truncated = old.clone();
    truncated.count = None;
    truncated.until = Some(date - 1);

    let existing = load_exceptions(transaction, &current.id)?;
    let (before, after): (Vec<_>, Vec<_>) = existing.into_iter().partition(|exception| {
        rule::parse_date(&exception.occurrence_date).is_some_and(|day| day < date)
    });
    insert(
        transaction,
        new_id,
        &fields,
        &span,
        rule.as_ref(),
        (None, None),
        now_ms,
    )?;
    set_rule(transaction, current, &truncated, now_ms)?;
    clear_exceptions(transaction, &current.id)?;
    for exception in &before {
        put_exception(transaction, &current.id, exception, now_ms)?;
    }
    if let Some(next) = &rule {
        let delta = span.start_day() - date;
        if same_pattern(next, &old.shifted(delta)) && span.all_day == current.span.all_day {
            rekey_exceptions(
                transaction,
                new_id,
                after,
                next,
                span.start_day(),
                delta,
                span.all_day,
                now_ms,
            )?;
        }
    }
    result(transaction, new_id, true)
}

/// Moves or resizes an event, one occurrence, or an occurrence and the rest
/// of its series, keeping every other field. Weekly weekdays move with the
/// start so a dragged series keeps its pattern.
pub fn move_event(
    connection: &mut Connection,
    change: EventMove,
    now_ms: i64,
) -> Result<EventResult> {
    tasks::uuid(&change.id, "id")?;
    let current = get_stored(connection, &change.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    let span = resolve(&change.timing)?;
    let (mut title, mut notes, mut location) = (
        current.title.clone(),
        current.notes.clone(),
        current.location.clone(),
    );
    let mut recurrence = None;
    if let Some(rule) = &current.rule {
        let anchor = match (change.scope, change.occurrence_date.as_deref()) {
            (Scope::Series, None) => current.span.start_day(),
            _ => day_of(
                change
                    .occurrence_date
                    .as_deref()
                    .ok_or(AppError::validation("occurrenceDate"))?,
                "occurrenceDate",
            )?,
        };
        if change.scope == Scope::Occurrence {
            let key = rule::format_date(anchor);
            if let Some((t, n, l, _)) = load_exceptions(connection, &current.id)?
                .into_iter()
                .find(|exception| exception.occurrence_date == key)
                .and_then(|exception| exception.replacement)
            {
                (title, notes, location) = (t, n, l);
            }
        }
        recurrence = Some(rule.shifted(span.start_day() - anchor).to_recurrence());
    }
    edit(
        connection,
        EventEdit {
            id: change.id,
            expected_revision: change.expected_revision,
            scope: change.scope,
            occurrence_date: change.occurrence_date,
            new_id: change.new_id,
            title,
            notes,
            location,
            area_id: current.area_id,
            task_id: current.task_id,
            timing: span.to_timing(),
            recurrence,
        },
        now_ms,
    )
}

/// Deletes an event, cancels one occurrence, or ends the series before an
/// occurrence. Deleting a missing event is a no-op.
pub fn delete(connection: &mut Connection, request: EventDelete, now_ms: i64) -> Result<bool> {
    tasks::uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some(current) = get_stored(&transaction, &request.id)? else {
        return Ok(false);
    };
    if current.revision != request.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let whole = match request.scope {
        Scope::Series => true,
        Scope::Occurrence => {
            let (date, _) = occurrence_day(&current, request.occurrence_date.as_deref())?;
            put_exception(
                &transaction,
                &current.id,
                &StoredException {
                    occurrence_date: rule::format_date(date),
                    replacement: None,
                },
                now_ms,
            )?;
            touch(&transaction, &current.id, now_ms)?;
            false
        }
        Scope::Following => {
            let (date, rule) = occurrence_day(&current, request.occurrence_date.as_deref())?;
            if date == current.span.start_day() {
                true
            } else {
                let mut truncated = rule.clone();
                truncated.count = None;
                truncated.until = Some(date - 1);
                transaction.execute(
                    "DELETE FROM calendar_event_exceptions WHERE event_id = ?1 AND occurrence_date >= ?2",
                    params![current.id, rule::format_date(date)],
                )?;
                set_rule(&transaction, &current, &truncated, now_ms)?;
                false
            }
        }
    };
    if whole {
        transaction.execute("DELETE FROM calendar_events WHERE id = ?1", [&current.id])?;
    }
    transaction.commit()?;
    Ok(true)
}

// ---- Range query ----

fn occurrence(
    stored: &Stored,
    key: &str,
    text: (&str, &str, &str),
    span: Span,
    overridden: bool,
) -> Occurrence {
    Occurrence {
        event_id: stored.id.clone(),
        occurrence_date: key.to_owned(),
        title: text.0.to_owned(),
        notes: text.1.to_owned(),
        location: text.2.to_owned(),
        area_id: stored.area_id.clone(),
        task_id: stored.task_id.clone(),
        all_day: span.all_day,
        time_zone: span.time_zone,
        start_date: span.start_date,
        start_time: span.start_time,
        end_date: span.end_date,
        end_time: span.end_time,
        start_ms: span.start_ms,
        end_ms: span.end_ms,
        recurring: stored.rule.is_some(),
        overridden,
        external_source: stored.external_source.clone(),
        revision: stored.revision,
    }
}

struct Window {
    from: String,
    to: String,
    instants: Interval,
}

impl Window {
    fn contains(&self, span: &Span) -> bool {
        match (span.start_ms, span.end_ms) {
            (Some(start), Some(end)) => {
                start < self.instants.end_ms && end > self.instants.start_ms
            }
            _ => span.start_date < self.to && span.end_date > self.from,
        }
    }
}

/// Expanded occurrences overlapping local dates `[from, to)` in a zone,
/// ordered by start (all-day first on a day).
pub fn list(connection: &Connection, query: &RangeQuery) -> Result<OccurrenceRange> {
    let zone = time::zone(&query.time_zone, "timeZone")?;
    let from = time::date(&query.from, "from")?;
    let to = time::date(&query.to, "to")?;
    if to <= from || time::add_days(from, MAX_RANGE_DAYS)? < to {
        return Err(AppError::validation("to"));
    }
    let window = Window {
        from: query.from.clone(),
        to: query.to.clone(),
        instants: time::day_range(from, to, &zone)?,
    };
    let from_day = day_of(&query.from, "from")?;
    let to_day = day_of(&query.to, "to")?;

    let mut output: Vec<Occurrence> = Vec::new();
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM calendar_events WHERE rrule IS NULL AND (
             (all_day = 0 AND start_ms < ?2 AND end_ms > ?1)
             OR (all_day = 1 AND start_date < ?4 AND end_date > ?3))
         ORDER BY start_date, id"
    ))?;
    let singles = statement
        .query_map(
            params![
                window.instants.start_ms,
                window.instants.end_ms,
                window.from,
                window.to
            ],
            stored_row,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for stored in &singles {
        let text = (
            stored.title.as_str(),
            stored.notes.as_str(),
            stored.location.as_str(),
        );
        output.push(occurrence(
            stored,
            &stored.span.start_date,
            text,
            stored.span.clone(),
            false,
        ));
    }

    // Recurring candidates: a series that may have an occurrence near the
    // window (zone offsets and spans add slack), or a moved occurrence in it.
    let slack = MAX_ALL_DAY_DAYS + 2;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM calendar_events WHERE rrule IS NOT NULL AND (
             (start_date < ?4 AND (series_end_date IS NULL OR series_end_date >= ?3))
             OR id IN (SELECT event_id FROM calendar_event_exceptions WHERE cancelled = 0 AND (
                 (start_ms IS NOT NULL AND start_ms < ?2 AND end_ms > ?1)
                 OR (start_ms IS NULL AND start_date < ?6 AND end_date > ?5))))
         ORDER BY start_date, id"
    ))?;
    let series = statement
        .query_map(
            params![
                window.instants.start_ms,
                window.instants.end_ms,
                rule::format_date(from_day - slack),
                rule::format_date(to_day + 1),
                window.from,
                window.to
            ],
            stored_row,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut truncated = false;
    for stored in &series {
        let exceptions = load_exceptions(connection, &stored.id)?;
        append_occurrences(stored, &exceptions, &window, &mut output, &mut truncated)?;
    }
    let external = external::in_range(connection, &window)?;
    for (stored, exceptions) in external {
        append_occurrences(&stored, &exceptions, &window, &mut output, &mut truncated)?;
        // Keep memory bounded even if a snapshot has many dense series.
        if output.len() > 2 * MAX_OCCURRENCES {
            sort_occurrences(&mut output, &zone)?;
            output.truncate(MAX_OCCURRENCES);
            truncated = true;
        }
    }
    sort_occurrences(&mut output, &zone)?;
    if output.len() > MAX_OCCURRENCES {
        truncated = true;
        output.truncate(MAX_OCCURRENCES);
    }
    Ok(OccurrenceRange {
        occurrences: output,
        truncated,
    })
}

fn append_occurrences(
    stored: &Stored,
    exceptions: &[StoredException],
    window: &Window,
    output: &mut Vec<Occurrence>,
    truncated: &mut bool,
) -> Result<()> {
    let text = (
        stored.title.as_str(),
        stored.notes.as_str(),
        stored.location.as_str(),
    );
    let Some(rule) = &stored.rule else {
        if window.contains(&stored.span) {
            output.push(occurrence(
                stored,
                &stored.span.start_date,
                text,
                stored.span.clone(),
                false,
            ));
        }
        return Ok(());
    };
    let from_day = day_of(&window.from, "from")?;
    let to_day = day_of(&window.to, "to")?;
    let length_days = match (stored.span.start_ms, stored.span.end_ms) {
        (Some(start), Some(end)) => (end - start) / DAY_MS + 1,
        _ => rule::parse_date(&stored.span.end_date).unwrap_or_default() - stored.span.start_day(),
    };
    let dates = rule.dates(
        stored.span.start_day(),
        from_day - length_days - 1,
        to_day + 1,
        MAX_OCCURRENCES + 1,
    );
    if dates.len() > MAX_OCCURRENCES {
        *truncated = true;
    }
    for date in dates.into_iter().take(MAX_OCCURRENCES) {
        let key = rule::format_date(date);
        if exceptions
            .iter()
            .any(|exception| exception.occurrence_date == key)
        {
            continue;
        }
        let span = generated(stored, date)?;
        if window.contains(&span) {
            output.push(occurrence(stored, &key, text, span, false));
        }
    }
    for exception in exceptions {
        if let Some((title, notes, location, span)) = &exception.replacement {
            if window.contains(span) {
                output.push(occurrence(
                    stored,
                    &exception.occurrence_date,
                    (title, notes, location),
                    span.clone(),
                    true,
                ));
            }
        }
    }
    Ok(())
}

fn sort_occurrences(items: &mut [Occurrence], zone: &jiff::tz::TimeZone) -> Result<()> {
    // Resolve the same all-day sort keys used for local calendar events.
    let mut days = HashMap::new();
    for item in items.iter().filter(|item| item.start_ms.is_none()) {
        if !days.contains_key(&item.start_date) {
            days.insert(
                item.start_date.clone(),
                time::start_of_day(time::date(&item.start_date, "date")?, zone)?,
            );
        }
    }
    let key = |item: &Occurrence| match item.start_ms {
        Some(start) => (start, 1),
        None => (days[&item.start_date], 0),
    };
    items.sort_by(|a, b| {
        key(a)
            .cmp(&key(b))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.event_id.cmp(&b.event_id))
    });
    Ok(())
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(&format!(
        "SELECT {COLUMNS}, series_end_date FROM calendar_events LIMIT 0"
    ))?;
    connection.prepare(
        "SELECT event_id, occurrence_date, cancelled, title, notes, location, time_zone,
                start_date, start_time, end_date, end_time, start_ms, end_ms, created_at, updated_at
         FROM calendar_event_exceptions LIMIT 0",
    )?;
    Ok(())
}

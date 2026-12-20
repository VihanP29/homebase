//! Countdowns: events, travel and birthdays. Dates (and optional wall times)
//! are local to the countdown's IANA zone. The next occurrence is computed at
//! read time from "now", so nothing is ever rolled forward in storage.
//!
//! Rules:
//! - A one-off countdown occurs on its date. It stays "today" for the whole
//!   local day (even after its time) and is `passed` from the next day.
//! - A yearly countdown (always for birthdays) occurs on the first
//!   anniversary on or after today. A Feb 29 date falls on Feb 28 in common
//!   years. Before its first date it simply occurs on that date.

use jiff::{
    civil::{Date, Time},
    tz::TimeZone,
};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{
    check_revision, optional_text, required_text, ArchiveChange, Revisioned, MAX_COUNTDOWNS,
    MAX_NOTES_CHARS, MAX_TITLE_CHARS,
};
use crate::{tasks::uuid, time, AppError, ErrorCode, Result};

const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountdownKind {
    Event,
    Birthday,
    Travel,
}

impl CountdownKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Event => "event",
            Self::Birthday => "birthday",
            Self::Travel => "travel",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "event" => Ok(Self::Event),
            "birthday" => Ok(Self::Birthday),
            "travel" => Ok(Self::Travel),
            _ => Err(rusqlite::Error::InvalidColumnType(
                2,
                "kind".into(),
                rusqlite::types::Type::Text,
            )),
        }
    }
}

/// The next occurrence as of the read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Next {
    /// Local date of the occurrence in the countdown's zone.
    pub date: String,
    /// Instant of the occurrence: its wall time, or the start of its day.
    pub at: i64,
    /// Whole local days from today (in the countdown's zone); 0 is today,
    /// negative only for a passed one-off countdown.
    pub days_away: i64,
    /// A one-off countdown whose day is over.
    pub passed: bool,
    /// Yearly countdowns: full years since the stored date at this
    /// occurrence (a birthday's age, an anniversary's count).
    pub years: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Countdown {
    pub id: String,
    pub title: String,
    pub kind: CountdownKind,
    pub date: String,
    pub time: Option<String>,
    pub timezone: String,
    pub repeats_yearly: bool,
    pub notes: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    pub next: Next,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCountdown {
    pub id: String,
    pub title: String,
    pub kind: CountdownKind,
    pub date: String,
    #[serde(default)]
    pub time: Option<String>,
    pub timezone: String,
    #[serde(default)]
    pub repeats_yearly: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountdownEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub kind: CountdownKind,
    pub date: String,
    pub time: Option<String>,
    pub timezone: String,
    pub repeats_yearly: bool,
    pub notes: String,
}

struct Fields {
    title: String,
    kind: CountdownKind,
    date: String,
    time: Option<String>,
    timezone: String,
    repeats_yearly: bool,
    notes: String,
}

#[allow(clippy::too_many_arguments)]
fn fields(
    title: &str,
    kind: CountdownKind,
    date: &str,
    time_value: Option<&str>,
    timezone: &str,
    repeats_yearly: bool,
    notes: &str,
) -> Result<Fields> {
    let title = required_text(title, MAX_TITLE_CHARS, "title")?;
    let date = time::format_date(time::date(date.trim(), "date")?);
    let time_value = match time_value.map(str::trim) {
        None | Some("") => None,
        Some(value) => Some(time::format_time(time::wall_time(value, "time")?)),
    };
    let timezone = timezone.trim();
    time::zone(timezone, "timezone")?;
    let notes = optional_text(notes, MAX_NOTES_CHARS, "notes")?;
    match kind {
        CountdownKind::Birthday if time_value.is_some() => {
            return Err(AppError::validation("time"))
        }
        CountdownKind::Birthday if !repeats_yearly => {
            return Err(AppError::validation("repeatsYearly"))
        }
        CountdownKind::Travel if repeats_yearly => {
            return Err(AppError::validation("repeatsYearly"))
        }
        _ => {}
    }
    Ok(Fields {
        title,
        kind,
        date,
        time: time_value,
        timezone: timezone.to_owned(),
        repeats_yearly,
        notes,
    })
}

fn days_between(from: Date, to: Date) -> Result<i64> {
    let utc = TimeZone::UTC;
    Ok((time::start_of_day(to, &utc)? - time::start_of_day(from, &utc)?) / DAY_MS)
}

/// The same month and day in `year`; Feb 29 becomes Feb 28 in common years.
fn in_year(date: Date, year: i16) -> Result<Date> {
    Date::new(year, date.month(), date.day())
        .or_else(|_| Date::new(year, date.month(), date.day() - 1))
        .map_err(|_| AppError::validation("date"))
}

/// The next occurrence of a countdown as of `now_ms` (see the module rules).
pub fn next_occurrence(
    date: Date,
    wall: Option<Time>,
    zone: &TimeZone,
    repeats_yearly: bool,
    now_ms: i64,
) -> Result<Next> {
    let (today, _) = time::to_local(now_ms, zone)?;
    let occurrence = if repeats_yearly && date < today {
        let this_year = in_year(date, today.year())?;
        if this_year >= today {
            this_year
        } else {
            in_year(date, today.year().saturating_add(1))?
        }
    } else {
        date
    };
    Ok(Next {
        date: time::format_date(occurrence),
        at: time::to_instant(occurrence, wall.unwrap_or(Time::midnight()), zone)?,
        days_away: days_between(today, occurrence)?,
        passed: occurrence < today,
        years: repeats_yearly.then(|| i64::from(occurrence.year()) - i64::from(date.year())),
    })
}

const COLUMNS: &str = "id, title, kind, target_date, target_time, timezone, repeats_yearly, notes,
                       created_at, updated_at, archived_at, revision";

fn from_row(row: &Row<'_>, now_ms: i64) -> rusqlite::Result<Result<Countdown>> {
    let kind = CountdownKind::parse(&row.get::<_, String>(2)?)?;
    let date: String = row.get(3)?;
    let wall: Option<String> = row.get(4)?;
    let timezone: String = row.get(5)?;
    let repeats_yearly = row.get::<_, i64>(6)? == 1;
    let next = (|| -> Result<Next> {
        let zone = time::zone(&timezone, "timezone")?;
        let parsed = time::date(&date, "date")?;
        let wall = wall
            .as_deref()
            .map(|value| time::wall_time(value, "time"))
            .transpose()?;
        next_occurrence(parsed, wall, &zone, repeats_yearly, now_ms)
    })();
    let next = match next {
        Ok(next) => next,
        // Stored rows passed the same checks; anything else is damage.
        Err(_) => return Ok(Err(AppError::new(ErrorCode::Unavailable))),
    };
    Ok(Ok(Countdown {
        id: row.get(0)?,
        title: row.get(1)?,
        kind,
        date,
        time: wall,
        timezone,
        repeats_yearly,
        notes: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        archived_at: row.get(10)?,
        revision: row.get(11)?,
        next,
    }))
}

pub(super) fn get(connection: &Connection, id: &str, now_ms: i64) -> Result<Option<Countdown>> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM countdowns WHERE id = ?1"),
            [id],
            |row| from_row(row, now_ms),
        )
        .optional()?
        .transpose()
}

fn require(connection: &Connection, id: &str, now_ms: i64) -> Result<Countdown> {
    get(connection, id, now_ms)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub(super) fn list(connection: &Connection, now_ms: i64) -> Result<Vec<Countdown>> {
    let mut statement = connection.prepare(&format!("SELECT {COLUMNS} FROM countdowns"))?;
    let mut all = statement
        .query_map([], |row| from_row(row, now_ms))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
    all.sort_by(|a, b| {
        (a.archived_at.is_some(), a.next.passed)
            .cmp(&(b.archived_at.is_some(), b.next.passed))
            .then_with(|| match (a.archived_at, b.archived_at) {
                (Some(x), Some(y)) => y.cmp(&x),
                _ if a.next.passed => b.next.at.cmp(&a.next.at),
                _ => a.next.at.cmp(&b.next.at),
            })
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(all)
}

fn revision_of(connection: &Connection, id: &str) -> Result<Option<i64>> {
    Ok(connection
        .query_row(
            "SELECT revision FROM countdowns WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?)
}

/// Creates a countdown. A retried create with the same id returns the
/// original (`false`); the same id with other content is a conflict.
pub fn create_countdown(
    connection: &mut Connection,
    new: NewCountdown,
    now_ms: i64,
) -> Result<(Countdown, bool)> {
    uuid(&new.id, "id")?;
    let valid = fields(
        &new.title,
        new.kind,
        &new.date,
        new.time.as_deref(),
        &new.timezone,
        new.repeats_yearly,
        &new.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id, now_ms)? {
        return if existing.title == valid.title
            && existing.kind == valid.kind
            && existing.date == valid.date
            && existing.time == valid.time
            && existing.timezone == valid.timezone
            && existing.repeats_yearly == valid.repeats_yearly
            && existing.notes == valid.notes
        {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let active: i64 = transaction.query_row(
        "SELECT count(*) FROM countdowns WHERE archived_at IS NULL",
        [],
        |row| row.get(0),
    )?;
    if active >= MAX_COUNTDOWNS {
        return Err(AppError::validation("limit"));
    }
    transaction.execute(
        "INSERT INTO countdowns (id, title, kind, target_date, target_time, timezone,
             repeats_yearly, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            new.id,
            valid.title,
            valid.kind.as_str(),
            valid.date,
            valid.time,
            valid.timezone,
            i64::from(valid.repeats_yearly),
            valid.notes,
            now_ms
        ],
    )?;
    let created = require(&transaction, &new.id, now_ms)?;
    transaction.commit()?;
    Ok((created, true))
}

/// Edits every field. An edit that changes nothing keeps the revision.
pub fn edit_countdown(
    connection: &mut Connection,
    edit: CountdownEdit,
    now_ms: i64,
) -> Result<(Countdown, bool)> {
    uuid(&edit.id, "id")?;
    let valid = fields(
        &edit.title,
        edit.kind,
        &edit.date,
        edit.time.as_deref(),
        &edit.timezone,
        edit.repeats_yearly,
        &edit.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_revision(revision_of(&transaction, &edit.id)?, edit.expected_revision)?;
    let current = require(&transaction, &edit.id, now_ms)?;
    if current.archived_at.is_some() {
        return Err(AppError::validation("archived"));
    }
    let unchanged = current.title == valid.title
        && current.kind == valid.kind
        && current.date == valid.date
        && current.time == valid.time
        && current.timezone == valid.timezone
        && current.repeats_yearly == valid.repeats_yearly
        && current.notes == valid.notes;
    if unchanged {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE countdowns SET title = ?2, kind = ?3, target_date = ?4, target_time = ?5,
             timezone = ?6, repeats_yearly = ?7, notes = ?8, updated_at = ?9, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            valid.title,
            valid.kind.as_str(),
            valid.date,
            valid.time,
            valid.timezone,
            i64::from(valid.repeats_yearly),
            valid.notes,
            now_ms
        ],
    )?;
    let updated = require(&transaction, &edit.id, now_ms)?;
    transaction.commit()?;
    Ok((updated, true))
}

/// Archives or restores. Setting the current state again changes nothing.
pub fn archive_countdown(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Countdown, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_revision(
        revision_of(&transaction, &change.id)?,
        change.expected_revision,
    )?;
    let current = require(&transaction, &change.id, now_ms)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    if !change.archived {
        let active: i64 = transaction.query_row(
            "SELECT count(*) FROM countdowns WHERE archived_at IS NULL",
            [],
            |row| row.get(0),
        )?;
        if active >= MAX_COUNTDOWNS {
            return Err(AppError::validation("limit"));
        }
    }
    transaction.execute(
        "UPDATE countdowns SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let updated = require(&transaction, &change.id, now_ms)?;
    transaction.commit()?;
    Ok((updated, true))
}

/// Permanently deletes a countdown the user removed. A repeated delete of a
/// row that no longer exists is a no-op (`false`).
pub fn delete_countdown(connection: &mut Connection, request: Revisioned) -> Result<bool> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match revision_of(&transaction, &request.id)? {
        None => return Ok(false),
        Some(revision) if revision != request.expected_revision => {
            return Err(AppError::new(ErrorCode::Conflict))
        }
        Some(_) => {}
    }
    transaction.execute("DELETE FROM countdowns WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(true)
}

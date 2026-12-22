//! File-backed, user-initiated external calendar sync. A complete provider
//! snapshot replaces only that source's cache. Homebase never writes upstream
//! or turns a provider event into a local calendar record.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{ics, rule, Span, Stored, StoredException, Window};
use crate::{capture::bump_guard, tasks, time, AppError, ErrorCode, Result};

const MAX_SOURCES: i64 = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub time_zone: String,
    pub enabled: bool,
    pub last_synced_at: Option<i64>,
    pub revision: i64,
    pub event_count: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Connect {
    pub id: String,
    pub name: String,
    pub time_zone: String,
    pub confirmed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetEnabled {
    pub id: String,
    pub expected_revision: i64,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Remove {
    pub id: String,
    pub expected_revision: i64,
    pub confirmed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub id: String,
    pub expected_revision: i64,
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Refresh {
    pub snapshot: Snapshot,
    pub confirmed: bool,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub added: u32,
    pub updated: u32,
    pub removed: u32,
    pub unchanged: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResult {
    pub source: Source,
    pub changes: Changes,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Payload {
    pub title: String,
    pub notes: String,
    pub location: String,
    pub span: Span,
    pub rule: Option<String>,
    pub exceptions: Vec<StoredException>,
}

fn source_row(row: &Row<'_>) -> rusqlite::Result<Source> {
    Ok(Source {
        id: row.get(0)?,
        name: row.get(1)?,
        time_zone: row.get(2)?,
        enabled: row.get(3)?,
        last_synced_at: row.get(4)?,
        revision: row.get(5)?,
        event_count: row.get(6)?,
    })
}

const SOURCE_SELECT: &str = "SELECT id, name, time_zone, enabled, last_synced_at, revision,
    (SELECT count(*) FROM external_calendar_events WHERE source_id = sources.id)
    FROM external_calendar_sources AS sources";

pub fn sources(connection: &Connection) -> Result<Vec<Source>> {
    let mut statement = connection.prepare_cached(&format!("{SOURCE_SELECT} ORDER BY name, id"))?;
    let rows = statement
        .query_map([], source_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn source(connection: &Connection, id: &str) -> Result<Option<Source>> {
    tasks::uuid(id, "id")?;
    Ok(connection
        .query_row(&format!("{SOURCE_SELECT} WHERE id = ?1"), [id], source_row)
        .optional()?)
}

fn require_source(connection: &Connection, id: &str, expected_revision: i64) -> Result<Source> {
    let source = source(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if source.revision != expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(source)
}

pub fn connect(connection: &mut Connection, request: Connect) -> Result<Source> {
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.contains(['\n', '\r', '\0']) {
        return Err(AppError::validation("name"));
    }
    time::zone(&request.time_zone, "timeZone")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(registered) = source(&transaction, &request.id)? {
        if registered.name == name && registered.time_zone == request.time_zone {
            return Ok(registered);
        }
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let count: i64 = transaction.query_row(
        "SELECT count(*) FROM external_calendar_sources",
        [],
        |row| row.get(0),
    )?;
    if count >= MAX_SOURCES {
        return Err(AppError::validation("sources"));
    }
    transaction.execute(
        "INSERT INTO external_calendar_sources (id, name, time_zone, enabled) VALUES (?1, ?2, ?3, 1)",
        params![request.id, name, request.time_zone],
    )?;
    let value = source(&transaction, &request.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(value)
}

pub fn set_enabled(connection: &mut Connection, request: SetEnabled) -> Result<Source> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let stored = require_source(&transaction, &request.id, request.expected_revision)?;
    if stored.enabled == request.enabled {
        return Ok(stored);
    }
    bump_guard(stored.revision)?;
    transaction.execute(
        "UPDATE external_calendar_sources SET enabled = ?2, revision = revision + 1 WHERE id = ?1",
        params![request.id, request.enabled],
    )?;
    let value = source(&transaction, &request.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(value)
}

pub fn remove(connection: &mut Connection, request: Remove) -> Result<bool> {
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_source(&transaction, &request.id, request.expected_revision)?;
    transaction.execute(
        "DELETE FROM external_calendar_sources WHERE id = ?1",
        [&request.id],
    )?;
    transaction.commit()?;
    Ok(true)
}

struct Prepared {
    rows: Vec<(String, Payload)>,
    previous: HashMap<String, String>,
    changes: Changes,
}

fn prepare(connection: &Connection, snapshot: &Snapshot) -> Result<Prepared> {
    let source = require_source(connection, &snapshot.id, snapshot.expected_revision)?;
    if !source.enabled {
        return Err(AppError::new(ErrorCode::Permission));
    }
    let rows = ics::snapshot(&snapshot.content, &source.time_zone)?;
    let mut statement = connection.prepare_cached(
        "SELECT provider_uid, payload FROM external_calendar_events WHERE source_id = ?1",
    )?;
    let previous = statement
        .query_map([&snapshot.id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;
    let mut changes = Changes::default();
    for (uid, data) in &rows {
        match previous.get(uid) {
            None => changes.added += 1,
            Some(payload) if decode(payload)? == *data => changes.unchanged += 1,
            Some(_) => changes.updated += 1,
        }
    }
    changes.removed =
        u32::try_from(previous.len()).unwrap_or_default() - changes.updated - changes.unchanged;
    Ok(Prepared {
        rows,
        previous,
        changes,
    })
}

pub fn preview(connection: &Connection, snapshot: &Snapshot) -> Result<Changes> {
    Ok(prepare(connection, snapshot)?.changes)
}

fn decode(payload: &str) -> Result<Payload> {
    serde_json::from_str(payload).map_err(|_| AppError::new(ErrorCode::Unavailable))
}

fn recurrence(payload: &Payload) -> Result<Option<rule::Rule>> {
    payload
        .rule
        .as_deref()
        .map(|text| rule::Rule::from_rrule(text).ok_or(AppError::new(ErrorCode::Unavailable)))
        .transpose()
}

fn date_bounds(payload: &Payload) -> Result<(String, Option<String>)> {
    let mut first = payload.span.start_date.clone();
    let mut last = if let Some(rule) = recurrence(payload)? {
        let length = rule::parse_date(&payload.span.end_date)
            .ok_or(AppError::validation("event"))?
            - payload.span.start_day();
        rule.last_date(payload.span.start_day())
            .map(|date| rule::format_date(date + length))
    } else {
        Some(payload.span.end_date.clone())
    };
    for exception in &payload.exceptions {
        if let Some((_, _, _, span)) = &exception.replacement {
            if span.start_date < first {
                first.clone_from(&span.start_date);
            }
            if let Some(last) = &mut last {
                if span.end_date > *last {
                    last.clone_from(&span.end_date);
                }
            }
        }
    }
    // ISO storage uses four-digit years. A recurrence may extend past that range.
    Ok((first, last.filter(|date| date.len() == 10)))
}

fn event_id(source_id: &str, uid: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"homebase:external-calendar-event\0");
    digest.update(source_id.as_bytes());
    digest.update([0]);
    digest.update(uid.as_bytes());
    let hash = digest.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80; // UUID v8, application-defined
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes).to_string()
}

pub fn refresh(connection: &mut Connection, request: Refresh, now: i64) -> Result<RefreshResult> {
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    // Parse/diff before starting the write transaction. The revision is
    // checked again inside the transaction before replacing the cache.
    let Prepared {
        rows,
        mut previous,
        changes,
    } = prepare(connection, &request.snapshot)?;
    let id = request.snapshot.id;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let stored = require_source(&transaction, &id, request.snapshot.expected_revision)?;
    bump_guard(stored.revision)?;
    for (uid, payload) in rows {
        if previous
            .remove(&uid)
            .as_deref()
            .map(decode)
            .transpose()?
            .as_ref()
            == Some(&payload)
        {
            continue;
        }
        let (first, last) = date_bounds(&payload)?;
        let data =
            serde_json::to_string(&payload).map_err(|_| AppError::new(ErrorCode::Unexpected))?;
        transaction.execute(
            "INSERT INTO external_calendar_events (id, source_id, provider_uid, payload, first_date, last_date, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (source_id, provider_uid) DO UPDATE SET payload = excluded.payload,
                first_date = excluded.first_date, last_date = excluded.last_date, updated_at = excluded.updated_at",
            params![event_id(&id, &uid), id, uid, data, first, last, now],
        )?;
    }
    for uid in previous.keys() {
        transaction.execute(
            "DELETE FROM external_calendar_events WHERE source_id = ?1 AND provider_uid = ?2",
            params![id, uid],
        )?;
    }
    transaction.execute(
        "UPDATE external_calendar_sources SET last_synced_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, now],
    )?;
    let source = source(&transaction, &id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(RefreshResult { source, changes })
}

type Cached = (Stored, Vec<StoredException>);

const EVENT_SELECT: &str =
    "SELECT events.id, events.payload, events.updated_at, sources.name, sources.revision
    FROM external_calendar_events AS events JOIN external_calendar_sources AS sources
    ON events.source_id = sources.id WHERE sources.enabled = 1";

fn cache(row: &Row<'_>) -> rusqlite::Result<(String, String, i64, String, i64)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
    ))
}

fn stored(
    (id, json, updated_at, name, revision): (String, String, i64, String, i64),
) -> Result<Cached> {
    let payload = decode(&json)?;
    let rule = recurrence(&payload)?;
    Ok((
        Stored {
            id,
            title: payload.title,
            notes: payload.notes,
            location: payload.location,
            area_id: None,
            task_id: None,
            span: payload.span,
            rule,
            ics_uid: None,
            imported_at: None,
            external_source: Some(name),
            created_at: updated_at,
            updated_at,
            revision,
        },
        payload.exceptions,
    ))
}

pub(super) fn get(connection: &Connection, id: &str) -> Result<Option<Cached>> {
    connection
        .query_row(&format!("{EVENT_SELECT} AND events.id = ?1"), [id], cache)
        .optional()?
        .map(stored)
        .transpose()
}

pub(super) fn in_range(connection: &Connection, window: &Window) -> Result<Vec<Cached>> {
    // A local start/end date can differ from the same instant in another
    // zone. Expand the SQL shortlist and use exact overlap after expansion.
    let above = time::date(&window.to, "to")?
        .checked_add(jiff::Span::new().days(2))
        .unwrap_or(jiff::civil::Date::MAX);
    let below = time::date(&window.from, "from")?
        .checked_add(jiff::Span::new().days(-2))
        .unwrap_or(jiff::civil::Date::MIN);
    let mut statement = connection.prepare_cached(&format!(
        "{EVENT_SELECT} AND first_date <= ?1 AND (last_date IS NULL OR last_date >= ?2)"
    ))?;
    let rows = statement.query_map(
        params![time::format_date(above), time::format_date(below)],
        cache,
    )?;
    rows.map(|row| stored(row?)).collect()
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(&format!("{SOURCE_SELECT} LIMIT 0"))?;
    connection.prepare(&format!(
        "{EVENT_SELECT} AND provider_uid IS NOT NULL AND first_date = last_date LIMIT 0"
    ))?;
    Ok(())
}

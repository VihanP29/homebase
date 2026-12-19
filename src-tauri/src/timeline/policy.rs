//! Per-kind recording policy. A kind records unless the user turned it off;
//! nothing records while the global Record activity setting is off.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{kind_of, Group, KINDS};
use crate::{settings, AppError, ErrorCode, Result};

const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindPolicy {
    pub event_type: String,
    pub group: Group,
    pub label: String,
    pub recording: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSettings {
    /// The global Record activity setting (Settings → Activity history).
    pub record_activity: bool,
    pub kinds: Vec<KindPolicy>,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KindChange {
    pub event_type: String,
    pub recording: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyUpdate {
    pub expected_revision: i64,
    /// Kinds to change; kinds left out keep their setting.
    pub kinds: Vec<KindChange>,
}

/// Whether events of `event_type` are recorded under the per-kind policy
/// (the global setting is checked separately by `activity::insert`).
pub fn records(connection: &Connection, event_type: &str) -> Result<bool> {
    let recording: Option<bool> = connection
        .query_row(
            "SELECT recording FROM timeline_kind_policy WHERE event_type = ?1",
            [event_type],
            |row| row.get(0),
        )
        .optional()?;
    Ok(recording.unwrap_or(true))
}

pub fn read_policy(connection: &Connection) -> Result<TimelineSettings> {
    let record_activity = settings::read(connection)?.preferences.record_activity;
    let revision: i64 = connection.query_row(
        "SELECT revision FROM timeline_policy WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    let mut statement =
        connection.prepare("SELECT event_type, recording FROM timeline_kind_policy")?;
    let stored = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
        })?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;
    let kinds = KINDS
        .iter()
        .map(|kind| KindPolicy {
            event_type: kind.event_type.to_owned(),
            group: kind.group,
            label: kind.label.to_owned(),
            recording: stored.get(kind.event_type).copied().unwrap_or(true),
        })
        .collect();
    Ok(TimelineSettings {
        record_activity,
        kinds,
        revision,
    })
}

/// Applies the changes under a revision check. Returns the new settings and
/// whether anything changed. Existing history is never removed.
pub fn update_policy(
    connection: &mut Connection,
    update: PolicyUpdate,
    now_ms: i64,
) -> Result<(TimelineSettings, bool)> {
    if !(0..=MAX_REVISION).contains(&update.expected_revision) {
        return Err(AppError::validation("expectedRevision"));
    }
    if update.kinds.is_empty() || update.kinds.len() > KINDS.len() {
        return Err(AppError::validation("kinds"));
    }
    let mut seen = HashSet::new();
    for change in &update.kinds {
        if kind_of(&change.event_type).is_none() || !seen.insert(change.event_type.as_str()) {
            return Err(AppError::validation("eventType"));
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = read_policy(&transaction)?;
    if current.revision != update.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let changed: Vec<&KindChange> = update
        .kinds
        .iter()
        .filter(|change| {
            current.kinds.iter().any(|kind| {
                kind.event_type == change.event_type && kind.recording != change.recording
            })
        })
        .collect();
    if changed.is_empty() {
        transaction.commit()?;
        return Ok((current, false));
    }
    if current.revision == MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    for change in changed {
        transaction.execute(
            "INSERT INTO timeline_kind_policy (event_type, recording, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (event_type) DO UPDATE SET recording = excluded.recording,
                 updated_at = excluded.updated_at",
            params![change.event_type, change.recording, now_ms],
        )?;
    }
    let updated = transaction.execute(
        "UPDATE timeline_policy SET revision = revision + 1, updated_at = ?1
         WHERE id = 1 AND revision = ?2",
        params![now_ms, current.revision],
    )?;
    if updated != 1 {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let settings = read_policy(&transaction)?;
    transaction.commit()?;
    Ok((settings, true))
}

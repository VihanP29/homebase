//! Weekly Reset writes. Creates take client ids (a retried start returns the
//! same review), every edit checks the review's revision, and related
//! changes commit in one transaction. Actions on other modules' data go
//! through those modules: rescheduling through `tasks::reschedule_many`
//! (planned date only, never the due date), archiving through
//! `capture::inbox::set_archived` and `explore::set_archived`. The database
//! worker runs one job at a time, so a revision checked here still holds
//! when that module's own transaction runs.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    local_today, monday_of, normalize_sections, parse_sections, require, sections_json, settings,
    uuid, week, Priority, Review, ReviewSettings, ReviewState, Section, Snapshot, SnapshotPriority,
    TargetType, MAX_HIGHLIGHTS, MAX_HIGHLIGHT_CHARS, MAX_NOTE_CHARS, MAX_PRIORITIES,
    MAX_REFLECTION_CHARS, MAX_SNAPSHOT_BYTES, MAX_WEEKS_BACK, SNAPSHOT_VERSION,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{self, inbox::ArchiveRequest, Revisioned},
    explore, tasks, time, AppError, ErrorCode, Result,
};

const MAX_REVISION: i64 = 9_007_199_254_740_991;

fn conflict(field: &'static str) -> AppError {
    AppError {
        field: Some(field),
        ..AppError::new(ErrorCode::Conflict)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartReview {
    /// Client-generated so a retried start returns the same review.
    pub id: String,
    /// The user's IANA zone; the week is read in it.
    pub time_zone: String,
    /// A missed earlier week (a Monday); this week when absent.
    #[serde(default)]
    pub week_start: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartResult {
    pub review: Review,
    /// False when the week already had a review (draft resumed or completed).
    pub created: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriorityInput {
    /// Client-generated; an existing id keeps its check mark.
    pub id: String,
    pub target_type: TargetType,
    /// Null only for a kept priority whose target was deleted.
    pub target_id: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HighlightInput {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub source_key: Option<String>,
}

/// Draft changes; absent fields are left as they are. Lists are full
/// replacements in display order.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewEdit {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub skipped_sections: Option<Vec<Section>>,
    #[serde(default)]
    pub reflection: Option<String>,
    #[serde(default)]
    pub priorities: Option<Vec<PriorityInput>>,
    #[serde(default)]
    pub highlights: Option<Vec<HighlightInput>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompleteReview {
    pub id: String,
    pub expected_revision: i64,
    /// The user explicitly chose to keep the reflection in the snapshot.
    #[serde(default)]
    pub include_reflection: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JournalSave {
    pub id: String,
    pub expected_revision: i64,
    /// Client id for a new entry (ignored when updating the linked one).
    pub entry_id: String,
    /// Required to update an already linked entry.
    #[serde(default)]
    pub expected_entry_revision: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriorityDone {
    pub id: String,
    pub expected_revision: i64,
    pub done: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RescheduleTask {
    pub review_id: String,
    pub task_id: String,
    pub expected_revision: i64,
    /// Null clears the planned date (back to the backlog).
    pub planned_date: Option<String>,
}

/// Archive a capture or an Explore item from the review.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveTarget {
    pub review_id: String,
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsUpdate {
    pub expected_revision: i64,
    pub default_skipped_sections: Vec<Section>,
}

struct Current {
    state: ReviewState,
    revision: i64,
    week_start: String,
    time_zone: String,
    skipped: Vec<Section>,
    reflection: String,
    journal_entry_id: Option<String>,
}

fn current(connection: &Connection, id: &str) -> Result<Current> {
    connection
        .query_row(
            "SELECT state, revision, week_start, timezone, skipped_sections, reflection, journal_entry_id
             FROM weekly_reviews WHERE id = ?1",
            [id],
            |row| {
                Ok(Current {
                    state: ReviewState::parse(&row.get::<_, String>(0)?)?,
                    revision: row.get(1)?,
                    week_start: row.get(2)?,
                    time_zone: row.get(3)?,
                    skipped: parse_sections(&row.get::<_, String>(4)?)?,
                    reflection: row.get(5)?,
                    journal_entry_id: row.get(6)?,
                })
            },
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))
}

fn checked(connection: &Connection, id: &str, expected_revision: i64) -> Result<Current> {
    uuid(id, "id")?;
    let current = current(connection, id)?;
    if current.revision != expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(current)
}

fn draft(current: &Current) -> Result<()> {
    if current.state == ReviewState::Completed {
        return Err(conflict("state"));
    }
    Ok(())
}

fn touch(transaction: &Transaction<'_>, id: &str, now_ms: i64) -> Result<()> {
    transaction.execute(
        "UPDATE weekly_reviews SET updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, now_ms],
    )?;
    Ok(())
}

pub fn start(
    connection: &mut Connection,
    request: StartReview,
    now_ms: i64,
) -> Result<StartResult> {
    uuid(&request.id, "id")?;
    let zone = time::zone(&request.time_zone, "timeZone")?;
    let this_week = monday_of(local_today(&zone, now_ms)?)?;
    let week_start = match request.week_start.as_deref() {
        None => this_week,
        Some(value) => {
            let date = time::date(value, "weekStart")?;
            let earliest = time::add_days(this_week, -7 * MAX_WEEKS_BACK)?;
            if monday_of(date)? != date || date > this_week || date < earliest {
                return Err(AppError::validation("weekStart"));
            }
            date
        }
    };
    let week_start = time::format_date(week_start);
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<String> = transaction
        .query_row(
            "SELECT id FROM weekly_reviews WHERE week_start = ?1",
            [&week_start],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        // One review per week: resume it (any client id).
        let review = require(&transaction, &id)?;
        return Ok(StartResult {
            review,
            created: false,
        });
    }
    let taken: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM weekly_reviews WHERE id = ?1)",
        [&request.id],
        |row| row.get(0),
    )?;
    if taken {
        return Err(conflict("id"));
    }
    let defaults = settings(&transaction)?.default_skipped_sections;
    transaction.execute(
        "INSERT INTO weekly_reviews (id, week_start, timezone, skipped_sections, started_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![
            request.id,
            week_start,
            request.time_zone,
            sections_json(&defaults),
            now_ms
        ],
    )?;
    let review = require(&transaction, &request.id)?;
    transaction.commit()?;
    Ok(StartResult {
        review,
        created: true,
    })
}

/// The live title of an eligible priority target.
fn target_title(connection: &Connection, kind: TargetType, id: &str) -> Result<String> {
    uuid(id, "priorityTarget")?;
    let title: Option<String> = match kind {
        TargetType::Task => tasks::get(connection, id)?
            .filter(|task| task.status == tasks::Status::Open)
            .map(|task| task.title),
        TargetType::Project => connection
            .query_row(
                "SELECT name FROM projects WHERE id = ?1 AND archived_at IS NULL AND status <> 'completed'",
                [id],
                |row| row.get(0),
            )
            .optional()?,
        TargetType::LearningTopic => connection
            .query_row(
                "SELECT title FROM learning_topics WHERE id = ?1 AND archived_at IS NULL",
                [id],
                |row| row.get(0),
            )
            .optional()?,
        TargetType::Goal => connection
            .query_row(
                "SELECT title FROM goals WHERE id = ?1 AND archived_at IS NULL
                 AND state IN ('active', 'paused')",
                [id],
                |row| row.get(0),
            )
            .optional()?,
    };
    title.ok_or(AppError::validation("priorityTarget"))
}

struct StoredPriority {
    target_type: TargetType,
    target_id: Option<String>,
    title: String,
    note: String,
    done_at: Option<i64>,
    created_at: i64,
    revision: i64,
}

fn stored_priorities(
    connection: &Connection,
    review_id: &str,
) -> Result<Vec<(String, StoredPriority)>> {
    let mut statement = connection.prepare(
        "SELECT id, target_type, coalesce(task_id, project_id, topic_id, goal_id), title_snapshot,
                note, done_at, created_at, revision
         FROM weekly_review_priorities WHERE review_id = ?1 ORDER BY rank",
    )?;
    let rows = statement
        .query_map([review_id], |row| {
            Ok((
                row.get(0)?,
                StoredPriority {
                    target_type: TargetType::parse(&row.get::<_, String>(1)?)?,
                    target_id: row.get(2)?,
                    title: row.get(3)?,
                    note: row.get(4)?,
                    done_at: row.get(5)?,
                    created_at: row.get(6)?,
                    revision: row.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn write_priorities(
    transaction: &Transaction<'_>,
    review_id: &str,
    inputs: &[PriorityInput],
    now_ms: i64,
) -> Result<bool> {
    if inputs.len() > MAX_PRIORITIES {
        return Err(AppError::validation("priorities"));
    }
    let old = stored_priorities(transaction, review_id)?;
    let by_id: HashMap<&str, &StoredPriority> =
        old.iter().map(|(id, row)| (id.as_str(), row)).collect();
    let mut ids = HashSet::new();
    let mut targets = HashSet::new();
    let mut next: Vec<(String, StoredPriority)> = Vec::new();
    for input in inputs {
        uuid(&input.id, "priorityId")?;
        if !ids.insert(input.id.clone()) {
            return Err(AppError::validation("priorityId"));
        }
        if input.note.chars().count() > MAX_NOTE_CHARS {
            return Err(AppError::validation("priorityNote"));
        }
        let previous = by_id.get(input.id.as_str());
        if previous.is_none() {
            let elsewhere: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM weekly_review_priorities WHERE id = ?1)",
                [&input.id],
                |row| row.get(0),
            )?;
            if elsewhere {
                return Err(AppError::validation("priorityId"));
            }
        }
        let title = match (&input.target_id, previous) {
            (Some(target), _) => target_title(transaction, input.target_type, target)?,
            // A kept priority whose target was deleted keeps its title.
            (None, Some(previous))
                if previous.target_id.is_none() && previous.target_type == input.target_type =>
            {
                previous.title.clone()
            }
            (None, _) => return Err(AppError::validation("priorityTarget")),
        };
        if let Some(target) = &input.target_id {
            if !targets.insert((input.target_type, target.clone())) {
                return Err(AppError::validation("priorityTarget"));
            }
        }
        let keep = previous.filter(|previous| {
            previous.target_type == input.target_type && previous.target_id == input.target_id
        });
        next.push((
            input.id.clone(),
            StoredPriority {
                target_type: input.target_type,
                target_id: input.target_id.clone(),
                title,
                note: input.note.trim().to_owned(),
                done_at: keep.and_then(|previous| previous.done_at),
                created_at: keep.map_or(now_ms, |previous| previous.created_at),
                revision: keep.map_or(0, |previous| previous.revision),
            },
        ));
    }
    let same = old.len() == next.len()
        && old.iter().zip(&next).all(|((a_id, a), (b_id, b))| {
            a_id == b_id
                && a.target_type == b.target_type
                && a.target_id == b.target_id
                && a.title == b.title
                && a.note == b.note
        });
    if same {
        return Ok(false);
    }
    transaction.execute(
        "DELETE FROM weekly_review_priorities WHERE review_id = ?1",
        [review_id],
    )?;
    for (rank, (id, row)) in next.iter().enumerate() {
        let target = |kind: TargetType| {
            (row.target_type == kind)
                .then_some(row.target_id.as_deref())
                .flatten()
        };
        transaction.execute(
            "INSERT INTO weekly_review_priorities (id, review_id, target_type, task_id, project_id,
                 topic_id, goal_id, title_snapshot, rank, note, done_at, created_at, revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                id,
                review_id,
                row.target_type.as_str(),
                target(TargetType::Task),
                target(TargetType::Project),
                target(TargetType::LearningTopic),
                target(TargetType::Goal),
                crate::capture::truncate(&row.title, 500),
                i64::try_from(rank).unwrap_or(0),
                row.note,
                row.done_at,
                row.created_at,
                row.revision
            ],
        )?;
    }
    Ok(true)
}

fn write_highlights(
    transaction: &Transaction<'_>,
    review_id: &str,
    inputs: &[HighlightInput],
    now_ms: i64,
) -> Result<bool> {
    if inputs.len() > MAX_HIGHLIGHTS {
        return Err(AppError::validation("highlights"));
    }
    let mut ids = HashSet::new();
    let mut next = Vec::new();
    for input in inputs {
        uuid(&input.id, "highlightId")?;
        if !ids.insert(input.id.clone()) {
            return Err(AppError::validation("highlightId"));
        }
        let text = input.text.trim();
        if text.is_empty() || text.chars().count() > MAX_HIGHLIGHT_CHARS {
            return Err(AppError::validation("highlightText"));
        }
        let source = match input.source_key.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(key) if key.chars().count() > 80 => {
                return Err(AppError::validation("highlightSource"))
            }
            Some(key) => Some(key.to_owned()),
        };
        next.push((input.id.clone(), text.to_owned(), source));
    }
    let old: Vec<(String, String, Option<String>)> = {
        let mut statement = transaction.prepare(
            "SELECT id, text, source_key FROM weekly_review_highlights WHERE review_id = ?1
             ORDER BY position",
        )?;
        let rows = statement
            .query_map([review_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    if old == next {
        return Ok(false);
    }
    transaction.execute(
        "DELETE FROM weekly_review_highlights WHERE review_id = ?1",
        [review_id],
    )?;
    for (position, (id, text, source)) in next.iter().enumerate() {
        let taken: Option<String> = transaction
            .query_row(
                "SELECT review_id FROM weekly_review_highlights WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if taken.is_some() {
            return Err(AppError::validation("highlightId"));
        }
        transaction.execute(
            "INSERT INTO weekly_review_highlights (id, review_id, position, text, source_key, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                review_id,
                i64::try_from(position).unwrap_or(0),
                text,
                source,
                now_ms
            ],
        )?;
    }
    Ok(true)
}

pub fn edit(connection: &mut Connection, edit: ReviewEdit, now_ms: i64) -> Result<(Review, bool)> {
    if let Some(reflection) = &edit.reflection {
        if reflection.chars().count() > MAX_REFLECTION_CHARS {
            return Err(AppError::validation("reflection"));
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = checked(&transaction, &edit.id, edit.expected_revision)?;
    draft(&current)?;
    let mut changed = false;
    if let Some(sections) = &edit.skipped_sections {
        let sections = normalize_sections(sections);
        if sections != current.skipped {
            transaction.execute(
                "UPDATE weekly_reviews SET skipped_sections = ?2 WHERE id = ?1",
                params![edit.id, sections_json(&sections)],
            )?;
            changed = true;
        }
    }
    if let Some(reflection) = &edit.reflection {
        if *reflection != current.reflection {
            transaction.execute(
                "UPDATE weekly_reviews SET reflection = ?2 WHERE id = ?1",
                params![edit.id, reflection],
            )?;
            changed = true;
        }
    }
    if let Some(priorities) = &edit.priorities {
        changed |= write_priorities(&transaction, &edit.id, priorities, now_ms)?;
    }
    if let Some(highlights) = &edit.highlights {
        changed |= write_highlights(&transaction, &edit.id, highlights, now_ms)?;
    }
    if changed {
        touch(&transaction, &edit.id, now_ms)?;
    }
    let review = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((review, changed))
}

/// Freezes the review. A retried completion returns the completed review.
pub fn complete(
    connection: &mut Connection,
    request: CompleteReview,
    now_ms: i64,
) -> Result<(Review, bool)> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing = current(&transaction, &request.id)?;
    if existing.state == ReviewState::Completed {
        let review = require(&transaction, &request.id)?;
        return Ok((review, false));
    }
    let current = checked(&transaction, &request.id, request.expected_revision)?;
    let zone = time::zone(&current.time_zone, "timeZone")?;
    let week = week::compute(
        &transaction,
        &current.week_start,
        &zone,
        &current.skipped,
        now_ms,
    )?;
    let review = require(&transaction, &request.id)?;
    let reflection = current.reflection.trim();
    let snapshot = Snapshot {
        version: SNAPSHOT_VERSION,
        week_start: current.week_start.clone(),
        week_end: week.week_end.clone(),
        time_zone: current.time_zone.clone(),
        completed_at: now_ms,
        skipped_sections: current.skipped.clone(),
        week,
        priorities: review
            .priorities
            .iter()
            .map(|priority| SnapshotPriority {
                target_type: priority.target_type,
                target_id: priority.target_id.clone(),
                title: priority.title.clone(),
                rank: priority.rank,
                note: priority.note.clone(),
            })
            .collect(),
        highlights: review
            .highlights
            .iter()
            .map(|highlight| highlight.text.clone())
            .collect(),
        // Private unless the user explicitly included it.
        reflection: (request.include_reflection && !reflection.is_empty())
            .then(|| current.reflection.clone()),
    };
    let json = serde_json::to_string(&snapshot)?;
    if json.len() > MAX_SNAPSHOT_BYTES {
        return Err(AppError::validation("snapshot"));
    }
    transaction.execute(
        "UPDATE weekly_reviews SET state = 'completed', snapshot_json = ?2, completed_at = ?3,
             updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![request.id, json, now_ms],
    )?;
    let id = Uuid::parse_str(&request.id).map_err(|_| AppError::validation("id"))?;
    activity::record(
        &transaction,
        Activity {
            kind: ActivityKind::WeeklyResetCompleted,
            entity_id: id,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(id),
        },
    )?;
    let review = require(&transaction, &request.id)?;
    transaction.commit()?;
    Ok((review, true))
}

/// Keeps the reflection as a private `weekly` journal entry (plain SQL on
/// 022's core columns), or updates the linked entry with a revision check.
pub fn save_to_journal(
    connection: &mut Connection,
    request: JournalSave,
    now_ms: i64,
) -> Result<(Review, bool)> {
    uuid(&request.entry_id, "entryId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = checked(&transaction, &request.id, request.expected_revision)?;
    if current.reflection.trim().is_empty() {
        return Err(AppError::validation("reflection"));
    }
    let linked: Option<(i64, String, bool)> = match &current.journal_entry_id {
        Some(id) => transaction
            .query_row(
                "SELECT revision, body, archived_at IS NULL FROM journal_entries WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?,
        None => None,
    };
    let changed = match (linked, &current.journal_entry_id) {
        (Some((revision, body, true)), Some(entry)) => {
            if request.expected_entry_revision != Some(revision) {
                return Err(conflict("journalEntry"));
            }
            if body == current.reflection {
                false
            } else {
                transaction.execute(
                    "UPDATE journal_entries SET body = ?2, updated_at = ?3, revision = revision + 1
                     WHERE id = ?1",
                    params![entry, current.reflection, now_ms],
                )?;
                true
            }
        }
        _ => {
            let taken: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM journal_entries WHERE id = ?1)",
                [&request.entry_id],
                |row| row.get(0),
            )?;
            if taken {
                return Err(conflict("entryId"));
            }
            let zone = time::zone(&current.time_zone, "timeZone")?;
            let today = time::format_date(local_today(&zone, now_ms)?);
            let week_end = super::week_end(&current.week_start)?;
            let local_date = if week_end < today { week_end } else { today };
            transaction.execute(
                "INSERT INTO journal_entries (id, local_date, entry_type, title, body, privacy,
                     allow_rediscovery, created_at, updated_at)
                 VALUES (?1, ?2, 'weekly', ?3, ?4, 'private', 0, ?5, ?5)",
                params![
                    request.entry_id,
                    local_date,
                    format!("Weekly reflection · week of {}", current.week_start),
                    current.reflection,
                    now_ms
                ],
            )?;
            transaction.execute(
                "UPDATE weekly_reviews SET journal_entry_id = ?2 WHERE id = ?1",
                params![request.id, request.entry_id],
            )?;
            // Lead (M5): the same textless event the Journal records.
            let entry_uuid =
                Uuid::parse_str(&request.entry_id).map_err(|_| AppError::validation("entryId"))?;
            activity::record(
                &transaction,
                Activity {
                    kind: ActivityKind::JournalEntryCreated,
                    entity_id: entry_uuid,
                    area_id: None,
                    occurred_at_ms: now_ms,
                    operation_id: Some(entry_uuid),
                },
            )?;
            true
        }
    };
    if changed {
        touch(&transaction, &request.id, now_ms)?;
    }
    let review = require(&transaction, &request.id)?;
    transaction.commit()?;
    Ok((review, changed))
}

/// Checks a priority off (or back on), in a draft or a completed review.
pub fn set_priority_done(
    connection: &mut Connection,
    change: PriorityDone,
    now_ms: i64,
) -> Result<(Priority, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (review_id, revision, done_at): (String, i64, Option<i64>) = transaction
        .query_row(
            "SELECT review_id, revision, done_at FROM weekly_review_priorities WHERE id = ?1",
            [&change.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    if revision != change.expected_revision || revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let changed = done_at.is_some() != change.done;
    if changed {
        transaction.execute(
            "UPDATE weekly_review_priorities SET done_at = ?2, revision = revision + 1 WHERE id = ?1",
            params![change.id, change.done.then_some(now_ms)],
        )?;
    }
    let priority = super::priorities(&transaction, &review_id)?
        .into_iter()
        .find(|priority| priority.id == change.id)
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    transaction.commit()?;
    Ok((priority, changed))
}

fn require_draft(connection: &Connection, review_id: &str) -> Result<()> {
    uuid(review_id, "reviewId")?;
    draft(&current(connection, review_id)?)
}

/// Moves a task's planned date (never its due date) from the review.
pub fn reschedule_task(
    connection: &mut Connection,
    request: RescheduleTask,
    now_ms: i64,
) -> Result<bool> {
    require_draft(connection, &request.review_id)?;
    uuid(&request.task_id, "taskId")?;
    let task =
        tasks::get(connection, &request.task_id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if task.revision != request.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if task.status != tasks::Status::Open {
        return Err(conflict("taskId"));
    }
    tasks::reschedule_many(
        connection,
        tasks::Reschedule {
            ids: vec![request.task_id],
            planned_date: request.planned_date,
            someday: false,
        },
        now_ms,
    )
}

pub fn archive_capture(
    connection: &mut Connection,
    request: ArchiveTarget,
    now_ms: i64,
) -> Result<bool> {
    require_draft(connection, &request.review_id)?;
    capture::uuid(&request.id, "id")?;
    let (_, changed) = capture::inbox::set_archived(
        connection,
        ArchiveRequest {
            items: vec![Revisioned {
                id: request.id,
                expected_revision: request.expected_revision,
            }],
            archived: true,
        },
        now_ms,
    )?;
    Ok(changed)
}

pub fn archive_explore_item(
    connection: &mut Connection,
    request: ArchiveTarget,
    now_ms: i64,
) -> Result<bool> {
    require_draft(connection, &request.review_id)?;
    let (_, changed) = explore::set_archived(
        connection,
        explore::ArchiveChange {
            id: request.id,
            expected_revision: request.expected_revision,
            archived: true,
        },
        now_ms,
    )?;
    Ok(changed)
}

pub fn update_settings(
    connection: &mut Connection,
    update: SettingsUpdate,
) -> Result<(ReviewSettings, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = settings(&transaction)?;
    if current.revision != update.expected_revision || current.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let sections = normalize_sections(&update.default_skipped_sections);
    let changed = sections != current.default_skipped_sections;
    if changed {
        transaction.execute(
            "UPDATE weekly_review_settings SET default_skipped_sections = ?1,
                 revision = revision + 1 WHERE id = 1",
            [sections_json(&sections)],
        )?;
    }
    let settings = settings(&transaction)?;
    transaction.commit()?;
    Ok((settings, changed))
}

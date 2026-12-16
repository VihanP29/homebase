//! Recurring task series (Agent G, migration `012_reminders.sql`).
//!
//! A series is a task template plus a rule (`rule.rs`). Every occurrence is a
//! real task row linked through `recurrence_occurrences`, so completion,
//! history, search and every task surface keep working unchanged.
//!
//! Policy (ADR-036):
//! - Materialization is bounded and date based: rule dates from today through
//!   `HORIZON_DAYS` ahead, plus the next rule date when none is in that window,
//!   at most `MAX_NEW_PER_PASS` per pass. Only the latest missed date is back
//!   filled. It is idempotent (one row per series and date) and runs at
//!   launch, on date change, and after series changes.
//! - Completing an occurrence is an ordinary task status change. It never
//!   touches another occurrence, and materialization does not depend on it.
//! - "This occurrence" edits are ordinary task edits; the occurrence is then
//!   detached. Series edits update the template and the future (today on),
//!   open, untouched occurrences only. An occurrence whose content differs from
//!   the previous template is treated as edited and detached automatically.
//!   Past and completed occurrences are history and never change.
//! - Removing future occurrences (rule change, end) archives their tasks and
//!   marks the rows cancelled; nothing is deleted.

pub mod rule;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use jiff::civil::Date;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{tags, tasks, time, AppError, ErrorCode, Result};
pub use rule::{Frequency, RuleSpec};

/// Days ahead of today that materialization fills.
pub const HORIZON_DAYS: i64 = 7;
/// Upper bound of occurrences created by one pass for one series.
pub const MAX_NEW_PER_PASS: usize = 31;
/// Occurrences returned in a series history.
pub const HISTORY_LIMIT: usize = 60;
const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    /// The occurrence date is the task's deadline.
    Due,
    /// The occurrence date is the task's planned date.
    Planned,
}

impl Anchor {
    fn as_str(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::Planned => "planned",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "due" => Ok(Self::Due),
            "planned" => Ok(Self::Planned),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesState {
    Active,
    Paused,
    Ended,
}

impl SeriesState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Ended => "ended",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "active" => Ok(Self::Active),
            "paused" => Ok(Self::Paused),
            "ended" => Ok(Self::Ended),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OccurrenceState {
    Active,
    Skipped,
    Cancelled,
}

impl OccurrenceState {
    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "active" => Ok(Self::Active),
            "skipped" => Ok(Self::Skipped),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

/// Fields copied into each new occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Template {
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub list_id: String,
    #[serde(default)]
    pub priority: Option<u8>,
    #[serde(default)]
    pub estimate_minutes: Option<u32>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub id: String,
    pub template: Template,
    pub rule: RuleSpec,
    pub anchor: Anchor,
    pub time_zone: String,
    pub materialized_through: Option<String>,
    pub state: SeriesState,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    pub series_id: String,
    pub occurrence_date: String,
    /// `None` after the task was permanently deleted.
    pub task_id: Option<String>,
    pub state: OccurrenceState,
    pub detached: bool,
    pub task_title: Option<String>,
    pub task_status: Option<tasks::Status>,
    pub completed_at: Option<i64>,
    pub archived: bool,
}

/// The recurrence of one task, for the task inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecurrence {
    pub series: Series,
    pub occurrence: Occurrence,
    /// Whether this task's content differs from the series template.
    pub diverged: bool,
    /// Most recent first, at most `HISTORY_LIMIT`.
    pub history: Vec<Occurrence>,
}

/// Create a series, either from an existing task (which becomes the first
/// occurrence and supplies the template) or from a template.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSeries {
    /// Client-generated so a retried create returns the same series.
    pub id: String,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub template: Option<Template>,
    pub rule: RuleSpec,
    pub anchor: Anchor,
    pub time_zone: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SeriesEdit {
    pub id: String,
    pub expected_revision: i64,
    pub template: Template,
    pub rule: RuleSpec,
    pub anchor: Anchor,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SeriesStateChange {
    pub id: String,
    pub expected_revision: i64,
    pub state: SeriesState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesResult {
    pub series: Series,
    pub changed: bool,
    /// Whether any task row was created or changed.
    pub tasks_changed: bool,
}

// ---- Validation ----

struct ValidTemplate {
    title: String,
    notes: String,
    list_id: String,
    priority: Option<u8>,
    estimate: Option<u32>,
    /// (display, normalized key)
    tags: Vec<(String, String)>,
}

impl ValidTemplate {
    fn display_tags(&self) -> Vec<String> {
        let mut tags: Vec<(String, String)> = self.tags.clone();
        tags.sort_by(|a, b| a.1.cmp(&b.1));
        tags.into_iter().map(|(display, _)| display).collect()
    }

    fn tag_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.tags.iter().map(|(_, key)| key.clone()).collect();
        keys.sort();
        keys
    }
}

fn template(connection: &Connection, value: &Template) -> Result<ValidTemplate> {
    let title = value.title.trim();
    if title.is_empty() || title.chars().count() > 500 {
        return Err(AppError::validation("title"));
    }
    if value.notes.chars().count() > 20_000 {
        return Err(AppError::validation("notes"));
    }
    if !matches!(value.priority, None | Some(1..=3)) {
        return Err(AppError::validation("priority"));
    }
    if value
        .estimate_minutes
        .is_some_and(|minutes| !(1..=tasks::MAX_ESTIMATE_MINUTES).contains(&minutes))
    {
        return Err(AppError::validation("estimateMinutes"));
    }
    tasks::require_list(connection, &value.list_id)?;
    Ok(ValidTemplate {
        title: title.to_owned(),
        notes: value.notes.clone(),
        list_id: value.list_id.clone(),
        priority: value.priority,
        estimate: value.estimate_minutes,
        tags: tags::normalize_set(&value.tags)?,
    })
}

fn zone_name(value: &str) -> Result<String> {
    time::zone(value, "timeZone")?;
    Ok(value.to_owned())
}

/// Today's local date in a zone.
pub fn today_in(zone: &str, now_ms: i64) -> Result<Date> {
    let zone = time::zone(zone, "timeZone")?;
    Ok(time::to_local(now_ms, &zone)?.0)
}

// ---- Reads ----

const SERIES_COLUMNS: &str = "id, title, notes, list_id, priority, estimate_minutes, tags_json,
    frequency, interval, weekdays, month_day, month, start_date, until_date, max_count, anchor,
    time_zone, materialized_through, state, created_at, updated_at, revision";

fn series_row(row: &Row<'_>) -> rusqlite::Result<Series> {
    let tags_json: String = row.get(6)?;
    let tags: Vec<String> =
        serde_json::from_str(&tags_json).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let weekdays: u8 = row.get(9)?;
    Ok(Series {
        id: row.get(0)?,
        template: Template {
            title: row.get(1)?,
            notes: row.get(2)?,
            list_id: row.get(3)?,
            priority: row.get(4)?,
            estimate_minutes: row.get(5)?,
            tags,
        },
        rule: RuleSpec {
            frequency: Frequency::parse(&row.get::<_, String>(7)?)?,
            interval: row.get(8)?,
            weekdays,
            month_day: row.get(10)?,
            month: row.get(11)?,
            start_date: row.get(12)?,
            until_date: row.get(13)?,
            count: row.get(14)?,
        },
        anchor: Anchor::parse(&row.get::<_, String>(15)?)?,
        time_zone: row.get(16)?,
        materialized_through: row.get(17)?,
        state: SeriesState::parse(&row.get::<_, String>(18)?)?,
        created_at: row.get(19)?,
        updated_at: row.get(20)?,
        revision: row.get(21)?,
    })
}

pub fn get_series(connection: &Connection, id: &str) -> Result<Option<Series>> {
    Ok(connection
        .query_row(
            &format!("SELECT {SERIES_COLUMNS} FROM recurrence_series WHERE id = ?1"),
            [id],
            series_row,
        )
        .optional()?)
}

const OCCURRENCE_COLUMNS: &str = "o.series_id, o.occurrence_date, o.task_id, o.state, o.detached,
    t.title, t.status, t.completed_at, t.archived_at IS NOT NULL";
const OCCURRENCE_SOURCE: &str = "recurrence_occurrences o LEFT JOIN tasks t ON t.id = o.task_id";

fn occurrence_row(row: &Row<'_>) -> rusqlite::Result<Occurrence> {
    let status: Option<String> = row.get(6)?;
    Ok(Occurrence {
        series_id: row.get(0)?,
        occurrence_date: row.get(1)?,
        task_id: row.get(2)?,
        state: OccurrenceState::parse(&row.get::<_, String>(3)?)?,
        detached: row.get(4)?,
        task_title: row.get(5)?,
        task_status: match status.as_deref() {
            None => None,
            Some("open") => Some(tasks::Status::Open),
            Some("completed") => Some(tasks::Status::Completed),
            Some(_) => return Err(rusqlite::Error::InvalidQuery),
        },
        completed_at: row.get(7)?,
        archived: row.get::<_, Option<bool>>(8)?.unwrap_or(false),
    })
}

/// A series' occurrences, most recent first.
pub fn occurrences(
    connection: &Connection,
    series_id: &str,
    limit: usize,
) -> Result<Vec<Occurrence>> {
    tasks::uuid(series_id, "seriesId")?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {OCCURRENCE_COLUMNS} FROM {OCCURRENCE_SOURCE} WHERE o.series_id = ?1
         ORDER BY o.occurrence_date DESC LIMIT ?2"
    ))?;
    let rows = statement
        .query_map(
            params![series_id, i64::try_from(limit).unwrap_or(i64::MAX)],
            occurrence_row,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn occurrence_of(connection: &Connection, task_id: &str) -> Result<Option<Occurrence>> {
    Ok(connection
        .query_row(
            &format!("SELECT {OCCURRENCE_COLUMNS} FROM {OCCURRENCE_SOURCE} WHERE o.task_id = ?1"),
            [task_id],
            occurrence_row,
        )
        .optional()?)
}

/// The series a task belongs to, or `None` for an ordinary task.
pub fn for_task(connection: &Connection, task_id: &str) -> Result<Option<TaskRecurrence>> {
    tasks::uuid(task_id, "taskId")?;
    let Some(occurrence) = occurrence_of(connection, task_id)? else {
        return Ok(None);
    };
    let series = get_series(connection, &occurrence.series_id)?
        .ok_or(AppError::new(ErrorCode::Unexpected))?;
    let diverged = match snapshot(connection, task_id)? {
        Some(task) => {
            let current = template(connection, &series.template).ok();
            current.is_some_and(|template| {
                !untouched(&task, &template, series.anchor, &occurrence.occurrence_date)
            })
        }
        None => false,
    };
    let history = occurrences(connection, &series.id, HISTORY_LIMIT)?;
    Ok(Some(TaskRecurrence {
        series,
        occurrence,
        diverged,
        history,
    }))
}

/// Task fields compared with a template to detect individual edits.
struct TaskSnapshot {
    title: String,
    notes: String,
    list_id: String,
    priority: Option<u8>,
    estimate: Option<u32>,
    due_date: Option<String>,
    planned_date: Option<String>,
    parent_task_id: Option<String>,
    tag_keys: Vec<String>,
}

fn snapshot(connection: &Connection, task_id: &str) -> Result<Option<TaskSnapshot>> {
    let found = connection
        .query_row(
            "SELECT title, notes, list_id, priority, estimate_minutes, due_date, planned_date,
                    parent_task_id
             FROM tasks WHERE id = ?1",
            [task_id],
            |row| {
                Ok(TaskSnapshot {
                    title: row.get(0)?,
                    notes: row.get(1)?,
                    list_id: row.get(2)?,
                    priority: row.get(3)?,
                    estimate: row.get(4)?,
                    due_date: row.get(5)?,
                    planned_date: row.get(6)?,
                    parent_task_id: row.get(7)?,
                    tag_keys: Vec::new(),
                })
            },
        )
        .optional()?;
    let Some(mut task) = found else {
        return Ok(None);
    };
    let mut statement = connection.prepare_cached(
        "SELECT g.normalized_name FROM task_tags tt JOIN tags g ON g.id = tt.tag_id
         WHERE tt.task_id = ?1 ORDER BY g.normalized_name",
    )?;
    task.tag_keys = statement
        .query_map([task_id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(Some(task))
}

/// Whether a task still matches the template it was generated from. Only the
/// anchor date is compared: the other date is free (planning an occurrence
/// or giving it a deadline is not an edit of the series content).
fn untouched(task: &TaskSnapshot, template: &ValidTemplate, anchor: Anchor, date: &str) -> bool {
    let anchor_date = match anchor {
        Anchor::Due => &task.due_date,
        Anchor::Planned => &task.planned_date,
    };
    task.title == template.title
        && task.notes == template.notes
        && task.list_id == template.list_id
        && task.priority == template.priority
        && task.estimate == template.estimate
        && task.parent_task_id.is_none()
        && anchor_date.as_deref() == Some(date)
        && task.tag_keys == template.tag_keys()
}

// ---- Writes ----

fn bump_guard(revision: i64) -> Result<()> {
    if revision >= MAX_REVISION {
        Err(AppError::new(ErrorCode::Unavailable))
    } else {
        Ok(())
    }
}

/// Replaces a task's tags (same normalization as the tasks module).
fn write_tags(
    transaction: &Transaction<'_>,
    task_id: &str,
    names: &[(String, String)],
    now_ms: i64,
) -> Result<()> {
    let mut wanted = HashSet::new();
    for (display, _) in names {
        let tag = tags::ensure(transaction, display, now_ms)?;
        transaction.execute(
            "INSERT INTO task_tags (task_id, tag_id, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT DO NOTHING",
            params![task_id, tag.id, now_ms],
        )?;
        wanted.insert(tag.id);
    }
    let current = {
        let mut statement =
            transaction.prepare_cached("SELECT tag_id FROM task_tags WHERE task_id = ?1")?;
        let ids = statement
            .query_map([task_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ids
    };
    for tag_id in current.iter().filter(|id| !wanted.contains(*id)) {
        transaction.execute(
            "DELETE FROM task_tags WHERE task_id = ?1 AND tag_id = ?2",
            params![task_id, tag_id],
        )?;
    }
    Ok(())
}

/// Writes the template and the occurrence date into an existing task.
fn apply_template(
    transaction: &Transaction<'_>,
    task_id: &str,
    template: &ValidTemplate,
    anchor: Anchor,
    previous_anchor: Anchor,
    date: &str,
    now_ms: i64,
) -> Result<()> {
    // The anchor date field takes the occurrence date. When the anchor moved,
    // the previously generated date is cleared from the other field.
    let (due, planned) = match (anchor, previous_anchor) {
        (Anchor::Due, Anchor::Due) => ("?7", "planned_date"),
        (Anchor::Due, Anchor::Planned) => ("?7", "NULL"),
        (Anchor::Planned, Anchor::Planned) => ("due_date", "?7"),
        (Anchor::Planned, Anchor::Due) => ("NULL", "?7"),
    };
    let someday = if anchor == Anchor::Planned {
        "0"
    } else {
        "someday"
    };
    transaction.execute(
        &format!(
            "UPDATE tasks SET title = ?2, notes = ?3, list_id = ?4, priority = ?5,
                 estimate_minutes = ?6, due_date = {due}, planned_date = {planned},
                 someday = {someday}, updated_at = ?8, revision = revision + 1
             WHERE id = ?1 AND revision < ?9"
        ),
        params![
            task_id,
            template.title,
            template.notes,
            template.list_id,
            template.priority,
            template.estimate,
            date,
            now_ms,
            MAX_REVISION
        ],
    )?;
    write_tags(transaction, task_id, &template.tags, now_ms)
}

/// Archives an open, generated occurrence's task (never deletes it).
fn archive_task(transaction: &Transaction<'_>, task_id: &str, now_ms: i64) -> Result<bool> {
    let changed = transaction.execute(
        "UPDATE tasks SET archived_at = ?2, updated_at = ?2, revision = revision + 1
         WHERE id = ?1 AND archived_at IS NULL AND revision < ?3",
        params![task_id, now_ms, MAX_REVISION],
    )?;
    Ok(changed > 0)
}

fn new_task(
    transaction: &Transaction<'_>,
    template: &ValidTemplate,
    anchor: Anchor,
    date: &str,
    now_ms: i64,
) -> Result<String> {
    let id = Uuid::new_v4().to_string();
    let (due_date, planned_date) = match anchor {
        Anchor::Due => (Some(date.to_owned()), None),
        Anchor::Planned => (None, Some(date.to_owned())),
    };
    tasks::insert_detailed(
        transaction,
        tasks::CreateTask {
            id: id.clone(),
            title: template.title.clone(),
            list_id: Some(template.list_id.clone()),
            priority: template.priority,
            due_date,
            planned_date,
            notes: template.notes.clone(),
            estimate_minutes: template.estimate,
            tags: template.display_tags(),
            ..tasks::CreateTask::default()
        },
        now_ms,
    )?;
    Ok(id)
}

fn has_upcoming(transaction: &Transaction<'_>, series_id: &str, today: &str) -> Result<bool> {
    Ok(transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM recurrence_occurrences
                        WHERE series_id = ?1 AND occurrence_date >= ?2 AND state <> 'cancelled')",
        params![series_id, today],
        |row| row.get(0),
    )?)
}

/// One bounded materialization pass for an active series inside the caller's
/// transaction. Returns how many task rows were created or restored.
fn materialize_in(transaction: &Transaction<'_>, series: &Series, now_ms: i64) -> Result<usize> {
    if series.state != SeriesState::Active {
        return Ok(0);
    }
    let rule = series.rule.validate()?;
    let valid = template(transaction, &series.template)?;
    let today = today_in(&series.time_zone, now_ms)?;
    let today_text = time::format_date(today);
    let cursor = series
        .materialized_through
        .as_deref()
        .map(|value| time::date(value, "materializedThrough"))
        .transpose()?;
    let upcoming = has_upcoming(transaction, &series.id, &today_text)?;
    let plan = rule::plan(
        &rule,
        cursor,
        today,
        HORIZON_DAYS,
        upcoming,
        MAX_NEW_PER_PASS,
    )?;
    let mut created = 0;
    for date in &plan.dates {
        let date = time::format_date(*date);
        let existing: Option<(Option<String>, String)> = transaction
            .query_row(
                "SELECT task_id, state FROM recurrence_occurrences
                 WHERE series_id = ?1 AND occurrence_date = ?2",
                params![series.id, date],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match existing {
            None => {
                let task_id = new_task(transaction, &valid, series.anchor, &date, now_ms)?;
                transaction.execute(
                    "INSERT INTO recurrence_occurrences
                         (series_id, occurrence_date, task_id, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4)",
                    params![series.id, date, task_id, now_ms],
                )?;
                created += 1;
            }
            // A date removed by an earlier series edit is back in the rule.
            Some((task_id, state)) if state == "cancelled" && date >= today_text => {
                let task_id = match task_id {
                    Some(task_id) => {
                        transaction.execute(
                            "UPDATE tasks SET archived_at = NULL, updated_at = ?2,
                                 revision = revision + 1
                             WHERE id = ?1 AND status = 'open' AND revision < ?3",
                            params![task_id, now_ms, MAX_REVISION],
                        )?;
                        apply_template(
                            transaction,
                            &task_id,
                            &valid,
                            series.anchor,
                            series.anchor,
                            &date,
                            now_ms,
                        )?;
                        task_id
                    }
                    None => new_task(transaction, &valid, series.anchor, &date, now_ms)?,
                };
                transaction.execute(
                    "UPDATE recurrence_occurrences SET state = 'active', detached = 0,
                         task_id = ?3, updated_at = ?4
                     WHERE series_id = ?1 AND occurrence_date = ?2",
                    params![series.id, date, task_id, now_ms],
                )?;
                created += 1;
            }
            Some(_) => {}
        }
    }
    let through = time::format_date(plan.through);
    if series.materialized_through.as_deref() != Some(through.as_str()) {
        // Bookkeeping only: no revision bump, so open editors stay current.
        transaction.execute(
            "UPDATE recurrence_series SET materialized_through = ?2 WHERE id = ?1",
            params![series.id, through],
        )?;
    }
    Ok(created)
}

/// Materializes every active series, each in its own transaction. A series
/// that can't materialize (for example its list was archived) is skipped and
/// retried on the next pass. Returns how many task rows changed.
pub fn materialize_all(connection: &mut Connection, now_ms: i64) -> Result<usize> {
    let ids: Vec<String> = {
        let mut statement = connection
            .prepare("SELECT id FROM recurrence_series WHERE state = 'active' ORDER BY id")?;
        let ids = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ids
    };
    let mut total = 0;
    for id in ids {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(series) = get_series(&transaction, &id)? else {
            continue;
        };
        match materialize_in(&transaction, &series, now_ms) {
            Ok(created) => {
                transaction.commit()?;
                total += created;
            }
            Err(error) if error.code == ErrorCode::Validation => {
                // Rolled back on drop; the series waits for a fixable cause.
            }
            Err(error) => return Err(error),
        }
    }
    Ok(total)
}

fn same_template(series: &Series, valid: &ValidTemplate) -> bool {
    let mut stored: Vec<String> = series
        .template
        .tags
        .iter()
        .map(|tag| tag.to_lowercase())
        .collect();
    stored.sort();
    series.template.title == valid.title
        && series.template.notes == valid.notes
        && series.template.list_id == valid.list_id
        && series.template.priority == valid.priority
        && series.template.estimate_minutes == valid.estimate
        && stored == valid.tag_keys()
}

pub fn create(connection: &mut Connection, new: NewSeries, now_ms: i64) -> Result<SeriesResult> {
    tasks::uuid(&new.id, "id")?;
    let rule = new.rule.validate()?;
    let zone = zone_name(&new.time_zone)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get_series(&transaction, &new.id)? {
        // A retried create after a lost reply. Different content is a conflict.
        let linked = match &new.task_id {
            Some(task_id) => occurrence_of(&transaction, task_id)?
                .is_some_and(|occurrence| occurrence.series_id == new.id),
            None => true,
        };
        if existing.rule != new.rule || existing.anchor != new.anchor || !linked {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        transaction.commit()?;
        return Ok(SeriesResult {
            series: existing,
            changed: false,
            tasks_changed: false,
        });
    }
    let (valid, first) = match (&new.task_id, &new.template) {
        (Some(task_id), None) => {
            tasks::uuid(task_id, "taskId")?;
            let task = tasks::get(&transaction, task_id)?.ok_or(AppError::validation("taskId"))?;
            if task.status != tasks::Status::Open || task.parent_task_id.is_some() {
                return Err(AppError::validation("taskId"));
            }
            if occurrence_of(&transaction, task_id)?.is_some() {
                return Err(AppError::validation("taskId"));
            }
            let valid = template(
                &transaction,
                &Template {
                    title: task.title.clone(),
                    notes: task.notes.clone(),
                    list_id: task.list_id.clone(),
                    priority: task.priority,
                    estimate_minutes: task.estimate_minutes,
                    tags: task.tags.clone(),
                },
            )?;
            (valid, Some(task))
        }
        (None, Some(value)) => (template(&transaction, value)?, None),
        _ => return Err(AppError::validation("template")),
    };
    let tags_json = serde_json::to_string(&valid.display_tags())?;
    transaction.execute(
        "INSERT INTO recurrence_series (id, title, notes, list_id, priority, estimate_minutes,
             tags_json, frequency, interval, weekdays, month_day, month, start_date, until_date,
             max_count, anchor, time_zone, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
             ?18)",
        params![
            new.id,
            valid.title,
            valid.notes,
            valid.list_id,
            valid.priority,
            valid.estimate,
            tags_json,
            new.rule.frequency.as_str(),
            new.rule.interval,
            new.rule.weekdays,
            new.rule.month_day,
            new.rule.month,
            new.rule.start_date,
            new.rule.until_date,
            new.rule.count,
            new.anchor.as_str(),
            zone,
            now_ms
        ],
    )?;
    let mut tasks_changed = false;
    if let Some(task) = first {
        // The task becomes the occurrence on the first rule date from the
        // start date; its anchor date is set to that date.
        let start_before = time::add_days(rule.start, -1)?;
        let date = rule
            .next_after(start_before)
            .ok_or(AppError::validation("rule"))?;
        let date = time::format_date(date);
        let anchor_date = match new.anchor {
            Anchor::Due => &task.due_date,
            Anchor::Planned => &task.planned_date,
        };
        if anchor_date.as_deref() != Some(date.as_str()) {
            bump_guard(task.revision)?;
            let column = match new.anchor {
                Anchor::Due => "due_date = ?2",
                Anchor::Planned => "planned_date = ?2, someday = 0",
            };
            transaction.execute(
                &format!(
                    "UPDATE tasks SET {column}, updated_at = ?3, revision = revision + 1
                     WHERE id = ?1"
                ),
                params![task.id, date, now_ms],
            )?;
            tasks_changed = true;
        }
        transaction.execute(
            "INSERT INTO recurrence_occurrences
                 (series_id, occurrence_date, task_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![new.id, date, task.id, now_ms],
        )?;
    }
    let series = get_series(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    tasks_changed |= materialize_in(&transaction, &series, now_ms)? > 0;
    let series = get_series(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(SeriesResult {
        series,
        changed: true,
        tasks_changed,
    })
}

fn require_current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Series> {
    tasks::uuid(id, "id")?;
    let series = get_series(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if series.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(series.revision)?;
    Ok(series)
}

/// Future (today on), active, not detached occurrences whose task is open
/// and unarchived: the only rows a series change may touch.
fn editable_future(
    transaction: &Transaction<'_>,
    series_id: &str,
    from: &str,
) -> Result<Vec<(String, String)>> {
    let mut statement = transaction.prepare_cached(
        "SELECT o.occurrence_date, o.task_id FROM recurrence_occurrences o
         JOIN tasks t ON t.id = o.task_id
         WHERE o.series_id = ?1 AND o.occurrence_date >= ?2 AND o.state = 'active'
           AND o.detached = 0 AND t.status = 'open' AND t.archived_at IS NULL
         ORDER BY o.occurrence_date",
    )?;
    let rows = statement
        .query_map(params![series_id, from], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn mark(
    transaction: &Transaction<'_>,
    series_id: &str,
    date: &str,
    set: &str,
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        &format!(
            "UPDATE recurrence_occurrences SET {set}, updated_at = ?3
             WHERE series_id = ?1 AND occurrence_date = ?2"
        ),
        params![series_id, date, now_ms],
    )?;
    Ok(())
}

/// Edits the whole series: template, rule and anchor. History is untouched.
pub fn edit(connection: &mut Connection, edit: SeriesEdit, now_ms: i64) -> Result<SeriesResult> {
    let rule = edit.rule.validate()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_current(&transaction, &edit.id, edit.expected_revision)?;
    let valid = template(&transaction, &edit.template)?;
    let rule_changed = current.rule != edit.rule;
    let unchanged =
        !rule_changed && current.anchor == edit.anchor && same_template(&current, &valid);
    if unchanged {
        transaction.commit()?;
        return Ok(SeriesResult {
            series: current,
            changed: false,
            tasks_changed: false,
        });
    }
    let today = today_in(&current.time_zone, now_ms)?;
    let today_text = time::format_date(today);
    // The previous template decides which occurrences are still untouched.
    let previous = template(&transaction, &current.template).ok();
    let mut tasks_changed = false;
    for (date, task_id) in editable_future(&transaction, &current.id, &today_text)? {
        let Some(task) = snapshot(&transaction, &task_id)? else {
            continue;
        };
        // An occurrence that already matches the new template (the edit was
        // made on it and is now applied to the whole series) is not detached.
        let pristine = previous
            .as_ref()
            .is_some_and(|previous| untouched(&task, previous, current.anchor, &date))
            || untouched(&task, &valid, current.anchor, &date);
        if !pristine {
            mark(&transaction, &current.id, &date, "detached = 1", now_ms)?;
            continue;
        }
        let occurs = rule.includes(time::date(&date, "occurrenceDate")?);
        if occurs {
            apply_template(
                &transaction,
                &task_id,
                &valid,
                edit.anchor,
                current.anchor,
                &date,
                now_ms,
            )?;
        } else {
            archive_task(&transaction, &task_id, now_ms)?;
            mark(
                &transaction,
                &current.id,
                &date,
                "state = 'cancelled'",
                now_ms,
            )?;
        }
        tasks_changed = true;
    }
    let tags_json = serde_json::to_string(&valid.display_tags())?;
    // A new rule is materialized again from today; earlier dates are history.
    let through = if rule_changed {
        Some(time::format_date(time::add_days(today, -1)?))
    } else {
        current.materialized_through.clone()
    };
    transaction.execute(
        "UPDATE recurrence_series SET title = ?2, notes = ?3, list_id = ?4, priority = ?5,
             estimate_minutes = ?6, tags_json = ?7, frequency = ?8, interval = ?9, weekdays = ?10,
             month_day = ?11, month = ?12, start_date = ?13, until_date = ?14, max_count = ?15,
             anchor = ?16, materialized_through = ?17, updated_at = ?18, revision = revision + 1
         WHERE id = ?1",
        params![
            current.id,
            valid.title,
            valid.notes,
            valid.list_id,
            valid.priority,
            valid.estimate,
            tags_json,
            edit.rule.frequency.as_str(),
            edit.rule.interval,
            edit.rule.weekdays,
            edit.rule.month_day,
            edit.rule.month,
            edit.rule.start_date,
            edit.rule.until_date,
            edit.rule.count,
            edit.anchor.as_str(),
            through,
            now_ms
        ],
    )?;
    let series =
        get_series(&transaction, &current.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    tasks_changed |= materialize_in(&transaction, &series, now_ms)? > 0;
    let series =
        get_series(&transaction, &current.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(SeriesResult {
        series,
        changed: true,
        tasks_changed,
    })
}

/// Pauses, resumes or ends a series. Resuming does not back-fill the paused
/// period. Ending archives future untouched occurrences after today.
pub fn set_state(
    connection: &mut Connection,
    change: SeriesStateChange,
    now_ms: i64,
) -> Result<SeriesResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_current(&transaction, &change.id, change.expected_revision)?;
    if current.state == change.state {
        transaction.commit()?;
        return Ok(SeriesResult {
            series: current,
            changed: false,
            tasks_changed: false,
        });
    }
    if current.state == SeriesState::Ended {
        // Ended is final; create a new series to start again.
        return Err(AppError::validation("state"));
    }
    let today = today_in(&current.time_zone, now_ms)?;
    let mut tasks_changed = false;
    let mut through = current.materialized_through.clone();
    match change.state {
        SeriesState::Active => {
            let yesterday = time::format_date(time::add_days(today, -1)?);
            if through
                .as_deref()
                .is_none_or(|value| value < yesterday.as_str())
            {
                through = Some(yesterday);
            }
        }
        SeriesState::Paused => {}
        SeriesState::Ended => {
            let tomorrow = time::format_date(time::add_days(today, 1)?);
            let valid = template(&transaction, &current.template).ok();
            for (date, task_id) in editable_future(&transaction, &current.id, &tomorrow)? {
                let pristine = match (snapshot(&transaction, &task_id)?, &valid) {
                    (Some(task), Some(valid)) => untouched(&task, valid, current.anchor, &date),
                    _ => false,
                };
                if pristine {
                    archive_task(&transaction, &task_id, now_ms)?;
                    mark(
                        &transaction,
                        &current.id,
                        &date,
                        "state = 'cancelled'",
                        now_ms,
                    )?;
                    tasks_changed = true;
                } else {
                    mark(&transaction, &current.id, &date, "detached = 1", now_ms)?;
                }
            }
        }
    }
    transaction.execute(
        "UPDATE recurrence_series SET state = ?2, materialized_through = ?3, updated_at = ?4,
             revision = revision + 1
         WHERE id = ?1",
        params![current.id, change.state.as_str(), through, now_ms],
    )?;
    let series =
        get_series(&transaction, &current.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    tasks_changed |= materialize_in(&transaction, &series, now_ms)? > 0;
    let series =
        get_series(&transaction, &current.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(SeriesResult {
        series,
        changed: true,
        tasks_changed,
    })
}

fn require_occurrence(transaction: &Transaction<'_>, task_id: &str) -> Result<Occurrence> {
    tasks::uuid(task_id, "taskId")?;
    occurrence_of(transaction, task_id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Marks an occurrence as edited on its own, so series edits leave it alone.
/// Returns whether anything changed (retries are no-ops).
pub fn detach(connection: &mut Connection, task_id: &str, now_ms: i64) -> Result<bool> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let occurrence = require_occurrence(&transaction, task_id)?;
    if occurrence.detached {
        return Ok(false);
    }
    mark(
        &transaction,
        &occurrence.series_id,
        &occurrence.occurrence_date,
        "detached = 1",
        now_ms,
    )?;
    transaction.commit()?;
    Ok(true)
}

/// Skips an open occurrence: the row is kept as skipped and its task is
/// archived (restorable). Later occurrences are unaffected.
pub fn skip(connection: &mut Connection, task_id: &str, now_ms: i64) -> Result<bool> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let occurrence = require_occurrence(&transaction, task_id)?;
    if occurrence.state == OccurrenceState::Skipped {
        return Ok(false);
    }
    if occurrence.task_status != Some(tasks::Status::Open) || occurrence.archived {
        return Err(AppError::validation("taskId"));
    }
    archive_task(&transaction, task_id, now_ms)?;
    mark(
        &transaction,
        &occurrence.series_id,
        &occurrence.occurrence_date,
        "state = 'skipped'",
        now_ms,
    )?;
    transaction.commit()?;
    Ok(true)
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(&format!(
        "SELECT {SERIES_COLUMNS} FROM recurrence_series LIMIT 0"
    ))?;
    connection.prepare(
        "SELECT series_id, occurrence_date, task_id, state, detached, created_at, updated_at
         FROM recurrence_occurrences LIMIT 0",
    )?;
    Ok(())
}

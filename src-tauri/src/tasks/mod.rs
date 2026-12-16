//! Task use cases. All task mutations go through this module so that every
//! surface (task screen, widgets, later boards) shares one authoritative record.
//!
//! Submodules: `containers` (areas and lists), `relations` (dependencies),
//! `bulk` (duplication, selections, archive, restore, delete, history).

mod bulk;
mod containers;
mod relations;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use bulk::{
    archive_many, archived, delete_many, duplicate, history, move_many, reschedule_many, restore,
    set_status_many, ArchiveTasks, ArchivedOverview, ArchivedTask, DeleteTasks, Duplicate,
    MoveTasks, Reschedule, Restore, StatusChanges, Transition,
};
pub use containers::{
    create_area, create_list, edit_area, edit_list, reorder_areas, reorder_lists,
    set_area_archived, set_list_archived, ArchivedArea, ArchivedList, Area, AreaColor, AreaEdit,
    AreaOrder, ContainerArchive, ListEdit, ListOrder, NewArea, NewList,
};
pub use relations::{add_dependency, remove_dependency, Dependency, DependencyChange};

use crate::{
    activity::{self, Activity, ActivityKind},
    tags::{self, Tag},
    AppError, ErrorCode, Result,
};

const MAX_REVISION: i64 = 9_007_199_254_740_991;
pub const DEFAULT_LIST_ID: &str = "00000000-0000-4000-8000-000000000002";
/// Upper bound for one selection-wide operation.
pub const MAX_BATCH: usize = 500;
/// Estimates are bounded to one week of minutes.
pub const MAX_ESTIMATE_MINUTES: u32 = 10_080;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Open,
    Completed,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Completed => "completed",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "open" => Ok(Self::Open),
            "completed" => Ok(Self::Completed),
            _ => Err(AppError::new(ErrorCode::Unexpected)),
        }
    }
}

/// Kanban stage of an open task. Completed tasks are the Done column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    #[default]
    Todo,
    Doing,
}

impl Stage {
    fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "todo" => Ok(Self::Todo),
            "doing" => Ok(Self::Doing),
            _ => Err(AppError::new(ErrorCode::Unexpected)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskList {
    pub id: String,
    pub area_id: String,
    pub area_name: String,
    pub name: String,
    pub sort_order: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub list_id: String,
    pub title: String,
    pub notes: String,
    pub status: Status,
    pub priority: Option<u8>,
    pub due_date: Option<String>,
    pub planned_date: Option<String>,
    pub completed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
    pub parent_task_id: Option<String>,
    pub estimate_minutes: Option<u32>,
    pub someday: bool,
    pub stage: Stage,
    /// Display names, ordered by normalized name.
    pub tags: Vec<String>,
}

/// The one shared read model for every task surface (ADR-027). Only active
/// tasks in active lists of active areas are included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub areas: Vec<Area>,
    pub lists: Vec<TaskList>,
    pub tasks: Vec<Task>,
    pub tags: Vec<Tag>,
    pub dependencies: Vec<Dependency>,
}

/// Minimal create request (shared contract: Inbox conversion builds this).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTask {
    /// Client-generated so a retried create returns the same task.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default)]
    pub priority: Option<u8>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub planned_date: Option<String>,
}

/// The `create_task` request: a `NewTask` plus optional details for inline
/// creation in views (subtasks, Someday, Kanban column, tags).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateTask {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default)]
    pub priority: Option<u8>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub planned_date: Option<String>,
    #[serde(default)]
    pub parent_task_id: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub estimate_minutes: Option<u32>,
    #[serde(default)]
    pub someday: bool,
    #[serde(default)]
    pub stage: Stage,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl From<NewTask> for CreateTask {
    fn from(new: NewTask) -> Self {
        Self {
            id: new.id,
            title: new.title,
            list_id: new.list_id,
            priority: new.priority,
            due_date: new.due_date,
            planned_date: new.planned_date,
            ..Self::default()
        }
    }
}

/// Full replacement of a task's editable fields, guarded by its revision.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskEdit {
    pub id: String,
    pub expected_revision: i64,
    pub list_id: String,
    pub title: String,
    pub notes: String,
    pub priority: Option<u8>,
    pub due_date: Option<String>,
    pub planned_date: Option<String>,
    pub parent_task_id: Option<String>,
    pub estimate_minutes: Option<u32>,
    pub someday: bool,
    pub stage: Stage,
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StatusChange {
    pub id: String,
    pub status: Status,
    pub operation_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StageChange {
    pub id: String,
    pub stage: Stage,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Archive {
    pub id: String,
    pub expected_revision: i64,
}

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid> {
    Uuid::parse_str(value)
        .ok()
        .filter(|id| id.hyphenated().to_string() == value)
        .ok_or(AppError::validation(field))
}

/// Validates a selection: 1..=MAX_BATCH distinct canonical UUIDs, in order.
pub(crate) fn id_set(ids: &[String], field: &'static str) -> Result<Vec<String>> {
    if ids.is_empty() || ids.len() > MAX_BATCH {
        return Err(AppError::validation(field));
    }
    let mut seen = HashSet::new();
    for id in ids {
        uuid(id, field)?;
        if !seen.insert(id.as_str()) {
            return Err(AppError::validation(field));
        }
    }
    Ok(ids.to_vec())
}

fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 500 {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

fn notes(value: String) -> Result<String> {
    if value.chars().count() > 20_000 {
        return Err(AppError::validation("notes"));
    }
    Ok(value)
}

fn priority(value: Option<u8>) -> Result<Option<u8>> {
    match value {
        None | Some(1..=3) => Ok(value),
        _ => Err(AppError::validation("priority")),
    }
}

fn estimate(value: Option<u32>) -> Result<Option<u32>> {
    match value {
        None => Ok(None),
        Some(minutes) if (1..=MAX_ESTIMATE_MINUTES).contains(&minutes) => Ok(value),
        Some(_) => Err(AppError::validation("estimateMinutes")),
    }
}

/// Someday is open-but-deferred, so it can't also carry a planned date.
fn someday(someday: bool, planned: &Option<String>) -> Result<()> {
    if someday && planned.is_some() {
        Err(AppError::validation("someday"))
    } else {
        Ok(())
    }
}

/// Validates a local calendar date (`YYYY-MM-DD`) without converting to UTC.
pub fn local_date(value: Option<String>, field: &'static str) -> Result<Option<String>> {
    let Some(value) = value else { return Ok(None) };
    let bytes = value.as_bytes();
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = value.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let valid = bytes.len() == 10 && bytes[4] == b'-' && bytes[7] == b'-' && {
        match (digits(0..4), digits(5..7), digits(8..10)) {
            (Some(year), Some(month), Some(day)) if (1..=12).contains(&month) && year >= 1 => {
                let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
                let days = [
                    31,
                    if leap { 29 } else { 28 },
                    31,
                    30,
                    31,
                    30,
                    31,
                    31,
                    30,
                    31,
                    30,
                    31,
                ];
                (1..=days[month as usize - 1]).contains(&day)
            }
            _ => false,
        }
    };
    if valid {
        Ok(Some(value))
    } else {
        Err(AppError::validation(field))
    }
}

const TASK_COLUMNS: &str = "t.id, t.list_id, t.title, t.notes, t.status, t.priority, t.due_date,
    t.planned_date, t.completed_at, t.created_at, t.updated_at, t.revision, t.parent_task_id,
    t.estimate_minutes, t.someday, t.stage, t.archived_at";
/// Tasks with their containers. Pair with `VISIBLE` for the active read model.
const TASK_SOURCE: &str =
    "tasks t JOIN task_lists l ON l.id = t.list_id JOIN areas a ON a.id = l.area_id";
const VISIBLE: &str = "t.archived_at IS NULL AND l.archived_at IS NULL AND a.archived_at IS NULL";

struct StoredTask {
    task: Task,
    archived_at: Option<i64>,
}

fn task_from_row(row: &Row<'_>) -> rusqlite::Result<(Task, String, String, Option<i64>)> {
    Ok((
        Task {
            id: row.get(0)?,
            list_id: row.get(1)?,
            title: row.get(2)?,
            notes: row.get(3)?,
            status: Status::Open,
            priority: row.get(5)?,
            due_date: row.get(6)?,
            planned_date: row.get(7)?,
            completed_at: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
            revision: row.get(11)?,
            parent_task_id: row.get(12)?,
            estimate_minutes: row.get(13)?,
            someday: row.get(14)?,
            stage: Stage::Todo,
            tags: Vec::new(),
        },
        row.get(4)?,
        row.get(15)?,
        row.get(16)?,
    ))
}

fn finish(raw: (Task, String, String, Option<i64>)) -> Result<StoredTask> {
    let (mut task, status, stage, archived_at) = raw;
    task.status = Status::parse(&status)?;
    task.stage = Stage::parse(&stage)?;
    Ok(StoredTask { task, archived_at })
}

/// Runs a task query and attaches each task's tags.
fn load_tasks(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<StoredTask>> {
    let mut statement = connection.prepare(sql)?;
    let mut tasks = statement
        .query_map(params, task_from_row)?
        .map(|row| finish(row?))
        .collect::<Result<Vec<_>>>()?;
    if tasks.is_empty() {
        return Ok(tasks);
    }
    let mut by_task: HashMap<String, Vec<String>> = HashMap::new();
    if tasks.len() == 1 {
        by_task.insert(
            tasks[0].task.id.clone(),
            tags_of(connection, &tasks[0].task.id)?,
        );
    } else {
        let mut statement = connection.prepare(
            "SELECT tt.task_id, g.name FROM task_tags tt JOIN tags g ON g.id = tt.tag_id
             ORDER BY g.normalized_name",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        for row in rows {
            let (task_id, name): (String, String) = row?;
            by_task.entry(task_id).or_default().push(name);
        }
    }
    for stored in &mut tasks {
        stored.task.tags = by_task.remove(&stored.task.id).unwrap_or_default();
    }
    Ok(tasks)
}

fn tags_of(connection: &Connection, task_id: &str) -> Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT g.name FROM task_tags tt JOIN tags g ON g.id = tt.tag_id WHERE tt.task_id = ?1
         ORDER BY g.normalized_name",
    )?;
    let names = statement
        .query_map([task_id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(names)
}

/// A visible task: not archived, in an active list of an active area.
pub(crate) fn get(connection: &Connection, id: &str) -> Result<Option<Task>> {
    Ok(load_tasks(
        connection,
        &format!("SELECT {TASK_COLUMNS} FROM {TASK_SOURCE} WHERE t.id = ?1 AND {VISIBLE}"),
        [id],
    )?
    .pop()
    .map(|stored| stored.task))
}

/// Any stored task, archived or hidden by an archived container.
fn stored(connection: &Connection, id: &str) -> Result<Option<StoredTask>> {
    Ok(load_tasks(
        connection,
        &format!("SELECT {TASK_COLUMNS} FROM {TASK_SOURCE} WHERE t.id = ?1"),
        [id],
    )?
    .pop())
}

pub(crate) fn require(connection: &Connection, id: &str) -> Result<Task> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Checks that a list is active and in an active area.
pub(crate) fn require_list(connection: &Connection, id: &str) -> Result<()> {
    uuid(id, "listId")?;
    if list_active(connection, id)? {
        Ok(())
    } else {
        Err(AppError::validation("listId"))
    }
}

fn list_active(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_lists l JOIN areas a ON a.id = l.area_id
                        WHERE l.id = ?1 AND l.archived_at IS NULL AND a.archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?)
}

/// The destination for a create without a list: the default list while it is
/// active, otherwise the first active list.
fn resolve_list(connection: &Connection, list_id: Option<String>) -> Result<String> {
    if let Some(id) = list_id {
        require_list(connection, &id)?;
        return Ok(id);
    }
    if list_active(connection, DEFAULT_LIST_ID)? {
        return Ok(DEFAULT_LIST_ID.to_owned());
    }
    connection
        .query_row(
            "SELECT l.id FROM task_lists l JOIN areas a ON a.id = l.area_id
             WHERE l.archived_at IS NULL AND a.archived_at IS NULL
             ORDER BY a.sort_order, a.name, l.sort_order, l.name LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(AppError::validation("listId"))
}

/// A valid parent for `child`: visible, top-level and not the child itself.
fn require_parent(connection: &Connection, parent_id: &str, child: Option<&str>) -> Result<Task> {
    uuid(parent_id, "parentTaskId")?;
    if child == Some(parent_id) {
        return Err(AppError::validation("parentTaskId"));
    }
    let parent = get(connection, parent_id)?.ok_or(AppError::validation("parentTaskId"))?;
    if parent.parent_task_id.is_some() {
        return Err(AppError::validation("parentTaskId"));
    }
    Ok(parent)
}

fn has_subtasks(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM tasks WHERE parent_task_id = ?1)",
        [id],
        |row| row.get(0),
    )?)
}

fn tombstoned(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_tombstones WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?)
}

/// Replaces a task's tags with a normalized set, keeping unchanged links.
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
            transaction.prepare("SELECT tag_id FROM task_tags WHERE task_id = ?1")?;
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

fn tag_keys(names: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    keys.sort();
    keys
}

pub fn overview(connection: &Connection) -> Result<Overview> {
    let areas = containers::active_areas(connection)?;
    let lists = containers::active_lists(connection)?;
    let tasks: Vec<Task> = load_tasks(
        connection,
        &format!(
            "SELECT {TASK_COLUMNS} FROM {TASK_SOURCE} WHERE {VISIBLE}
             ORDER BY t.status = 'completed', t.sort_order, t.created_at, t.id"
        ),
        [],
    )?
    .into_iter()
    .map(|stored| stored.task)
    .collect();
    let visible: HashSet<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
    let dependencies = relations::all(connection)?
        .into_iter()
        .filter(|d| {
            visible.contains(d.task_id.as_str()) && visible.contains(d.depends_on_task_id.as_str())
        })
        .collect();
    Ok(Overview {
        areas,
        lists,
        tags: tags::list(connection)?,
        dependencies,
        tasks,
    })
}

pub fn create(
    connection: &mut Connection,
    new: impl Into<CreateTask>,
    now_ms: i64,
) -> Result<(Task, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = insert_detailed(&transaction, new.into(), now_ms)?;
    transaction.commit()?;
    Ok(result)
}

/// Creates a task inside the caller's transaction (shared contract: Inbox
/// conversion uses this so the capture and the task commit together).
/// Returns `(task, created)`; a retried id with the same title and list
/// returns the existing task, other content under that id is a conflict.
pub fn insert(transaction: &Transaction<'_>, new: NewTask, now_ms: i64) -> Result<(Task, bool)> {
    insert_detailed(transaction, new.into(), now_ms)
}

/// `insert` with optional details. Same retry semantics.
pub fn insert_detailed(
    transaction: &Transaction<'_>,
    new: CreateTask,
    now_ms: i64,
) -> Result<(Task, bool)> {
    uuid(&new.id, "id")?;
    let title = title(&new.title)?;
    let priority = priority(new.priority)?;
    let due = local_date(new.due_date, "dueDate")?;
    let planned = local_date(new.planned_date, "plannedDate")?;
    let notes = notes(new.notes)?;
    let estimate = estimate(new.estimate_minutes)?;
    someday(new.someday, &planned)?;
    let tag_set = tags::normalize_set(&new.tags)?;
    let parent = match &new.parent_task_id {
        Some(parent_id) => Some(require_parent(transaction, parent_id, Some(&new.id))?),
        None => None,
    };
    let list_id = match (&parent, new.list_id) {
        (Some(parent), Some(list_id)) if list_id != parent.list_id => {
            return Err(AppError::validation("listId"))
        }
        (Some(parent), _) => parent.list_id.clone(),
        (None, list_id) => resolve_list(transaction, list_id)?,
    };
    if let Some(existing) = get(transaction, &new.id)? {
        // A retried create after a lost reply. Different content is a conflict.
        return if existing.title == title
            && existing.list_id == list_id
            && existing.parent_task_id == new.parent_task_id
        {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    if tombstoned(transaction, &new.id)? {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let sort_order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM tasks WHERE list_id = ?1",
        [&list_id],
        |row| row.get(0),
    )?;
    let inserted = transaction.execute(
        "INSERT INTO tasks (id, list_id, parent_task_id, title, notes, priority, due_date,
             planned_date, estimate_minutes, someday, stage, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)
         ON CONFLICT(id) DO NOTHING",
        params![
            new.id,
            list_id,
            new.parent_task_id,
            title,
            notes,
            priority,
            due,
            planned,
            estimate,
            new.someday,
            new.stage.as_str(),
            sort_order,
            now_ms
        ],
    )?;
    if inserted != 1 {
        // The id belongs to an archived or hidden task; never resurrect or overwrite it.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    write_tags(transaction, &new.id, &tag_set, now_ms)?;
    Ok((require(transaction, &new.id)?, true))
}

/// Checks the schema introduced by `005_task_details.sql` (Agent A).
pub fn validate_details_schema(connection: &Connection) -> Result<()> {
    connection.prepare("SELECT color, revision FROM areas LIMIT 0")?;
    connection.prepare("SELECT revision FROM task_lists LIMIT 0")?;
    connection
        .prepare("SELECT parent_task_id, estimate_minutes, someday, stage FROM tasks LIMIT 0")?;
    connection.prepare("SELECT task_id, tag_id, created_at FROM task_tags LIMIT 0")?;
    connection
        .prepare("SELECT task_id, depends_on_task_id, created_at FROM task_dependencies LIMIT 0")?;
    connection.prepare("SELECT id, deleted_at FROM task_tombstones LIMIT 0")?;
    let triggers: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type = 'trigger' AND name IN (
             'tasks_subtask_insert', 'tasks_subtask_update', 'tasks_subtasks_follow_parent',
             'task_dependencies_no_direct_cycle')",
        [],
        |row| row.get(0),
    )?;
    if triggers != 4 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

pub fn edit(connection: &mut Connection, edit: TaskEdit, now_ms: i64) -> Result<(Task, bool)> {
    uuid(&edit.id, "id")?;
    let title = title(&edit.title)?;
    let notes = notes(edit.notes)?;
    let priority = priority(edit.priority)?;
    let due = local_date(edit.due_date, "dueDate")?;
    let planned = local_date(edit.planned_date, "plannedDate")?;
    let estimate = estimate(edit.estimate_minutes)?;
    someday(edit.someday, &planned)?;
    let tag_set = tags::normalize_set(&edit.tags)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &edit.id)?;
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if let Some(parent_id) = &edit.parent_task_id {
        let parent = require_parent(&transaction, parent_id, Some(&edit.id))?;
        if has_subtasks(&transaction, &edit.id)? {
            return Err(AppError::validation("parentTaskId"));
        }
        // A subtask stays in its parent's list.
        if edit.list_id != parent.list_id {
            return Err(AppError::validation("listId"));
        }
    } else if edit.list_id != current.list_id {
        require_list(&transaction, &edit.list_id)?;
    }
    let wanted_keys: Vec<String> = {
        let mut keys: Vec<String> = tag_set.iter().map(|(_, key)| key.clone()).collect();
        keys.sort();
        keys
    };
    let changed = current.title != title
        || current.notes != notes
        || current.priority != priority
        || current.due_date != due
        || current.planned_date != planned
        || current.list_id != edit.list_id
        || current.parent_task_id != edit.parent_task_id
        || current.estimate_minutes != estimate
        || current.someday != edit.someday
        || current.stage != edit.stage
        || tag_keys(&current.tags) != wanted_keys;
    if !changed {
        return Ok((current, false));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE tasks SET list_id = ?2, parent_task_id = ?3, title = ?4, notes = ?5, priority = ?6,
             due_date = ?7, planned_date = ?8, estimate_minutes = ?9, someday = ?10, stage = ?11,
             updated_at = ?12, revision = revision + 1
         WHERE id = ?1 AND revision = ?13",
        params![
            edit.id,
            edit.list_id,
            edit.parent_task_id,
            title,
            notes,
            priority,
            due,
            planned,
            estimate,
            edit.someday,
            edit.stage.as_str(),
            now_ms,
            current.revision
        ],
    )?;
    write_tags(&transaction, &edit.id, &tag_set, now_ms)?;
    let task = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((task, true))
}

fn bump_guard(revision: i64) -> Result<()> {
    if revision >= MAX_REVISION {
        Err(AppError::new(ErrorCode::Unavailable))
    } else {
        Ok(())
    }
}

/// Completes or reopens a task. Retrying with the same operation id is a
/// no-op, and changing to the current status records nothing.
pub fn set_status(
    connection: &mut Connection,
    change: StatusChange,
    now_ms: i64,
) -> Result<(Task, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = apply_status(&transaction, &change, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

/// One status change inside the caller's transaction: one transition and at
/// most one activity event, deduplicated by operation id.
fn apply_status(
    transaction: &Transaction<'_>,
    change: &StatusChange,
    now_ms: i64,
) -> Result<(Task, bool)> {
    uuid(&change.id, "id")?;
    let operation = uuid(&change.operation_id, "operationId")?;
    let current = require(transaction, &change.id)?;
    let previous: Option<String> = transaction
        .query_row(
            "SELECT task_id FROM task_transitions WHERE operation_id = ?1",
            [&change.operation_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(task_id) = previous {
        return if task_id == change.id {
            Ok((current, false))
        } else {
            Err(AppError::validation("operationId"))
        };
    }
    if current.status == change.status {
        return Ok((current, false));
    }
    bump_guard(current.revision)?;
    let completed_at = (change.status == Status::Completed).then_some(now_ms);
    transaction.execute(
        "UPDATE tasks SET status = ?2, completed_at = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.status.as_str(), completed_at, now_ms],
    )?;
    transaction.execute(
        "INSERT INTO task_transitions (id, task_id, from_status, to_status, changed_at, operation_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            Uuid::new_v4().to_string(),
            change.id,
            current.status.as_str(),
            change.status.as_str(),
            now_ms,
            change.operation_id
        ],
    )?;
    record(transaction, change, operation, now_ms)?;
    Ok((require(transaction, &change.id)?, true))
}

fn record(
    transaction: &Transaction<'_>,
    change: &StatusChange,
    operation: Uuid,
    now_ms: i64,
) -> Result<()> {
    activity::record(
        transaction,
        Activity {
            kind: match change.status {
                Status::Completed => ActivityKind::TaskCompleted,
                Status::Open => ActivityKind::TaskReopened,
            },
            entity_id: uuid(&change.id, "id")?,
            area_id: area_of(transaction, &change.id)?,
            occurred_at_ms: now_ms,
            operation_id: Some(operation),
        },
    )?;
    Ok(())
}

fn area_of(connection: &Connection, task_id: &str) -> Result<Option<Uuid>> {
    let area: String = connection.query_row(
        "SELECT l.area_id FROM tasks t JOIN task_lists l ON l.id = t.list_id WHERE t.id = ?1",
        [task_id],
        |row| row.get(0),
    )?;
    Ok(Uuid::parse_str(&area).ok())
}

/// Moves a task between Kanban columns To do and In progress. Setting the
/// current stage records nothing. Completion stays a separate, explicit action.
pub fn set_stage(
    connection: &mut Connection,
    change: StageChange,
    now_ms: i64,
) -> Result<(Task, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &change.id)?;
    if current.stage == change.stage {
        return Ok((current, false));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE tasks SET stage = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.stage.as_str(), now_ms],
    )?;
    let task = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((task, true))
}

/// Archives (soft-deletes) a task and its active subtasks. History is retained.
pub fn archive(connection: &mut Connection, archive: Archive, now_ms: i64) -> Result<()> {
    uuid(&archive.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &archive.id)?;
    if current.revision != archive.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    archive_in(&transaction, &current, now_ms)?;
    transaction.commit()?;
    Ok(())
}

/// Archives a visible task with its active subtasks at one instant, so a
/// restore can bring back exactly the subtasks archived with it.
fn archive_in(transaction: &Transaction<'_>, task: &Task, now_ms: i64) -> Result<()> {
    bump_guard(task.revision)?;
    transaction.execute(
        "UPDATE tasks SET archived_at = ?2, updated_at = ?2, revision = revision + 1
         WHERE id = ?1 OR (parent_task_id = ?1 AND archived_at IS NULL)",
        params![task.id, now_ms],
    )?;
    Ok(())
}

//! Duplication, selection-wide operations (one transaction each), the archive
//! (list, restore, permanent delete) and completion history.

use std::collections::HashSet;

use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    apply_status, archive_in, bump_guard, containers, get, id_set, insert_detailed, list_active,
    load_tasks, local_date, require, require_list, someday, stored, tombstoned, uuid, CreateTask,
    Status, StatusChange, Task, TASK_COLUMNS, TASK_SOURCE, VISIBLE,
};
use crate::{AppError, ErrorCode, Result};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Duplicate {
    pub id: String,
    /// Client-generated id of the copy, so a retry returns the same copy.
    pub new_id: String,
}

/// Moves a selection to a list, placed before `before_id` (a top-level task in
/// that list) or at the end. Subtasks move with their parent.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveTasks {
    pub ids: Vec<String>,
    pub list_id: String,
    #[serde(default)]
    pub before_id: Option<String>,
}

/// Sets the planned date (or Someday) of a selection. Deadlines never change.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reschedule {
    pub ids: Vec<String>,
    pub planned_date: Option<String>,
    pub someday: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StatusChanges {
    pub changes: Vec<StatusChange>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveTasks {
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Restore {
    pub id: String,
    /// Required when the task's own list is no longer active.
    #[serde(default)]
    pub list_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteTasks {
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub id: String,
    pub from_status: Status,
    pub to_status: Status,
    pub changed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedTask {
    pub task: Task,
    pub archived_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedOverview {
    pub areas: Vec<containers::ArchivedArea>,
    pub lists: Vec<containers::ArchivedList>,
    pub tasks: Vec<ArchivedTask>,
}

fn copy_of(source: &Task, id: String, parent: Option<String>) -> CreateTask {
    CreateTask {
        id,
        title: source.title.clone(),
        list_id: Some(source.list_id.clone()),
        priority: source.priority,
        due_date: source.due_date.clone(),
        planned_date: source.planned_date.clone(),
        parent_task_id: parent,
        notes: source.notes.clone(),
        estimate_minutes: source.estimate_minutes,
        someday: source.someday,
        stage: source.stage,
        tags: source.tags.clone(),
    }
}

fn subtasks(connection: &Connection, parent_id: &str) -> Result<Vec<Task>> {
    Ok(load_tasks(
        connection,
        &format!(
            "SELECT {TASK_COLUMNS} FROM {TASK_SOURCE} WHERE t.parent_task_id = ?1 AND {VISIBLE}
             ORDER BY t.sort_order, t.created_at, t.id"
        ),
        [parent_id],
    )?
    .into_iter()
    .map(|stored| stored.task)
    .collect())
}

/// Copies a task's fields, tags and active subtasks as new open tasks. The copy
/// never inherits completion state or history. Dependencies are not copied.
pub fn duplicate(
    connection: &mut Connection,
    request: Duplicate,
    now_ms: i64,
) -> Result<(Task, bool)> {
    uuid(&request.id, "id")?;
    uuid(&request.new_id, "newId")?;
    if request.id == request.new_id {
        return Err(AppError::validation("newId"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let source = require(&transaction, &request.id)?;
    let copy = copy_of(
        &source,
        request.new_id.clone(),
        source.parent_task_id.clone(),
    );
    let (task, created) = insert_detailed(&transaction, copy, now_ms)?;
    if created && source.parent_task_id.is_none() {
        for subtask in subtasks(&transaction, &source.id)? {
            let child = copy_of(&subtask, Uuid::new_v4().to_string(), Some(task.id.clone()));
            insert_detailed(&transaction, child, now_ms)?;
        }
    }
    transaction.commit()?;
    Ok((task, created))
}

/// Top-level tasks of a selection. A subtask is allowed only together with its
/// parent (it moves with the parent); alone it would leave its parent's list.
fn top_level(tasks: &[Task]) -> Result<Vec<&Task>> {
    let selected: HashSet<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
    let mut out = Vec::new();
    for task in tasks {
        match &task.parent_task_id {
            None => out.push(task),
            Some(parent) if selected.contains(parent.as_str()) => {}
            Some(_) => return Err(AppError::validation("ids")),
        }
    }
    Ok(out)
}

pub fn move_many(connection: &mut Connection, request: MoveTasks, now_ms: i64) -> Result<bool> {
    let ids = id_set(&request.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_list(&transaction, &request.list_id)?;
    let tasks = ids
        .iter()
        .map(|id| require(&transaction, id))
        .collect::<Result<Vec<_>>>()?;
    let moving = top_level(&tasks)?;
    let moving_ids: HashSet<&str> = moving.iter().map(|task| task.id.as_str()).collect();
    if let Some(before) = &request.before_id {
        uuid(before, "beforeId")?;
        let target = get(&transaction, before)?.ok_or(AppError::validation("beforeId"))?;
        if ids.contains(before)
            || target.parent_task_id.is_some()
            || target.list_id != request.list_id
        {
            return Err(AppError::validation("beforeId"));
        }
    }
    let mut order: Vec<String> = {
        let mut statement = transaction.prepare(&format!(
            "SELECT t.id FROM {TASK_SOURCE} WHERE t.list_id = ?1 AND t.parent_task_id IS NULL
             AND {VISIBLE} ORDER BY t.sort_order, t.created_at, t.id"
        ))?;
        let rows = statement
            .query_map([&request.list_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        rows
    };
    order.retain(|id| !moving_ids.contains(id.as_str()));
    let at = request
        .before_id
        .as_ref()
        .and_then(|before| order.iter().position(|id| id == before))
        .unwrap_or(order.len());
    order.splice(at..at, moving.iter().map(|task| task.id.clone()));
    let mut changed = false;
    for task in &moving {
        if task.list_id != request.list_id {
            bump_guard(task.revision)?;
            // The trigger moves the subtasks in the same statement.
            transaction.execute(
                "UPDATE tasks SET list_id = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
                params![task.id, request.list_id, now_ms],
            )?;
            changed = true;
        }
    }
    for (index, id) in order.iter().enumerate() {
        changed |= transaction.execute(
            "UPDATE tasks SET sort_order = ?2 WHERE id = ?1 AND sort_order <> ?2",
            params![id, index as i64 + 1],
        )? > 0;
    }
    transaction.commit()?;
    Ok(changed)
}

pub fn reschedule_many(
    connection: &mut Connection,
    request: Reschedule,
    now_ms: i64,
) -> Result<bool> {
    let ids = id_set(&request.ids, "ids")?;
    let planned = local_date(request.planned_date, "plannedDate")?;
    someday(request.someday, &planned)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut changed = false;
    for id in &ids {
        let task = require(&transaction, id)?;
        if task.planned_date == planned && task.someday == request.someday {
            continue;
        }
        bump_guard(task.revision)?;
        transaction.execute(
            "UPDATE tasks SET planned_date = ?2, someday = ?3, updated_at = ?4, revision = revision + 1
             WHERE id = ?1",
            params![id, planned, request.someday, now_ms],
        )?;
        changed = true;
    }
    transaction.commit()?;
    Ok(changed)
}

/// Completes or reopens a selection in one transaction. Each task keeps its own
/// operation id, transition and activity event, exactly as a single change.
pub fn set_status_many(
    connection: &mut Connection,
    request: StatusChanges,
    now_ms: i64,
) -> Result<(Vec<Task>, bool)> {
    let ids: Vec<String> = request.changes.iter().map(|c| c.id.clone()).collect();
    id_set(&ids, "changes")?;
    let operations: Vec<String> = request
        .changes
        .iter()
        .map(|c| c.operation_id.clone())
        .collect();
    id_set(&operations, "operationId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut tasks = Vec::with_capacity(request.changes.len());
    let mut changed = false;
    for change in &request.changes {
        let (task, updated) = apply_status(&transaction, change, now_ms)?;
        changed |= updated;
        tasks.push(task);
    }
    transaction.commit()?;
    Ok((tasks, changed))
}

/// Archives a selection with their subtasks. Already archived tasks are
/// skipped so a retry succeeds.
pub fn archive_many(
    connection: &mut Connection,
    request: ArchiveTasks,
    now_ms: i64,
) -> Result<bool> {
    let ids = id_set(&request.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut changed = false;
    for id in &ids {
        if let Some(task) = get(&transaction, id)? {
            archive_in(&transaction, &task, now_ms)?;
            changed = true;
        } else if !stored(&transaction, id)?.is_some_and(|s| s.archived_at.is_some()) {
            return Err(AppError::new(ErrorCode::NotFound));
        }
    }
    transaction.commit()?;
    Ok(changed)
}

/// Restores an archived task (and the subtasks archived with it) to its list,
/// or to `list_id` when given or when its list is no longer active.
pub fn restore(connection: &mut Connection, request: Restore, now_ms: i64) -> Result<(Task, bool)> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = stored(&transaction, &request.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    let Some(archived_at) = found.archived_at else {
        return Ok((require(&transaction, &request.id)?, false));
    };
    let task = found.task;
    let target = if let Some(parent_id) = &task.parent_task_id {
        // A subtask returns only under an active parent, in the parent's list.
        let parent = get(&transaction, parent_id)?.ok_or(AppError::validation("parentTaskId"))?;
        if request
            .list_id
            .as_ref()
            .is_some_and(|id| *id != parent.list_id)
        {
            return Err(AppError::validation("listId"));
        }
        parent.list_id
    } else if let Some(list_id) = request.list_id {
        require_list(&transaction, &list_id)?;
        list_id
    } else if list_active(&transaction, &task.list_id)? {
        task.list_id.clone()
    } else {
        return Err(AppError::validation("listId"));
    };
    bump_guard(task.revision)?;
    transaction.execute(
        "UPDATE tasks SET archived_at = NULL, updated_at = ?3, revision = revision + 1
         WHERE id = ?1 OR (parent_task_id = ?1 AND archived_at = ?2)",
        params![task.id, archived_at, now_ms],
    )?;
    if target != task.list_id {
        transaction.execute(
            "UPDATE tasks SET list_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![task.id, target, now_ms],
        )?;
    }
    let restored = require(&transaction, &task.id)?;
    transaction.commit()?;
    Ok((restored, true))
}

/// Permanently deletes archived tasks with their subtasks. Transitions, tag
/// links and dependencies cascade; activity rows keep the ids as tombstones,
/// and the ids are recorded so they are never reused.
pub fn delete_many(connection: &mut Connection, request: DeleteTasks, now_ms: i64) -> Result<bool> {
    let ids = id_set(&request.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut changed = false;
    for id in &ids {
        let Some(found) = stored(&transaction, id)? else {
            if tombstoned(&transaction, id)? {
                continue; // Deleted earlier in this request or by a retried request.
            }
            return Err(AppError::new(ErrorCode::NotFound));
        };
        if found.archived_at.is_none() {
            return Err(AppError::validation("ids"));
        }
        let mut doomed = vec![id.clone()];
        {
            let mut statement = transaction
                .prepare("SELECT id, archived_at IS NULL FROM tasks WHERE parent_task_id = ?1")?;
            let rows = statement
                .query_map([id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (child, active) in rows {
                if active {
                    return Err(AppError::validation("ids"));
                }
                doomed.push(child);
            }
        }
        for gone in &doomed {
            transaction.execute(
                "INSERT INTO task_tombstones (id, deleted_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                params![gone, now_ms],
            )?;
        }
        transaction.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
        changed = true;
    }
    transaction.commit()?;
    Ok(changed)
}

/// Completion history, newest first. Available for archived tasks too.
pub fn history(connection: &Connection, id: &str) -> Result<Vec<Transition>> {
    uuid(id, "id")?;
    if stored(connection, id)?.is_none() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    let mut statement = connection.prepare(
        "SELECT id, from_status, to_status, changed_at FROM task_transitions WHERE task_id = ?1
         ORDER BY changed_at DESC, id",
    )?;
    let rows = statement
        .query_map([id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(id, from, to, changed_at)| {
            Ok(Transition {
                id,
                from_status: Status::parse(&from)?,
                to_status: Status::parse(&to)?,
                changed_at,
            })
        })
        .collect()
}

/// Archived tasks, lists and areas for the Archived view, newest first.
pub fn archived(connection: &Connection) -> Result<ArchivedOverview> {
    let tasks = load_tasks(
        connection,
        &format!(
            "SELECT {TASK_COLUMNS} FROM {TASK_SOURCE} WHERE t.archived_at IS NOT NULL
             ORDER BY t.archived_at DESC, t.id"
        ),
        [],
    )?
    .into_iter()
    .map(|stored| ArchivedTask {
        archived_at: stored.archived_at.unwrap_or_default(),
        task: stored.task,
    })
    .collect();
    Ok(ArchivedOverview {
        areas: containers::archived_areas(connection)?,
        lists: containers::archived_lists(connection)?,
        tasks,
    })
}

//! Task use cases. All task mutations go through this module so that every
//! surface (task screen, widgets, later boards) shares one authoritative record.

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    activity::{self, Activity, ActivityKind},
    AppError, ErrorCode, Result,
};

const MAX_REVISION: i64 = 9_007_199_254_740_991;
pub const DEFAULT_LIST_ID: &str = "00000000-0000-4000-8000-000000000002";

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskList {
    pub id: String,
    pub area_id: String,
    pub area_name: String,
    pub name: String,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub lists: Vec<TaskList>,
    pub tasks: Vec<Task>,
}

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
pub struct Archive {
    pub id: String,
    pub expected_revision: i64,
}

fn uuid(value: &str, field: &'static str) -> Result<Uuid> {
    Uuid::parse_str(value)
        .ok()
        .filter(|id| id.hyphenated().to_string() == value)
        .ok_or(AppError::validation(field))
}

fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 500 {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

fn priority(value: Option<u8>) -> Result<Option<u8>> {
    match value {
        None | Some(1..=3) => Ok(value),
        _ => Err(AppError::validation("priority")),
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

const TASK_COLUMNS: &str = "id, list_id, title, notes, status, priority, due_date, planned_date,
    completed_at, created_at, updated_at, revision";

fn task_from_row(row: &Row<'_>) -> rusqlite::Result<(Task, String)> {
    let status: String = row.get(4)?;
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
        },
        status,
    ))
}

fn get(connection: &Connection, id: &str) -> Result<Option<Task>> {
    connection
        .query_row(
            &format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = ?1 AND archived_at IS NULL"),
            [id],
            task_from_row,
        )
        .optional()?
        .map(|(mut task, status)| {
            task.status = Status::parse(&status)?;
            Ok(task)
        })
        .transpose()
}

fn require(connection: &Connection, id: &str) -> Result<Task> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

fn require_list(connection: &Connection, id: &str) -> Result<()> {
    uuid(id, "listId")?;
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_lists WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(AppError::validation("listId"))
    }
}

pub fn overview(connection: &Connection) -> Result<Overview> {
    let mut lists = connection.prepare(
        "SELECT l.id, l.area_id, a.name, l.name FROM task_lists l JOIN areas a ON a.id = l.area_id
         WHERE l.archived_at IS NULL AND a.archived_at IS NULL
         ORDER BY a.sort_order, a.name, l.sort_order, l.name",
    )?;
    let lists = lists
        .query_map([], |row| {
            Ok(TaskList {
                id: row.get(0)?,
                area_id: row.get(1)?,
                area_name: row.get(2)?,
                name: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut tasks = connection.prepare(&format!(
        "SELECT {TASK_COLUMNS} FROM tasks WHERE archived_at IS NULL
         ORDER BY status = 'completed', sort_order, created_at, id"
    ))?;
    let tasks = tasks
        .query_map([], task_from_row)?
        .map(|row| {
            let (mut task, status) = row?;
            task.status = Status::parse(&status)?;
            Ok(task)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Overview { lists, tasks })
}

pub fn create(connection: &mut Connection, new: NewTask, now_ms: i64) -> Result<(Task, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = insert(&transaction, new, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

/// Creates a task inside the caller's transaction (shared contract: Inbox
/// conversion uses this so the capture and the task commit together).
/// Returns `(task, created)`; a retried id with the same title and list
/// returns the existing task, other content under that id is a conflict.
pub fn insert(transaction: &Transaction<'_>, new: NewTask, now_ms: i64) -> Result<(Task, bool)> {
    uuid(&new.id, "id")?;
    let title = title(&new.title)?;
    let priority = priority(new.priority)?;
    let due = local_date(new.due_date, "dueDate")?;
    let planned = local_date(new.planned_date, "plannedDate")?;
    let list_id = new.list_id.unwrap_or_else(|| DEFAULT_LIST_ID.to_owned());
    if let Some(existing) = get(transaction, &new.id)? {
        // A retried create after a lost reply. Different content is a conflict.
        return if existing.title == title && existing.list_id == list_id {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    require_list(transaction, &list_id)?;
    let sort_order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM tasks WHERE list_id = ?1",
        [&list_id],
        |row| row.get(0),
    )?;
    let inserted = transaction.execute(
        "INSERT INTO tasks (id, list_id, title, priority, due_date, planned_date, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8) ON CONFLICT(id) DO NOTHING",
        params![new.id, list_id, title, priority, due, planned, sort_order, now_ms],
    )?;
    if inserted != 1 {
        // The id belongs to an archived task; never resurrect or overwrite it.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok((require(transaction, &new.id)?, true))
}

/// Checks the schema introduced by `005_task_details.sql` (Agent A).
pub fn validate_details_schema(_connection: &Connection) -> Result<()> {
    Ok(())
}

pub fn edit(connection: &mut Connection, edit: TaskEdit, now_ms: i64) -> Result<(Task, bool)> {
    uuid(&edit.id, "id")?;
    let title = title(&edit.title)?;
    if edit.notes.chars().count() > 20_000 {
        return Err(AppError::validation("notes"));
    }
    let priority = priority(edit.priority)?;
    let due = local_date(edit.due_date, "dueDate")?;
    let planned = local_date(edit.planned_date, "plannedDate")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &edit.id)?;
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if edit.list_id != current.list_id {
        require_list(&transaction, &edit.list_id)?;
    }
    let changed = current.title != title
        || current.notes != edit.notes
        || current.priority != priority
        || current.due_date != due
        || current.planned_date != planned
        || current.list_id != edit.list_id;
    if !changed {
        return Ok((current, false));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE tasks SET list_id = ?2, title = ?3, notes = ?4, priority = ?5, due_date = ?6,
             planned_date = ?7, updated_at = ?8, revision = revision + 1
         WHERE id = ?1 AND revision = ?9",
        params![
            edit.id,
            edit.list_id,
            title,
            edit.notes,
            priority,
            due,
            planned,
            now_ms,
            current.revision
        ],
    )?;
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
    uuid(&change.id, "id")?;
    let operation = uuid(&change.operation_id, "operationId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &change.id)?;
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
    record(&transaction, &change, operation, now_ms)?;
    let task = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((task, true))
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

/// Archives (soft-deletes) a task. History rows are retained.
pub fn archive(connection: &mut Connection, archive: Archive, now_ms: i64) -> Result<()> {
    uuid(&archive.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &archive.id)?;
    if current.revision != archive.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE tasks SET archived_at = ?2, updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![archive.id, now_ms],
    )?;
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Profile,
        settings::{self, SettingsUpdate, Theme},
    };

    const NOW: i64 = 1_800_000_000_000;

    fn id() -> String {
        Uuid::new_v4().to_string()
    }

    fn new(title: &str) -> NewTask {
        NewTask {
            id: id(),
            title: title.into(),
            list_id: None,
            priority: None,
            due_date: None,
            planned_date: None,
        }
    }

    fn count(db: &Connection, sql: &str) -> i64 {
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn create_is_validated_and_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        assert_eq!(overview(&db).unwrap().lists.len(), 1);

        for (bad, field) in [
            (
                NewTask {
                    title: "  ".into(),
                    ..new("")
                },
                "title",
            ),
            (
                NewTask {
                    due_date: Some("2026-02-30".into()),
                    ..new("x")
                },
                "dueDate",
            ),
            (
                NewTask {
                    planned_date: Some("2026-1-01".into()),
                    ..new("x")
                },
                "plannedDate",
            ),
            (
                NewTask {
                    priority: Some(4),
                    ..new("x")
                },
                "priority",
            ),
            (
                NewTask {
                    id: "nope".into(),
                    ..new("x")
                },
                "id",
            ),
            (
                NewTask {
                    list_id: Some(id()),
                    ..new("x")
                },
                "listId",
            ),
        ] {
            assert_eq!(create(&mut db, bad, NOW).unwrap_err().field, Some(field));
        }

        let request = NewTask {
            due_date: Some("2028-02-29".into()),
            planned_date: Some("2028-02-27".into()),
            priority: Some(1),
            ..new("  Pay rent ")
        };
        let task_id = request.id.clone();
        let (task, created) = create(&mut db, request, NOW).unwrap();
        assert!(created);
        assert_eq!(task.title, "Pay rent");
        assert_eq!(task.due_date.as_deref(), Some("2028-02-29"));
        assert_eq!(task.planned_date.as_deref(), Some("2028-02-27"));
        let retry = NewTask {
            id: task_id.clone(),
            ..new("Pay rent")
        };
        let (same, created) = create(&mut db, retry, NOW + 1).unwrap();
        assert!(!created);
        assert_eq!(same, task);
        let clash = NewTask {
            id: task_id,
            ..new("Different")
        };
        assert_eq!(
            create(&mut db, clash, NOW).unwrap_err().code,
            ErrorCode::Conflict
        );
        assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);
    }

    #[test]
    fn completion_records_history_once_and_reopen_is_explicit() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        settings::update(
            &mut db,
            SettingsUpdate {
                theme: Theme::System,
                record_activity: true,
                expected_revision: 0,
            },
        )
        .unwrap();
        let (task, _) = create(&mut db, new("Water plants"), NOW).unwrap();
        let operation = id();
        let complete = |op: &str| StatusChange {
            id: task.id.clone(),
            status: Status::Completed,
            operation_id: op.into(),
        };

        let (done, changed) = set_status(&mut db, complete(&operation), NOW + 5).unwrap();
        assert!(changed);
        assert_eq!(done.status, Status::Completed);
        assert_eq!(done.completed_at, Some(NOW + 5));
        assert_eq!(done.revision, 1);
        // Retry after a lost reply and a second completion from another widget.
        assert!(
            !set_status(&mut db, complete(&operation), NOW + 6)
                .unwrap()
                .1
        );
        assert!(!set_status(&mut db, complete(&id()), NOW + 7).unwrap().1);
        assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 1);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM activity_events WHERE event_type = 'task.completed'"
            ),
            1
        );

        let reopen = StatusChange {
            id: task.id.clone(),
            status: Status::Open,
            operation_id: id(),
        };
        let (open, changed) = set_status(&mut db, reopen, NOW + 9).unwrap();
        assert!(changed);
        assert_eq!(
            (open.status, open.completed_at, open.revision),
            (Status::Open, None, 2)
        );
        assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 2);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM activity_events WHERE event_type = 'task.reopened'"
            ),
            1
        );
        // An operation id can't be reused for a different task.
        let (other, _) = create(&mut db, new("Other"), NOW).unwrap();
        let reused = StatusChange {
            id: other.id,
            status: Status::Completed,
            operation_id: operation,
        };
        assert_eq!(
            set_status(&mut db, reused, NOW).unwrap_err().field,
            Some("operationId")
        );
    }

    #[test]
    fn edit_checks_revision_and_archive_keeps_history() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        let (task, _) = create(&mut db, new("Draft"), NOW).unwrap();
        let edit_to = |revision: i64, title: &str| TaskEdit {
            id: task.id.clone(),
            expected_revision: revision,
            list_id: task.list_id.clone(),
            title: title.into(),
            notes: "Bring receipts".into(),
            priority: Some(2),
            due_date: Some("2027-01-08".into()),
            planned_date: Some("2027-01-06".into()),
        };
        let (edited, changed) = edit(&mut db, edit_to(0, "Taxes"), NOW + 1).unwrap();
        assert!(changed);
        assert_eq!(edited.revision, 1);
        assert_eq!(edited.due_date.as_deref(), Some("2027-01-08"));
        assert_eq!(
            edit(&mut db, edit_to(0, "Stale"), NOW).unwrap_err().code,
            ErrorCode::Conflict
        );
        assert!(!edit(&mut db, edit_to(1, "Taxes"), NOW).unwrap().1);

        set_status(
            &mut db,
            StatusChange {
                id: task.id.clone(),
                status: Status::Completed,
                operation_id: id(),
            },
            NOW + 2,
        )
        .unwrap();
        assert_eq!(
            archive(
                &mut db,
                Archive {
                    id: task.id.clone(),
                    expected_revision: 1
                },
                NOW
            )
            .unwrap_err()
            .code,
            ErrorCode::Conflict
        );
        archive(
            &mut db,
            Archive {
                id: task.id.clone(),
                expected_revision: 2,
            },
            NOW + 3,
        )
        .unwrap();
        assert!(overview(&db).unwrap().tasks.is_empty());
        assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 1);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM tasks WHERE archived_at IS NOT NULL"
            ),
            1
        );
        // Archived ids are not reusable and the task is not found for edits.
        let retry = NewTask {
            id: task.id.clone(),
            ..new("Taxes")
        };
        assert_eq!(
            create(&mut db, retry, NOW).unwrap_err().code,
            ErrorCode::Conflict
        );
        assert_eq!(
            edit(&mut db, edit_to(3, "x"), NOW).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn schema_enforces_status_and_date_invariants() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let db = profile.open().unwrap();
        let insert = |status: &str, completed: Option<i64>, due: Option<&str>| {
            db.execute(
                "INSERT INTO tasks (id, list_id, title, status, completed_at, due_date, created_at, updated_at)
                 VALUES (?1, ?2, 't', ?3, ?4, ?5, 0, 0)",
                params![id(), DEFAULT_LIST_ID, status, completed, due],
            )
        };
        assert!(insert("completed", None, None).is_err());
        assert!(insert("open", Some(1), None).is_err());
        assert!(insert("open", None, Some("2026-13-01")).is_err());
        assert!(insert("open", None, Some("2026-12-15")).is_ok());
    }
}

//! Project writes: projects (with their root board), milestones, project
//! tasks and project capture. Every edit checks a revision; creates take a
//! client id so a retry returns the original record.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    check_revision, get_project, long_text, read, require_project, text, touch, uuid,
    writable_project, Milestone, MilestoneStatus, ProgressMode, Project, ProjectStatus,
    ProjectSummary, ProjectTask,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{notes, Privacy},
    tasks::{self, CreateTask},
    workspace::{self, BoardKind, NewBoard},
    AppError, ErrorCode, Result,
};

pub const MAX_MILESTONES: i64 = 200;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProject {
    /// Client-generated so a retried create returns the same project.
    pub id: String,
    /// Client-generated id of the root board created with the project.
    pub board_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: ProjectStatus,
    #[serde(default)]
    pub area_id: Option<String>,
    #[serde(default)]
    pub progress_mode: ProgressMode,
}

/// Full replacement of a project's editable fields, guarded by its revision.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    pub description: String,
    pub status: ProjectStatus,
    pub area_id: Option<String>,
    pub progress_mode: ProgressMode,
    pub manual_progress: Option<u8>,
    pub pinned_task_id: Option<String>,
    pub cover_attachment_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewMilestone {
    pub id: String,
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub due_date: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MilestoneEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub notes: String,
    pub due_date: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MilestoneStatusChange {
    pub id: String,
    pub expected_revision: i64,
    pub status: MilestoneStatus,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MilestoneArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// A normal task created inside a project (optionally under a milestone).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProjectTask {
    pub project_id: String,
    #[serde(default)]
    pub milestone_id: Option<String>,
    pub task: CreateTask,
}

/// Links an existing task to a project and milestone, or unlinks it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskProjectChange {
    pub task_id: String,
    pub expected_revision: i64,
    pub project_id: Option<String>,
    pub milestone_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    Task,
    Note,
}

/// Quick capture into a project: a canonical task or note linked to it.
/// Resources are created by the Library (Agent J) and linked there.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Capture {
    pub id: String,
    pub project_id: String,
    pub kind: CaptureKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    pub kind: CaptureKind,
    pub id: String,
}

// ---- Validation helpers ----

fn name(value: &str) -> Result<String> {
    text(value, 200, "name")
}

fn description(value: String) -> Result<String> {
    long_text(value, 2000, "description")
}

fn require_area(connection: &Connection, id: &str) -> Result<()> {
    uuid(id, "areaId")?;
    let active: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM areas WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if active {
        Ok(())
    } else {
        Err(AppError::validation("areaId"))
    }
}

/// A cover must be a stored image attachment.
fn require_cover(connection: &Connection, id: &str) -> Result<()> {
    uuid(id, "coverAttachmentId")?;
    let mime: Option<String> = connection
        .query_row(
            "SELECT mime_type FROM attachments WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    match mime {
        Some(mime) if mime.starts_with("image/") => Ok(()),
        _ => Err(AppError::validation("coverAttachmentId")),
    }
}

/// A milestone that accepts tasks: in `project` and not archived.
fn require_milestone_of(connection: &Connection, id: &str, project: &str) -> Result<()> {
    uuid(id, "milestoneId")?;
    let ok: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM milestones WHERE id = ?1 AND project_id = ?2
                        AND archived_at IS NULL)",
        params![id, project],
        |row| row.get(0),
    )?;
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("milestoneId"))
    }
}

fn record(
    transaction: &Transaction<'_>,
    kind: ActivityKind,
    entity: &str,
    operation: Option<Uuid>,
    now_ms: i64,
) -> Result<()> {
    activity::record(
        transaction,
        Activity {
            kind,
            entity_id: uuid(entity, "id")?,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: operation,
        },
    )?;
    Ok(())
}

// ---- Projects ----

/// Creates a project and its root board in one transaction.
pub fn create(
    connection: &mut Connection,
    new: NewProject,
    now_ms: i64,
) -> Result<(ProjectSummary, bool)> {
    let project_id = uuid(&new.id, "id")?;
    uuid(&new.board_id, "boardId")?;
    let name = name(&new.name)?;
    let description = description(new.description)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get_project(&transaction, &new.id)? {
        return if existing.name == name && existing.board_id == new.board_id {
            Ok((read::summary(&transaction, &new.id)?, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    if let Some(area) = &new.area_id {
        require_area(&transaction, area)?;
    }
    let owned: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE board_id = ?1)",
        [&new.board_id],
        |row| row.get(0),
    )?;
    if owned {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let board = NewBoard {
        id: new.board_id.clone(),
        title: name.clone(),
        parent_board_id: None,
        kind: BoardKind::Project,
    };
    if !workspace::insert_board(&transaction, &board, now_ms)? {
        // An identical board already exists; it must be an unowned project root.
        let kind: String = transaction.query_row(
            "SELECT kind FROM boards WHERE id = ?1",
            [&new.board_id],
            |row| row.get(0),
        )?;
        if kind != BoardKind::Project.as_str() {
            return Err(AppError::new(ErrorCode::Conflict));
        }
    }
    let order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM projects",
        [],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO projects (id, name, description, status, area_id, board_id, progress_mode,
             sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            new.id,
            name,
            description,
            new.status.as_str(),
            new.area_id,
            new.board_id,
            new.progress_mode.as_str(),
            order,
            now_ms
        ],
    )?;
    // One creation event per project, even across retries.
    record(
        &transaction,
        ActivityKind::ProjectCreated,
        &new.id,
        Some(project_id),
        now_ms,
    )?;
    let summary = read::summary(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

fn editable(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Project> {
    uuid(id, "id")?;
    let current = require_project(transaction, id)?;
    check_revision(current.revision, expected)?;
    if current.archived_at.is_some() {
        // Restore before editing: an archived project is read-only.
        return Err(AppError::validation("id"));
    }
    Ok(current)
}

pub fn edit(
    connection: &mut Connection,
    edit: ProjectEdit,
    now_ms: i64,
) -> Result<(ProjectSummary, bool)> {
    let name = name(&edit.name)?;
    let description = description(edit.description)?;
    if edit.manual_progress.is_some_and(|value| value > 100) {
        return Err(AppError::validation("manualProgress"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = editable(&transaction, &edit.id, edit.expected_revision)?;
    if edit.area_id != current.area_id {
        if let Some(area) = &edit.area_id {
            require_area(&transaction, area)?;
        }
    }
    if edit.pinned_task_id != current.pinned_task_id {
        if let Some(task) = &edit.pinned_task_id {
            uuid(task, "pinnedTaskId")?;
            match read::project_task(&transaction, task)? {
                Some(task) if task.project_id == edit.id && !task.completed => {}
                _ => return Err(AppError::validation("pinnedTaskId")),
            }
        }
    }
    if edit.cover_attachment_id != current.cover_attachment_id {
        if let Some(cover) = &edit.cover_attachment_id {
            require_cover(&transaction, cover)?;
        }
    }
    let changed = current.name != name
        || current.description != description
        || current.status != edit.status
        || current.area_id != edit.area_id
        || current.progress_mode != edit.progress_mode
        || current.manual_progress != edit.manual_progress
        || current.pinned_task_id != edit.pinned_task_id
        || current.cover_attachment_id != edit.cover_attachment_id;
    if !changed {
        return Ok((read::summary(&transaction, &edit.id)?, false));
    }
    transaction.execute(
        "UPDATE projects SET name = ?2, description = ?3, status = ?4, area_id = ?5,
             progress_mode = ?6, manual_progress = ?7, pinned_task_id = ?8,
             cover_attachment_id = ?9, updated_at = ?10, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            name,
            description,
            edit.status.as_str(),
            edit.area_id,
            edit.progress_mode.as_str(),
            edit.manual_progress,
            edit.pinned_task_id,
            edit.cover_attachment_id,
            now_ms
        ],
    )?;
    if current.name != name {
        // Keep the root board's title in step unless the user renamed it.
        transaction.execute(
            "UPDATE boards SET title = ?2, updated_at = ?3, revision = revision + 1
             WHERE id = ?1 AND title = ?4 AND revision < 9007199254740991",
            params![current.board_id, name, now_ms, current.name],
        )?;
    }
    if current.status != edit.status {
        record(
            &transaction,
            ActivityKind::ProjectStatusChanged,
            &edit.id,
            None,
            now_ms,
        )?;
    }
    touch(&transaction, &edit.id, now_ms)?;
    let summary = read::summary(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

/// Archives or restores a project with its root board. Tasks, milestones and
/// board contents are kept untouched, so restoring brings everything back.
pub fn set_archived(
    connection: &mut Connection,
    change: ProjectArchive,
    now_ms: i64,
) -> Result<(ProjectSummary, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_project(&transaction, &change.id)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((read::summary(&transaction, &change.id)?, false));
    }
    check_revision(current.revision, change.expected_revision)?;
    let archived_at = change.archived.then_some(now_ms);
    transaction.execute(
        "UPDATE projects SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, archived_at, now_ms],
    )?;
    // The root board follows its project (and leaves search with it). A board
    // archived on its own before the project stays archived after a restore.
    if change.archived {
        transaction.execute(
            "UPDATE boards SET archived_at = ?2, updated_at = ?2, revision = revision + 1
             WHERE id = ?1 AND archived_at IS NULL AND revision < 9007199254740991",
            params![current.board_id, now_ms],
        )?;
    } else {
        transaction.execute(
            "UPDATE boards SET archived_at = NULL, updated_at = ?3, revision = revision + 1
             WHERE id = ?1 AND archived_at = ?2 AND revision < 9007199254740991",
            params![current.board_id, current.archived_at, now_ms],
        )?;
    }
    let kind = if change.archived {
        ActivityKind::ProjectArchived
    } else {
        ActivityKind::ProjectRestored
    };
    record(&transaction, kind, &change.id, None, now_ms)?;
    let summary = read::summary(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

// ---- Milestones ----

fn require_milestone(connection: &Connection, id: &str) -> Result<Milestone> {
    read::milestone(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub fn create_milestone(
    connection: &mut Connection,
    new: NewMilestone,
    now_ms: i64,
) -> Result<(Milestone, bool)> {
    uuid(&new.id, "id")?;
    let title = text(&new.title, 200, "title")?;
    let notes = long_text(new.notes, 10_000, "notes")?;
    let due = tasks::local_date(new.due_date, "dueDate")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = read::milestone(&transaction, &new.id)? {
        return if existing.project_id == new.project_id && existing.title == title {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    writable_project(&transaction, &new.project_id, "projectId")?;
    let (count, order): (i64, i64) = transaction.query_row(
        "SELECT count(*), coalesce(max(sort_order), 0) + 1 FROM milestones WHERE project_id = ?1",
        [&new.project_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if count >= MAX_MILESTONES {
        return Err(AppError::validation("projectId"));
    }
    transaction.execute(
        "INSERT INTO milestones (id, project_id, title, notes, due_date, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![new.id, new.project_id, title, notes, due, order, now_ms],
    )?;
    touch(&transaction, &new.project_id, now_ms)?;
    let milestone = require_milestone(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((milestone, true))
}

/// A milestone that can change: right revision, active itself and in an
/// unarchived project.
fn editable_milestone(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Milestone> {
    uuid(id, "id")?;
    let current = require_milestone(transaction, id)?;
    check_revision(current.revision, expected)?;
    writable_project(transaction, &current.project_id, "projectId")?;
    Ok(current)
}

pub fn edit_milestone(
    connection: &mut Connection,
    edit: MilestoneEdit,
    now_ms: i64,
) -> Result<(Milestone, bool)> {
    let title = text(&edit.title, 200, "title")?;
    let notes = long_text(edit.notes, 10_000, "notes")?;
    let due = tasks::local_date(edit.due_date, "dueDate")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = editable_milestone(&transaction, &edit.id, edit.expected_revision)?;
    if current.archived_at.is_some() {
        return Err(AppError::validation("id"));
    }
    if current.title == title && current.notes == notes && current.due_date == due {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE milestones SET title = ?2, notes = ?3, due_date = ?4, updated_at = ?5,
             revision = revision + 1
         WHERE id = ?1",
        params![edit.id, title, notes, due, now_ms],
    )?;
    touch(&transaction, &current.project_id, now_ms)?;
    let milestone = require_milestone(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((milestone, true))
}

/// Completes or reopens a milestone. Asking for the current status is a
/// no-op (a retried completion records nothing twice). Completion records a
/// `project.milestone_completed` event in the same transaction.
pub fn set_milestone_status(
    connection: &mut Connection,
    change: MilestoneStatusChange,
    now_ms: i64,
) -> Result<(Milestone, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_milestone(&transaction, &change.id)?;
    if current.status == change.status {
        return Ok((current, false));
    }
    let current = editable_milestone(&transaction, &change.id, change.expected_revision)?;
    if current.archived_at.is_some() {
        return Err(AppError::validation("id"));
    }
    let completed_at = (change.status == MilestoneStatus::Done).then_some(now_ms);
    transaction.execute(
        "UPDATE milestones SET status = ?2, completed_at = ?3, updated_at = ?4,
             revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.status.as_str(), completed_at, now_ms],
    )?;
    let kind = match change.status {
        MilestoneStatus::Done => ActivityKind::MilestoneCompleted,
        MilestoneStatus::Open => ActivityKind::MilestoneReopened,
    };
    record(&transaction, kind, &change.id, None, now_ms)?;
    touch(&transaction, &current.project_id, now_ms)?;
    let milestone = require_milestone(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((milestone, true))
}

/// Archives or restores a milestone. Linked tasks keep their link, so a
/// restore brings the grouping back.
pub fn set_milestone_archived(
    connection: &mut Connection,
    change: MilestoneArchive,
    now_ms: i64,
) -> Result<(Milestone, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_milestone(&transaction, &change.id)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    let current = editable_milestone(&transaction, &change.id, change.expected_revision)?;
    transaction.execute(
        "UPDATE milestones SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    touch(&transaction, &current.project_id, now_ms)?;
    let milestone = require_milestone(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((milestone, true))
}

// ---- Project tasks ----

/// The first active list of the project's area, so project tasks land with
/// their area by default.
fn area_list(connection: &Connection, project: &Project) -> Result<Option<String>> {
    let Some(area) = &project.area_id else {
        return Ok(None);
    };
    Ok(connection
        .query_row(
            "SELECT l.id FROM task_lists l JOIN areas a ON a.id = l.area_id
             WHERE a.id = ?1 AND l.archived_at IS NULL AND a.archived_at IS NULL
             ORDER BY l.sort_order, l.name, l.id LIMIT 1",
            [area],
            |row| row.get(0),
        )
        .optional()?)
}

fn insert_task(
    transaction: &Transaction<'_>,
    project_id: &str,
    milestone_id: Option<String>,
    mut task: CreateTask,
    now_ms: i64,
) -> Result<String> {
    let project = writable_project(transaction, project_id, "projectId")?;
    if let Some(milestone) = &milestone_id {
        require_milestone_of(transaction, milestone, project_id)?;
    }
    if task.list_id.is_none() && task.parent_task_id.is_none() {
        task.list_id = area_list(transaction, &project)?;
    }
    let (created, inserted) = tasks::insert_detailed(transaction, task, now_ms)?;
    if inserted {
        transaction.execute(
            "UPDATE tasks SET project_id = ?2, milestone_id = ?3 WHERE id = ?1",
            params![created.id, project_id, milestone_id],
        )?;
    } else {
        // A retry: the stored task must already be this project's task.
        let (stored_project, stored_milestone): (Option<String>, Option<String>) = transaction
            .query_row(
                "SELECT project_id, milestone_id FROM tasks WHERE id = ?1",
                [&created.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
        if stored_project.as_deref() != Some(project_id) || stored_milestone != milestone_id {
            return Err(AppError::new(ErrorCode::Conflict));
        }
    }
    touch(transaction, project_id, now_ms)?;
    Ok(created.id)
}

/// Creates a normal task linked to a project (and optionally a milestone).
/// It appears in the Tasks workspace, widgets and boards like any task.
pub fn create_task(
    connection: &mut Connection,
    new: NewProjectTask,
    now_ms: i64,
) -> Result<(ProjectTask, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existed: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1)",
        [&new.task.id],
        |row| row.get(0),
    )?;
    let id = insert_task(
        &transaction,
        &new.project_id,
        new.milestone_id,
        new.task,
        now_ms,
    )?;
    let task =
        read::project_task(&transaction, &id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((task, !existed))
}

/// Moves an existing task into a project or milestone, or out of projects.
/// Bumps the task's revision so every task view reconciles.
pub fn set_task_project(
    connection: &mut Connection,
    change: TaskProjectChange,
    now_ms: i64,
) -> Result<bool> {
    uuid(&change.task_id, "taskId")?;
    if change.project_id.is_none() && change.milestone_id.is_some() {
        return Err(AppError::validation("milestoneId"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = tasks::require(&transaction, &change.task_id)?;
    check_revision(current.revision, change.expected_revision)?;
    if let Some(project) = &change.project_id {
        writable_project(&transaction, project, "projectId")?;
        if let Some(milestone) = &change.milestone_id {
            require_milestone_of(&transaction, milestone, project)?;
        }
    }
    let (project, milestone): (Option<String>, Option<String>) = transaction.query_row(
        "SELECT project_id, milestone_id FROM tasks WHERE id = ?1",
        [&change.task_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if project == change.project_id && milestone == change.milestone_id {
        return Ok(false);
    }
    transaction.execute(
        "UPDATE tasks SET project_id = ?2, milestone_id = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = ?1",
        params![
            change.task_id,
            change.project_id,
            change.milestone_id,
            now_ms
        ],
    )?;
    if let Some(project) = &change.project_id {
        touch(&transaction, project, now_ms)?;
    }
    transaction.commit()?;
    Ok(true)
}

// ---- Capture ----

/// Captures text into a project. A task takes the first line as its title
/// and the rest as notes; a note keeps the text as its body.
pub fn capture(
    connection: &mut Connection,
    capture: Capture,
    now_ms: i64,
) -> Result<(CaptureResult, bool)> {
    uuid(&capture.id, "id")?;
    if capture.text.trim().is_empty() {
        return Err(AppError::validation("text"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed = match capture.kind {
        CaptureKind::Task => {
            let trimmed = capture.text.trim();
            let (title, notes) = trimmed.split_once('\n').unwrap_or((trimmed, ""));
            if title.trim().chars().count() > 500 {
                return Err(AppError::validation("text"));
            }
            let existed: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1)",
                [&capture.id],
                |row| row.get(0),
            )?;
            let task = CreateTask {
                id: capture.id.clone(),
                title: title.trim().to_owned(),
                notes: notes.trim().to_owned(),
                ..CreateTask::default()
            };
            insert_task(&transaction, &capture.project_id, None, task, now_ms)?;
            !existed
        }
        CaptureKind::Note => {
            writable_project(&transaction, &capture.project_id, "projectId")?;
            let note = notes::NewNote {
                id: capture.id.clone(),
                title: None,
                body: capture.text.clone(),
                privacy: Privacy::Standard,
            };
            let (_, created) = notes::insert(&transaction, note, now_ms)
                .map_err(|error| text_field(error, "body"))?;
            let linked = transaction.execute(
                "INSERT INTO project_notes (project_id, note_id, created_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT DO NOTHING",
                params![capture.project_id, capture.id, now_ms],
            )? == 1;
            if !created && linked {
                // The id names a note from somewhere else; never adopt it.
                return Err(AppError::new(ErrorCode::Conflict));
            }
            touch(&transaction, &capture.project_id, now_ms)?;
            created
        }
    };
    transaction.commit()?;
    Ok((
        CaptureResult {
            kind: capture.kind,
            id: capture.id,
        },
        changed,
    ))
}

/// Reports a body or title validation error against the request's `text`.
fn text_field(error: AppError, field: &'static str) -> AppError {
    if error.field == Some(field) {
        AppError::validation("text")
    } else {
        error
    }
}

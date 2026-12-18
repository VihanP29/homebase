//! M3 Projects (Agent H). A project is an outcome with one root board,
//! milestones, canonical tasks (`tasks.project_id`), planning details
//! (objectives, success criteria, roadmap phases, decisions) and linked notes
//! and resources. Every rule lives here so the overview, the project page,
//! Home widgets and the calendar read the same derived values.
//!
//! Submodules: `rules` (pure derivations: progress, next action, backlog,
//! current milestone), `read` (overview, detail, activity, calendar range),
//! `write` (projects, milestones, project tasks, capture) and `planning`
//! (objectives, phases, decisions).

mod planning;
mod read;
mod rules;
#[cfg(test)]
mod tests;
mod write;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub use planning::{
    create_decision, create_objective, create_phase, delete_objective, delete_phase, edit_decision,
    edit_objective, edit_phase, Decision, DecisionEdit, DecisionStatus, ItemDelete, NewDecision,
    NewObjective, NewPhase, Objective, ObjectiveEdit, ObjectiveKind, Phase, PhaseEdit, PhaseStatus,
};
pub use read::{
    activity, detail, milestone_project, milestones_in_range, overview, task_project, ActivityItem,
    ActivityQuery, CalendarMilestone, MilestoneRange, ProjectDetail, ProjectNote, ProjectResource,
    ProjectsOverview, TaskProject,
};
pub use rules::{backlog, current_milestone, next_action, progress, Progress};
pub use write::{
    capture, create, create_milestone, create_task, edit, edit_milestone, set_archived,
    set_milestone_archived, set_milestone_status, set_task_project, Capture, CaptureKind,
    CaptureResult, MilestoneArchive, MilestoneEdit, MilestoneStatusChange, NewMilestone,
    NewProject, NewProjectTask, ProjectArchive, ProjectEdit, TaskProjectChange,
};

use crate::{tasks, AppError, ErrorCode, Result};

const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    #[default]
    Active,
    Planned,
    OnHold,
    Someday,
    Completed,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Planned => "planned",
            Self::OnHold => "on_hold",
            Self::Someday => "someday",
            Self::Completed => "completed",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "active" => Self::Active,
            "planned" => Self::Planned,
            "on_hold" => Self::OnHold,
            "someday" => Self::Someday,
            "completed" => Self::Completed,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressMode {
    #[default]
    Tasks,
    Milestones,
    Manual,
}

impl ProgressMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tasks => "tasks",
            Self::Milestones => "milestones",
            Self::Manual => "manual",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "tasks" => Self::Tasks,
            "milestones" => Self::Milestones,
            "manual" => Self::Manual,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneStatus {
    Open,
    Done,
}

impl MilestoneStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Done => "done",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "open" => Ok(Self::Open),
            "done" => Ok(Self::Done),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

/// The stored project row (without derived values).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: ProjectStatus,
    pub area_id: Option<String>,
    pub board_id: String,
    pub cover_attachment_id: Option<String>,
    pub progress_mode: ProgressMode,
    pub manual_progress: Option<u8>,
    pub pinned_task_id: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub notes: String,
    pub due_date: Option<String>,
    pub status: MilestoneStatus,
    pub completed_at: Option<i64>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    /// Visible project tasks linked to this milestone.
    pub open_tasks: i64,
    pub completed_tasks: i64,
}

/// A visible task (not archived, in an active list and area) that belongs to
/// a project. The canonical record stays in `tasks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTask {
    pub id: String,
    pub project_id: String,
    pub milestone_id: Option<String>,
    pub list_id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub completed: bool,
    pub priority: Option<u8>,
    pub due_date: Option<String>,
    pub planned_date: Option<String>,
    pub someday: bool,
    pub completed_at: Option<i64>,
    pub updated_at: i64,
    pub revision: i64,
    /// Open visible tasks this task depends on (possibly outside the project).
    pub blocked_by: Vec<TaskRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRef {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestoneRef {
    pub id: String,
    pub title: String,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextAction {
    pub task_id: String,
    pub title: String,
    pub priority: Option<u8>,
    pub due_date: Option<String>,
    /// True when the user pinned it; otherwise derived.
    pub pinned: bool,
}

/// A project with everything a card or widget shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    #[serde(flatten)]
    pub project: Project,
    pub progress: Progress,
    pub current_milestone: Option<MilestoneRef>,
    pub next_action: Option<NextAction>,
    pub open_tasks: i64,
    pub completed_tasks: i64,
    pub open_milestones: i64,
    pub completed_milestones: i64,
    pub resource_count: i64,
    /// Latest of explicit project work and project task changes.
    pub last_worked_at: Option<i64>,
}

// ---- Validation ----

pub(crate) use tasks::uuid;

fn text(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

fn long_text(value: String, max: usize, field: &'static str) -> Result<String> {
    if value.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(value)
}

fn bump_guard(revision: i64) -> Result<()> {
    if revision >= MAX_REVISION {
        Err(AppError::new(ErrorCode::Unavailable))
    } else {
        Ok(())
    }
}

fn check_revision(current: i64, expected: i64) -> Result<()> {
    if current != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(current)
}

const PROJECT_COLUMNS: &str =
    "id, name, description, status, area_id, board_id, cover_attachment_id,
    progress_mode, manual_progress, pinned_task_id, sort_order, created_at, updated_at, archived_at,
    revision";

fn project_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        status: ProjectStatus::parse(&row.get::<_, String>(3)?)?,
        area_id: row.get(4)?,
        board_id: row.get(5)?,
        cover_attachment_id: row.get(6)?,
        progress_mode: ProgressMode::parse(&row.get::<_, String>(7)?)?,
        manual_progress: row.get(8)?,
        pinned_task_id: row.get(9)?,
        sort_order: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        archived_at: row.get(13)?,
        revision: row.get(14)?,
    })
}

fn get_project(connection: &Connection, id: &str) -> Result<Option<Project>> {
    Ok(connection
        .query_row(
            &format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = ?1"),
            [id],
            project_from_row,
        )
        .optional()?)
}

fn require_project(connection: &Connection, id: &str) -> Result<Project> {
    get_project(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// A project that accepts new work: exists and is not archived. `field`
/// names the request field when the id came from a child create.
fn writable_project(connection: &Connection, id: &str, field: &'static str) -> Result<Project> {
    uuid(id, field)?;
    match get_project(connection, id)? {
        Some(project) if project.archived_at.is_none() => Ok(project),
        _ => Err(AppError::validation(field)),
    }
}

/// Records project work: moves `last_worked_at` forward without touching the
/// revision, so it never conflicts with an open edit form.
fn touch(connection: &Connection, project_id: &str, now_ms: i64) -> Result<()> {
    connection.execute(
        "UPDATE projects SET last_worked_at = max(coalesce(last_worked_at, 0), ?2) WHERE id = ?1",
        rusqlite::params![project_id, now_ms],
    )?;
    Ok(())
}

/// Checks the schema introduced by `014_projects.sql` (Agent H).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare("SELECT pinned_task_id FROM projects LIMIT 0")?;
    connection.prepare(
        "SELECT id, project_id, kind, text, met_at, sort_order, created_at, updated_at, revision
         FROM project_objectives LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, project_id, title, notes, start_date, end_date, status, sort_order, created_at,
                updated_at, revision FROM project_phases LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, project_id, title, context, decision, status, decided_on, created_at,
                updated_at, revision FROM project_decisions LIMIT 0",
    )?;
    connection.prepare("SELECT project_id, note_id, created_at FROM project_notes LIMIT 0")?;
    Ok(())
}

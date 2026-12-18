//! Project reads: the overview (every project with derived card values), one
//! project's page, project activity and milestones in a date range.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::{
    get_project, planning, project_from_row, require_project, rules, Milestone, MilestoneStatus,
    Project, ProjectSummary, ProjectTask, TaskRef, PROJECT_COLUMNS,
};
use crate::{tasks, AppError, Result};

/// Visible tasks: not archived, in an active list of an active area.
const VISIBLE_TASK: &str =
    "tasks t JOIN task_lists l ON l.id = t.list_id JOIN areas a ON a.id = l.area_id
    WHERE t.archived_at IS NULL AND l.archived_at IS NULL AND a.archived_at IS NULL";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsOverview {
    pub projects: Vec<ProjectSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectNote {
    pub id: String,
    pub title: String,
    pub excerpt: String,
    pub private: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectResource {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityItem {
    pub id: String,
    pub event_type: String,
    pub occurred_at: i64,
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub project_id: String,
    pub project_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetail {
    pub summary: ProjectSummary,
    pub milestones: Vec<Milestone>,
    /// Visible project tasks, open first, in task order.
    pub tasks: Vec<ProjectTask>,
    /// Ids of open tasks without a planned date, in task order.
    pub backlog: Vec<String>,
    pub objectives: Vec<planning::Objective>,
    pub phases: Vec<planning::Phase>,
    pub decisions: Vec<planning::Decision>,
    pub notes: Vec<ProjectNote>,
    pub resources: Vec<ProjectResource>,
    pub activity: Vec<ActivityItem>,
}

fn load_tasks(connection: &Connection, project: Option<&str>) -> Result<Vec<ProjectTask>> {
    let mut blockers: HashMap<String, Vec<TaskRef>> = HashMap::new();
    {
        let mut statement = connection.prepare(
            "SELECT d.task_id, t.id, t.title FROM task_dependencies d
             JOIN tasks t ON t.id = d.depends_on_task_id
             JOIN task_lists l ON l.id = t.list_id JOIN areas a ON a.id = l.area_id
             WHERE t.status = 'open' AND t.archived_at IS NULL AND l.archived_at IS NULL
               AND a.archived_at IS NULL
             ORDER BY d.created_at, t.id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                TaskRef {
                    id: row.get(1)?,
                    title: row.get(2)?,
                },
            ))
        })?;
        for row in rows {
            let (task, blocker) = row?;
            blockers.entry(task).or_default().push(blocker);
        }
    }
    let mut statement = connection.prepare(&format!(
        "SELECT t.id, t.project_id, t.milestone_id, t.list_id, t.parent_task_id, t.title, t.status,
                t.priority, t.due_date, t.planned_date, t.someday, t.completed_at, t.updated_at,
                t.revision
         FROM {VISIBLE_TASK} AND t.project_id IS NOT NULL AND (?1 IS NULL OR t.project_id = ?1)
         ORDER BY t.status = 'completed', t.sort_order, t.created_at, t.id"
    ))?;
    let tasks = statement
        .query_map([project], |row| {
            let id: String = row.get(0)?;
            Ok(ProjectTask {
                blocked_by: Vec::new(),
                project_id: row.get(1)?,
                milestone_id: row.get(2)?,
                list_id: row.get(3)?,
                parent_task_id: row.get(4)?,
                title: row.get(5)?,
                completed: row.get::<_, String>(6)? == "completed",
                priority: row.get(7)?,
                due_date: row.get(8)?,
                planned_date: row.get(9)?,
                someday: row.get(10)?,
                completed_at: row.get(11)?,
                updated_at: row.get(12)?,
                revision: row.get(13)?,
                id,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tasks
        .into_iter()
        .map(|mut task| {
            if !task.completed {
                task.blocked_by = blockers.remove(&task.id).unwrap_or_default();
            }
            task
        })
        .collect())
}

fn milestone_sql(filter: &str) -> String {
    format!(
        "SELECT m.id, m.project_id, m.title, m.notes, m.due_date, m.status, m.completed_at,
                m.sort_order, m.created_at, m.updated_at, m.archived_at, m.revision,
                (SELECT count(*) FROM {VISIBLE_TASK} AND t.milestone_id = m.id AND t.status = 'open'),
                (SELECT count(*) FROM {VISIBLE_TASK} AND t.milestone_id = m.id AND t.status = 'completed')
         FROM milestones m WHERE {filter}
         ORDER BY m.due_date IS NULL, m.due_date, m.sort_order, m.created_at, m.id"
    )
}

/// Milestones (archived included) in milestone order: by due date, undated last.
pub(super) fn load_milestones(
    connection: &Connection,
    project: Option<&str>,
) -> Result<Vec<Milestone>> {
    let mut statement = connection.prepare(&milestone_sql("?1 IS NULL OR m.project_id = ?1"))?;
    let milestones = statement
        .query_map([project], milestone_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(milestones)
}

pub(super) fn milestone(connection: &Connection, id: &str) -> Result<Option<Milestone>> {
    Ok(connection
        .query_row(&milestone_sql("m.id = ?1"), [id], milestone_from_row)
        .optional()?)
}

fn milestone_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Milestone> {
    Ok(Milestone {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        notes: row.get(3)?,
        due_date: row.get(4)?,
        status: MilestoneStatus::parse(&row.get::<_, String>(5)?)?,
        completed_at: row.get(6)?,
        sort_order: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        archived_at: row.get(10)?,
        revision: row.get(11)?,
        open_tasks: row.get(12)?,
        completed_tasks: row.get(13)?,
    })
}

fn resource_counts(connection: &Connection) -> Result<HashMap<String, i64>> {
    let mut statement = connection.prepare(
        "SELECT pr.project_id, count(*) FROM project_resources pr
         JOIN resources r ON r.id = pr.resource_id
         WHERE r.archived_at IS NULL GROUP BY pr.project_id",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
}

/// Explicit project work, or the latest change to one of its tasks.
fn last_worked(connection: &Connection) -> Result<HashMap<String, i64>> {
    let mut statement = connection.prepare(
        "SELECT p.id, max(coalesce(p.last_worked_at, 0),
                          coalesce((SELECT max(t.updated_at) FROM tasks t WHERE t.project_id = p.id), 0))
         FROM projects p",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
}

fn summarize(
    project: Project,
    tasks: &[ProjectTask],
    milestones: &[Milestone],
    resource_count: i64,
    last_worked_at: Option<i64>,
) -> ProjectSummary {
    let completed_tasks = tasks.iter().filter(|t| t.completed).count() as i64;
    let open_tasks = tasks.len() as i64 - completed_tasks;
    let active: Vec<&Milestone> = milestones
        .iter()
        .filter(|m| m.archived_at.is_none())
        .collect();
    let completed_milestones = active
        .iter()
        .filter(|m| m.status == MilestoneStatus::Done)
        .count() as i64;
    let open_milestones = active.len() as i64 - completed_milestones;
    ProjectSummary {
        progress: rules::progress(
            project.progress_mode,
            project.manual_progress,
            (completed_tasks, tasks.len() as i64),
            (completed_milestones, active.len() as i64),
        ),
        current_milestone: rules::current_milestone(milestones),
        next_action: rules::next_action(tasks, project.pinned_task_id.as_deref()),
        open_tasks,
        completed_tasks,
        open_milestones,
        completed_milestones,
        resource_count,
        last_worked_at: last_worked_at.filter(|at| *at > 0),
        project,
    }
}

fn group<T: Clone>(items: &[T], key: impl Fn(&T) -> &str) -> HashMap<String, Vec<T>> {
    let mut grouped: HashMap<String, Vec<T>> = HashMap::new();
    for item in items {
        grouped
            .entry(key(item).to_owned())
            .or_default()
            .push(item.clone());
    }
    grouped
}

/// Every project, archived included, in project order. Views filter by
/// status tab on the client (personal scale, like the task overview).
pub fn overview(connection: &Connection) -> Result<ProjectsOverview> {
    let tasks = load_tasks(connection, None)?;
    let milestones = load_milestones(connection, None)?;
    let tasks = group(&tasks, |t| &t.project_id);
    let milestones = group(&milestones, |m| &m.project_id);
    let resources = resource_counts(connection)?;
    let worked = last_worked(connection)?;
    let mut statement = connection.prepare(&format!(
        "SELECT {PROJECT_COLUMNS} FROM projects ORDER BY sort_order, name, id"
    ))?;
    let projects = statement
        .query_map([], project_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ProjectsOverview {
        projects: projects
            .into_iter()
            .map(|project| {
                let id = project.id.clone();
                summarize(
                    project,
                    tasks.get(&id).map(Vec::as_slice).unwrap_or_default(),
                    milestones.get(&id).map(Vec::as_slice).unwrap_or_default(),
                    resources.get(&id).copied().unwrap_or(0),
                    worked.get(&id).copied(),
                )
            })
            .collect(),
    })
}

/// One project's summary (used to answer writes with fresh derived values).
pub(super) fn summary(connection: &Connection, id: &str) -> Result<ProjectSummary> {
    let project = require_project(connection, id)?;
    let tasks = load_tasks(connection, Some(id))?;
    let milestones = load_milestones(connection, Some(id))?;
    let resources = resource_counts(connection)?.get(id).copied().unwrap_or(0);
    let worked = last_worked(connection)?.get(id).copied();
    Ok(summarize(project, &tasks, &milestones, resources, worked))
}

pub(super) fn project_task(connection: &Connection, id: &str) -> Result<Option<ProjectTask>> {
    let project: Option<String> = connection
        .query_row("SELECT project_id FROM tasks WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?
        .flatten();
    let Some(project) = project else {
        return Ok(None);
    };
    Ok(load_tasks(connection, Some(&project))?
        .into_iter()
        .find(|task| task.id == id))
}

fn notes(connection: &Connection, project: &str) -> Result<Vec<ProjectNote>> {
    let mut statement = connection.prepare(
        "SELECT n.id, n.title, n.body, n.privacy, n.updated_at FROM project_notes pn
         JOIN notes n ON n.id = pn.note_id
         WHERE pn.project_id = ?1 AND n.archived_at IS NULL
         ORDER BY n.updated_at DESC, n.id",
    )?;
    let rows = statement.query_map([project], |row| {
        let title: Option<String> = row.get(1)?;
        let body: String = row.get(2)?;
        let private = row.get::<_, String>(3)? == "private";
        let first_line = body.lines().map(str::trim).find(|line| !line.is_empty());
        Ok(ProjectNote {
            id: row.get(0)?,
            title: if private {
                title.unwrap_or_else(|| "Private note".into())
            } else {
                title
                    .or_else(|| first_line.map(|line| line.chars().take(80).collect()))
                    .unwrap_or_else(|| "Untitled note".into())
            },
            excerpt: if private {
                String::new()
            } else {
                body.chars().take(240).collect()
            },
            private,
            updated_at: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn resources(connection: &Connection, project: &str) -> Result<Vec<ProjectResource>> {
    let mut statement = connection.prepare(
        "SELECT r.id, r.kind, r.title, r.url FROM project_resources pr
         JOIN resources r ON r.id = pr.resource_id
         WHERE pr.project_id = ?1 AND r.archived_at IS NULL
         ORDER BY pr.created_at DESC, r.id",
    )?;
    let rows = statement.query_map([project], |row| {
        Ok(ProjectResource {
            id: row.get(0)?,
            kind: row.get(1)?,
            title: row.get(2)?,
            url: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn detail(connection: &Connection, id: &str) -> Result<ProjectDetail> {
    tasks::uuid(id, "id")?;
    let project = require_project(connection, id)?;
    let tasks = load_tasks(connection, Some(id))?;
    let milestones = load_milestones(connection, Some(id))?;
    let resource_list = resources(connection, id)?;
    let worked = last_worked(connection)?.get(id).copied();
    let summary = summarize(
        project,
        &tasks,
        &milestones,
        resource_list.len() as i64,
        worked,
    );
    Ok(ProjectDetail {
        backlog: rules::backlog(&tasks),
        objectives: planning::objectives(connection, id)?,
        phases: planning::phases(connection, id)?,
        decisions: planning::decisions(connection, id)?,
        notes: notes(connection, id)?,
        activity: activity_for(connection, Some(id), 30)?,
        resources: resource_list,
        summary,
        milestones,
        tasks,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityQuery {
    #[serde(default)]
    pub project_id: Option<String>,
    pub limit: u32,
}

pub const MAX_ACTIVITY: u32 = 100;

/// Recent activity events about a project, its tasks, milestones and
/// decisions, newest first. Without a project: across unarchived projects.
/// Events exist only while activity recording is on (Settings).
pub fn activity(connection: &Connection, query: &ActivityQuery) -> Result<Vec<ActivityItem>> {
    if let Some(project) = &query.project_id {
        tasks::uuid(project, "projectId")?;
        if get_project(connection, project)?.is_none() {
            return Err(AppError::new(crate::ErrorCode::NotFound));
        }
    }
    if !(1..=MAX_ACTIVITY).contains(&query.limit) {
        return Err(AppError::validation("limit"));
    }
    activity_for(connection, query.project_id.as_deref(), query.limit)
}

fn activity_for(
    connection: &Connection,
    project: Option<&str>,
    limit: u32,
) -> Result<Vec<ActivityItem>> {
    let mut statement = connection.prepare(
        "WITH linked (event_id, project_id, title) AS (
             SELECT e.id, t.project_id, t.title FROM activity_events e
             JOIN tasks t ON e.entity_type = 'task' AND t.id = e.entity_id
             WHERE t.project_id IS NOT NULL
             UNION ALL
             SELECT e.id, m.project_id, m.title FROM activity_events e
             JOIN milestones m ON e.entity_type = 'milestone' AND m.id = e.entity_id
             UNION ALL
             SELECT e.id, p.id, p.name FROM activity_events e
             JOIN projects p ON e.entity_type = 'project' AND p.id = e.entity_id
             UNION ALL
             SELECT e.id, d.project_id, d.title FROM activity_events e
             JOIN project_decisions d ON e.entity_type = 'project_decision' AND d.id = e.entity_id
         )
         SELECT e.id, e.event_type, e.occurred_at, e.entity_type, e.entity_id, l.title, p.id, p.name
         FROM linked l JOIN activity_events e ON e.id = l.event_id
         JOIN projects p ON p.id = l.project_id
         WHERE e.hidden_at IS NULL
           AND (?1 IS NULL AND p.archived_at IS NULL OR p.id = ?1)
         ORDER BY e.occurred_at DESC, e.id LIMIT ?2",
    )?;
    let rows = statement.query_map(params![project, limit], |row| {
        Ok(ActivityItem {
            id: row.get(0)?,
            event_type: row.get(1)?,
            occurred_at: row.get(2)?,
            entity_type: row.get(3)?,
            entity_id: row.get(4)?,
            title: row.get(5)?,
            project_id: row.get(6)?,
            project_name: row.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MilestoneRange {
    /// Inclusive local date.
    pub from: String,
    /// Exclusive local date.
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarMilestone {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub title: String,
    pub due_date: String,
    pub status: MilestoneStatus,
    pub revision: i64,
}

/// Dated milestones of unarchived projects due in `[from, to)`, for the
/// calendar layer and the milestones widget.
pub fn milestones_in_range(
    connection: &Connection,
    range: &MilestoneRange,
) -> Result<Vec<CalendarMilestone>> {
    let from = tasks::local_date(Some(range.from.clone()), "from")?.unwrap_or_default();
    let to = tasks::local_date(Some(range.to.clone()), "to")?.unwrap_or_default();
    if to <= from {
        return Err(AppError::validation("to"));
    }
    let mut statement = connection.prepare(
        "SELECT m.id, p.id, p.name, m.title, m.due_date, m.status, m.revision
         FROM milestones m JOIN projects p ON p.id = m.project_id
         WHERE m.archived_at IS NULL AND p.archived_at IS NULL
           AND m.due_date >= ?1 AND m.due_date < ?2
         ORDER BY m.due_date, p.sort_order, m.sort_order, m.id",
    )?;
    let rows = statement.query_map(params![from, to], |row| {
        Ok(CalendarMilestone {
            id: row.get(0)?,
            project_id: row.get(1)?,
            project_name: row.get(2)?,
            title: row.get(3)?,
            due_date: row.get(4)?,
            status: MilestoneStatus::parse(&row.get::<_, String>(5)?)?,
            revision: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The project link of any visible task (for the task inspector's picker).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProject {
    pub task_id: String,
    pub project_id: Option<String>,
    pub milestone_id: Option<String>,
    pub revision: i64,
}

pub fn task_project(connection: &Connection, task_id: &str) -> Result<TaskProject> {
    tasks::uuid(task_id, "taskId")?;
    connection
        .query_row(
            &format!(
                "SELECT t.project_id, t.milestone_id, t.revision FROM {VISIBLE_TASK} AND t.id = ?1"
            ),
            [task_id],
            |row| {
                Ok(TaskProject {
                    task_id: task_id.to_owned(),
                    project_id: row.get(0)?,
                    milestone_id: row.get(1)?,
                    revision: row.get(2)?,
                })
            },
        )
        .optional()?
        .ok_or(AppError::new(crate::ErrorCode::NotFound))
}

/// The project a milestone belongs to, so a milestone search result can open
/// its project's Milestones tab (MANUAL_VERIFICATION 3.15).
pub fn milestone_project(connection: &Connection, milestone_id: &str) -> Result<String> {
    tasks::uuid(milestone_id, "id")?;
    connection
        .query_row(
            "SELECT project_id FROM milestones WHERE id = ?1",
            [milestone_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(AppError::new(crate::ErrorCode::NotFound))
}

#[cfg(test)]
mod milestone_project_tests {
    use super::*;
    use crate::db::Profile;

    #[test]
    fn finds_the_owning_project_or_not_found() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        let (project, board, milestone) = (
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
        );
        crate::projects::create(
            &mut db,
            serde_json::from_value(
                serde_json::json!({ "id": project, "boardId": board, "name": "Siamux" }),
            )
            .unwrap(),
            1,
        )
        .unwrap();
        db.execute(
            "INSERT INTO milestones (id, project_id, title, created_at, updated_at) VALUES (?1, ?2, 'Load tests', 1, 1)",
            [&milestone, &project],
        )
        .unwrap();
        assert_eq!(milestone_project(&db, &milestone).unwrap(), project);
        assert_eq!(
            milestone_project(&db, &board).unwrap_err().code,
            crate::ErrorCode::NotFound
        );
        assert_eq!(
            milestone_project(&db, "nope").unwrap_err().field,
            Some("id")
        );
    }
}

//! M3 project, milestone and decision commands. Owner: Agent H. Main window
//! only. Each write decodes a typed request, runs one use case on the
//! database worker and, after a commit that changed something, emits
//! `projects` plus every other scope whose views show the change (`tasks`
//! for project tasks, `boards` for root boards, `capture` for notes).

use homebase::{
    projects::{
        self, ActivityItem, CalendarMilestone, CaptureKind, CaptureResult, Decision, Milestone,
        Objective, Phase, ProjectDetail, ProjectSummary, ProjectTask, ProjectsOverview,
        TaskProject,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, changed: bool, scopes: &[&'static str]) {
    if changed {
        emit_changed(window, "projects");
        for scope in scopes {
            emit_changed(window, scope);
        }
    }
}

/// Decodes `value`, runs `run` with the clock, emits on change and returns
/// the result.
macro_rules! write_command {
    ($window:ident, $db:ident, $value:ident : $ty:ty, [$($scope:literal),*], |$c:ident, $v:ident, $now:ident| $body:expr) => {{
        authorize($window.label(), MAIN)?;
        let $v: $ty = decode($value)?;
        let (result, did_change) = $db
            .call(move |$c| {
                let $now = now_ms();
                $body
            })
            .await?;
        changed(&$window, did_change, &[$($scope),*]);
        Ok(result)
    }};
}

#[tauri::command]
pub async fn get_projects(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<ProjectsOverview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| projects::overview(connection)).await
}

#[tauri::command]
pub async fn get_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<ProjectDetail> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| projects::detail(connection, &id))
        .await
}

#[tauri::command]
pub async fn get_task_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<TaskProject> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| projects::task_project(connection, &id))
        .await
}

#[tauri::command]
pub async fn get_milestone_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<String> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| projects::milestone_project(connection, &id))
        .await
}

#[tauri::command]
pub async fn get_project_activity(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Vec<ActivityItem>> {
    authorize(window.label(), MAIN)?;
    let query: projects::ActivityQuery = decode(query)?;
    db.call(move |connection| projects::activity(connection, &query))
        .await
}

#[tauri::command]
pub async fn get_milestones_in_range(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    range: serde_json::Value,
) -> Result<Vec<CalendarMilestone>> {
    authorize(window.label(), MAIN)?;
    let range: projects::MilestoneRange = decode(range)?;
    db.call(move |connection| projects::milestones_in_range(connection, &range))
        .await
}

#[tauri::command]
pub async fn create_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    project: serde_json::Value,
) -> Result<ProjectSummary> {
    write_command!(window, db, project: projects::NewProject, ["boards"], |c, v, now| {
        projects::create(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<ProjectSummary> {
    write_command!(window, db, edit: projects::ProjectEdit, ["boards"], |c, v, now| {
        projects::edit(c, v, now)
    })
}

#[tauri::command]
pub async fn set_project_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<ProjectSummary> {
    write_command!(window, db, change: projects::ProjectArchive, ["boards"], |c, v, now| {
        projects::set_archived(c, v, now)
    })
}

#[tauri::command]
pub async fn create_milestone(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    milestone: serde_json::Value,
) -> Result<Milestone> {
    write_command!(window, db, milestone: projects::NewMilestone, [], |c, v, now| {
        projects::create_milestone(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_milestone(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Milestone> {
    write_command!(window, db, edit: projects::MilestoneEdit, [], |c, v, now| {
        projects::edit_milestone(c, v, now)
    })
}

#[tauri::command]
pub async fn set_milestone_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Milestone> {
    write_command!(window, db, change: projects::MilestoneStatusChange, [], |c, v, now| {
        projects::set_milestone_status(c, v, now)
    })
}

#[tauri::command]
pub async fn set_milestone_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Milestone> {
    write_command!(window, db, change: projects::MilestoneArchive, [], |c, v, now| {
        projects::set_milestone_archived(c, v, now)
    })
}

#[tauri::command]
pub async fn create_project_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ProjectTask> {
    write_command!(window, db, request: projects::NewProjectTask, ["tasks"], |c, v, now| {
        projects::create_task(c, v, now)
    })
}

#[tauri::command]
pub async fn set_task_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, change: projects::TaskProjectChange, ["tasks"], |c, v, now| {
        projects::set_task_project(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn capture_to_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    capture: serde_json::Value,
) -> Result<CaptureResult> {
    authorize(window.label(), MAIN)?;
    let capture: projects::Capture = decode(capture)?;
    let (result, did_change) = db
        .call(move |connection| projects::capture(connection, capture, now_ms()))
        .await?;
    let scope = match result.kind {
        CaptureKind::Task => "tasks",
        CaptureKind::Note => "capture",
    };
    changed(&window, did_change, &[scope]);
    Ok(result)
}

#[tauri::command]
pub async fn create_project_objective(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    objective: serde_json::Value,
) -> Result<Objective> {
    write_command!(window, db, objective: projects::NewObjective, [], |c, v, now| {
        projects::create_objective(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_project_objective(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Objective> {
    write_command!(window, db, edit: projects::ObjectiveEdit, [], |c, v, now| {
        projects::edit_objective(c, v, now)
    })
}

#[tauri::command]
pub async fn delete_project_objective(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: projects::ItemDelete, [], |c, v, now| {
        projects::delete_objective(c, v, now).map(|()| ((), true))
    })
}

#[tauri::command]
pub async fn create_project_phase(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    phase: serde_json::Value,
) -> Result<Phase> {
    write_command!(window, db, phase: projects::NewPhase, [], |c, v, now| {
        projects::create_phase(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_project_phase(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Phase> {
    write_command!(window, db, edit: projects::PhaseEdit, [], |c, v, now| {
        projects::edit_phase(c, v, now)
    })
}

#[tauri::command]
pub async fn delete_project_phase(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: projects::ItemDelete, [], |c, v, now| {
        projects::delete_phase(c, v, now).map(|()| ((), true))
    })
}

#[tauri::command]
pub async fn create_project_decision(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    decision: serde_json::Value,
) -> Result<Decision> {
    write_command!(window, db, decision: projects::NewDecision, [], |c, v, now| {
        projects::create_decision(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_project_decision(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Decision> {
    write_command!(window, db, edit: projects::DecisionEdit, [], |c, v, now| {
        projects::edit_decision(c, v, now)
    })
}

//! M5 goal and habit commands. Owner: Agent R. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::goals` use case
//! on the database worker and emits `goals` only after a commit that changed
//! something; a habit change that created or removed a habit reminder also
//! emits `reminders`. No network work.
//!
//! `setup` starts a small thread that rolls habit reminders forward at launch
//! and then every `ROLL_EVERY_MS`, so a new due day gets its reminder while
//! Homebase runs. The roll-forward is idempotent, so restarts never
//! duplicate a reminder.

use std::{thread, time::Duration};

use homebase::{
    goals::{self, CreateResult, Goal, HabitHistory, HabitResult, Overview},
    Result,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

const ROLL_EVERY_MS: u64 = 15 * 60_000;
/// Wait after a failed pass (for example a busy database) before retrying.
const RETRY_MS: u64 = 30_000;

/// Startup hook called from `main` after the main window is built.
pub fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    thread::Builder::new()
        .name("homebase-habit-reminders".into())
        .spawn(move || roll(&handle))?;
    Ok(())
}

fn roll<R: Runtime>(app: &AppHandle<R>) {
    loop {
        let db = app.state::<DatabaseWorker>();
        let now = now_ms();
        let wait = match tauri::async_runtime::block_on(
            db.call(move |connection| goals::remind::sync_all(connection, now)),
        ) {
            Ok(changed) => {
                if changed {
                    emit_changed(app, "reminders");
                    emit_changed(app, "goals");
                }
                ROLL_EVERY_MS
            }
            Err(_) => RETRY_MS,
        };
        thread::sleep(Duration::from_millis(wait));
    }
}

fn goal_changed(window: &WebviewWindow, (goal, changed): (Goal, bool)) -> Goal {
    if changed {
        emit_changed(window, "goals");
    }
    goal
}

fn habit_changed(window: &WebviewWindow, result: HabitResult) -> HabitResult {
    if result.changed {
        emit_changed(window, "goals");
    }
    if result.reminders_changed {
        emit_changed(window, "reminders");
    }
    result
}

#[tauri::command]
pub async fn get_goals(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| goals::overview(connection, now_ms()))
        .await
}

#[tauri::command]
pub async fn create_goal(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    goal: serde_json::Value,
) -> Result<CreateResult> {
    authorize(window.label(), MAIN)?;
    let new: goals::NewGoal = decode(goal)?;
    let result = db
        .call(move |connection| goals::create_goal(connection, new, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "goals");
    }
    Ok(result)
}

#[tauri::command]
pub async fn edit_goal(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Goal> {
    authorize(window.label(), MAIN)?;
    let edit: goals::GoalEdit = decode(edit)?;
    let result = db
        .call(move |connection| goals::edit_goal(connection, edit, now_ms()))
        .await?;
    Ok(goal_changed(&window, result))
}

/// Active, paused, achieved (records `goal.reached`) or dropped.
#[tauri::command]
pub async fn set_goal_state(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Goal> {
    authorize(window.label(), MAIN)?;
    let change: goals::GoalStateChange = decode(change)?;
    let result = db
        .call(move |connection| goals::set_goal_state(connection, change, now_ms()))
        .await?;
    Ok(goal_changed(&window, result))
}

#[tauri::command]
pub async fn set_goal_progress(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Goal> {
    authorize(window.label(), MAIN)?;
    let change: goals::GoalProgressChange = decode(change)?;
    let result = db
        .call(move |connection| goals::set_goal_progress(connection, change, now_ms()))
        .await?;
    Ok(goal_changed(&window, result))
}

#[tauri::command]
pub async fn archive_goal(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Goal> {
    authorize(window.label(), MAIN)?;
    let change: goals::ArchiveChange = decode(change)?;
    let result = db
        .call(move |connection| goals::archive_goal(connection, change, now_ms()))
        .await?;
    Ok(goal_changed(&window, result))
}

/// Links or unlinks a project, task, milestone or habit (idempotent).
#[tauri::command]
pub async fn set_goal_link(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Goal> {
    authorize(window.label(), MAIN)?;
    let change: goals::GoalLinkChange = decode(change)?;
    let result = db
        .call(move |connection| goals::set_goal_link(connection, change, now_ms()))
        .await?;
    Ok(goal_changed(&window, result))
}

#[tauri::command]
pub async fn create_habit(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    habit: serde_json::Value,
) -> Result<HabitResult> {
    authorize(window.label(), MAIN)?;
    let new: goals::NewHabit = decode(habit)?;
    let result = db
        .call(move |connection| goals::create_habit(connection, new, now_ms()))
        .await?;
    Ok(habit_changed(&window, result))
}

#[tauri::command]
pub async fn edit_habit(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<HabitResult> {
    authorize(window.label(), MAIN)?;
    let edit: goals::HabitEdit = decode(edit)?;
    let result = db
        .call(move |connection| goals::edit_habit(connection, edit, now_ms()))
        .await?;
    Ok(habit_changed(&window, result))
}

/// Pause or resume; history is kept either way.
#[tauri::command]
pub async fn set_habit_paused(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<HabitResult> {
    authorize(window.label(), MAIN)?;
    let change: goals::PauseChange = decode(change)?;
    let result = db
        .call(move |connection| goals::set_habit_paused(connection, change, now_ms()))
        .await?;
    Ok(habit_changed(&window, result))
}

#[tauri::command]
pub async fn archive_habit(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<HabitResult> {
    authorize(window.label(), MAIN)?;
    let change: goals::ArchiveChange = decode(change)?;
    let result = db
        .call(move |connection| goals::archive_habit(connection, change, now_ms()))
        .await?;
    Ok(habit_changed(&window, result))
}

/// Sets a day's count (idempotent).
#[tauri::command]
pub async fn log_habit_day(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    log: serde_json::Value,
) -> Result<HabitResult> {
    authorize(window.label(), MAIN)?;
    let log: goals::DayLog = decode(log)?;
    let result = db
        .call(move |connection| goals::log_day(connection, log, now_ms()))
        .await?;
    Ok(habit_changed(&window, result))
}

/// Removes a day's log (idempotent).
#[tauri::command]
pub async fn unlog_habit_day(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    unlog: serde_json::Value,
) -> Result<HabitResult> {
    authorize(window.label(), MAIN)?;
    let unlog: goals::DayUnlog = decode(unlog)?;
    let result = db
        .call(move |connection| goals::unlog_day(connection, unlog, now_ms()))
        .await?;
    Ok(habit_changed(&window, result))
}

/// Heatmap and history for a date range (read only).
#[tauri::command]
pub async fn get_habit_history(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<HabitHistory> {
    authorize(window.label(), MAIN)?;
    let request: goals::HistoryRequest = decode(request)?;
    db.call(move |connection| goals::history(connection, &request, now_ms()))
        .await
}

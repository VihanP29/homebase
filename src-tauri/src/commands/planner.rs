//! Daily plans, end-of-day review and rollover, focus sessions commands.
//! Owner: Agent F (M2). Main window only. Emits `planner` after a committed
//! change, and `tasks` when a review changed planned dates.

use homebase::{
    planner::{self, DailyPlan, DayOverview, FocusResult, ReviewResult},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

#[tauri::command]
pub async fn get_planner_day(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<DayOverview> {
    authorize(window.label(), MAIN)?;
    let query: planner::DayQuery = decode(query)?;
    db.call(move |connection| planner::overview(connection, &query, now_ms()))
        .await
}

#[tauri::command]
pub async fn save_daily_plan(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    plan: serde_json::Value,
) -> Result<DailyPlan> {
    authorize(window.label(), MAIN)?;
    let update: planner::PlanUpdate = decode(plan)?;
    let (plan, changed) = db
        .call(move |connection| planner::save_plan(connection, update, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "planner");
    }
    Ok(plan)
}

#[tauri::command]
pub async fn start_focus_session(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    start: serde_json::Value,
) -> Result<FocusResult> {
    authorize(window.label(), MAIN)?;
    let start: planner::FocusStart = decode(start)?;
    let result = db
        .call(move |connection| planner::start_focus(connection, start, now_ms()))
        .await?;
    if result.changed {
        emit_changed(&window, "planner");
    }
    Ok(result)
}

#[tauri::command]
pub async fn change_focus_session(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<FocusResult> {
    authorize(window.label(), MAIN)?;
    let change: planner::FocusChange = decode(change)?;
    let result = db
        .call(move |connection| planner::change_focus(connection, change, now_ms()))
        .await?;
    if result.changed {
        emit_changed(&window, "planner");
    }
    Ok(result)
}

#[tauri::command]
pub async fn submit_daily_review(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    review: serde_json::Value,
) -> Result<ReviewResult> {
    authorize(window.label(), MAIN)?;
    let review: planner::ReviewSubmit = decode(review)?;
    let result = db
        .call(move |connection| planner::submit_review(connection, review, now_ms()))
        .await?;
    if result.changed {
        emit_changed(&window, "planner");
    }
    if result.tasks_changed {
        emit_changed(&window, "tasks");
    }
    Ok(result)
}

//! M5 Weekly Reset review commands. Owner: Agent Q. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::reviews` use
//! case on the database worker and emits `reviews` only after a commit that
//! changed something. Actions on other modules also emit their scope:
//! rescheduling `tasks`, archiving `capture` or `explore`, saving to the
//! journal `journal`. No network work.

use homebase::{
    reviews::{
        self, Comparison, DailyExtras, Objectives, Overview, Priority, Review, ReviewSettings,
        ReviewView, StartResult,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed<T>(window: &WebviewWindow, (value, changed): (T, bool)) -> T {
    if changed {
        emit_changed(window, "reviews");
    }
    value
}

#[tauri::command]
pub async fn get_weekly_reset(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    let query: reviews::ZoneQuery = decode(query)?;
    db.call(move |connection| reviews::overview(connection, &query, now_ms()))
        .await
}

#[tauri::command]
pub async fn get_weekly_review(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<ReviewView> {
    authorize(window.label(), MAIN)?;
    let query: reviews::ReviewQuery = decode(query)?;
    db.call(move |connection| reviews::view(connection, &query, now_ms()))
        .await
}

/// Starts this week's review, or resumes the week's existing one.
#[tauri::command]
pub async fn start_weekly_review(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<StartResult> {
    authorize(window.label(), MAIN)?;
    let request: reviews::StartReview = decode(request)?;
    let result = db
        .call(move |connection| reviews::start(connection, request, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "reviews");
    }
    Ok(result)
}

#[tauri::command]
pub async fn edit_weekly_review(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Review> {
    authorize(window.label(), MAIN)?;
    let edit: reviews::ReviewEdit = decode(edit)?;
    let result = db
        .call(move |connection| reviews::edit(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Freezes the snapshot. A retried completion returns the completed review.
#[tauri::command]
pub async fn complete_weekly_review(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Review> {
    authorize(window.label(), MAIN)?;
    let request: reviews::CompleteReview = decode(request)?;
    let result = db
        .call(move |connection| reviews::complete(connection, request, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn save_weekly_reflection_to_journal(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Review> {
    authorize(window.label(), MAIN)?;
    let request: reviews::JournalSave = decode(request)?;
    let (review, saved) = db
        .call(move |connection| reviews::save_to_journal(connection, request, now_ms()))
        .await?;
    if saved {
        emit_changed(&window, "reviews");
        emit_changed(&window, "journal");
    }
    Ok(review)
}

#[tauri::command]
pub async fn set_weekly_priority_done(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Priority> {
    authorize(window.label(), MAIN)?;
    let change: reviews::PriorityDone = decode(change)?;
    let result = db
        .call(move |connection| reviews::set_priority_done(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Planned date only, through the tasks module.
#[tauri::command]
pub async fn reschedule_review_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let request: reviews::RescheduleTask = decode(request)?;
    let changed = db
        .call(move |connection| reviews::reschedule_task(connection, request, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "tasks");
        emit_changed(&window, "reviews");
    }
    Ok(changed)
}

#[tauri::command]
pub async fn archive_review_capture(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let request: reviews::ArchiveTarget = decode(request)?;
    let changed = db
        .call(move |connection| reviews::archive_capture(connection, request, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "capture");
        emit_changed(&window, "reviews");
    }
    Ok(changed)
}

#[tauri::command]
pub async fn archive_review_explore_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let request: reviews::ArchiveTarget = decode(request)?;
    let changed = db
        .call(move |connection| reviews::archive_explore_item(connection, request, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "explore");
        emit_changed(&window, "reviews");
    }
    Ok(changed)
}

#[tauri::command]
pub async fn compare_weekly_reviews(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Comparison> {
    authorize(window.label(), MAIN)?;
    let query: reviews::CompareQuery = decode(query)?;
    db.call(move |connection| reviews::compare(connection, &query))
        .await
}

#[tauri::command]
pub async fn update_weekly_review_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<ReviewSettings> {
    authorize(window.label(), MAIN)?;
    let update: reviews::SettingsUpdate = decode(update)?;
    let result = db
        .call(move |connection| reviews::update_settings(connection, update))
        .await?;
    Ok(changed(&window, result))
}

/// Home `weekly-objectives` widget.
#[tauri::command]
pub async fn get_weekly_objectives(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Objectives> {
    authorize(window.label(), MAIN)?;
    let query: reviews::ZoneQuery = decode(query)?;
    db.call(move |connection| reviews::objectives(connection, &query, now_ms()))
        .await
}

/// Planner end-of-day review extras (`DailyReviewExtras`).
#[tauri::command]
pub async fn get_daily_review_extras(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<DailyExtras> {
    authorize(window.label(), MAIN)?;
    let query: reviews::DailyQuery = decode(query)?;
    db.call(move |connection| reviews::daily_extras(connection, &query))
        .await
}

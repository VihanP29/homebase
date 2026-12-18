//! M4 Free-Time and resurfacing commands. Owner: Agent M. Main window only.
//! Emits `recommendations` after a committed feedback or settings change.

use homebase::{
    recommend::{
        self, FeedbackResult, HiddenItem, RecommendationSettings, Rediscovery, ResetResult,
        Suggestion, SuggestionSet,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

#[tauri::command]
pub async fn get_free_time_suggestions(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<SuggestionSet> {
    authorize(window.label(), MAIN)?;
    let query: recommend::SuggestQuery = decode(query)?;
    db.call(move |connection| recommend::suggest(connection, &query, now_ms()))
        .await
}

#[tauri::command]
pub async fn get_related_suggestions(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Vec<Suggestion>> {
    authorize(window.label(), MAIN)?;
    let query: recommend::RelatedQuery = decode(query)?;
    db.call(move |connection| recommend::related(connection, &query, now_ms()))
        .await
}

#[tauri::command]
pub async fn get_rediscovery(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Rediscovery> {
    authorize(window.label(), MAIN)?;
    let query: recommend::RediscoveryQuery = decode(query)?;
    db.call(move |connection| recommend::rediscover(connection, &query, now_ms()))
        .await
}

#[tauri::command]
pub async fn record_recommendation_feedback(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    feedback: serde_json::Value,
) -> Result<FeedbackResult> {
    authorize(window.label(), MAIN)?;
    let input: recommend::FeedbackInput = decode(feedback)?;
    let result = db
        .call(move |connection| recommend::record_feedback(connection, input, now_ms()))
        .await?;
    if result.changed {
        emit_changed(&window, "recommendations");
    }
    Ok(result)
}

#[tauri::command]
pub async fn undo_recommendation_feedback(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    undo: serde_json::Value,
) -> Result<FeedbackResult> {
    authorize(window.label(), MAIN)?;
    let undo: recommend::FeedbackUndo = decode(undo)?;
    let result = db
        .call(move |connection| recommend::undo_feedback(connection, undo))
        .await?;
    if result.changed {
        emit_changed(&window, "recommendations");
    }
    Ok(result)
}

#[tauri::command]
pub async fn get_recommendation_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<RecommendationSettings> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| recommend::settings(connection)).await
}

#[tauri::command]
pub async fn update_recommendation_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<RecommendationSettings> {
    authorize(window.label(), MAIN)?;
    let update: recommend::SettingsUpdate = decode(update)?;
    let (settings, changed) = db
        .call(move |connection| recommend::update_settings(connection, update, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "recommendations");
    }
    Ok(settings)
}

#[tauri::command]
pub async fn reset_recommendation_history(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    reset: serde_json::Value,
) -> Result<ResetResult> {
    authorize(window.label(), MAIN)?;
    let reset: recommend::HistoryReset = decode(reset)?;
    let result = db
        .call(move |connection| recommend::reset_history(connection, reset, now_ms()))
        .await?;
    emit_changed(&window, "recommendations");
    Ok(result)
}

#[tauri::command]
pub async fn get_hidden_recommendations(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<HiddenItem>> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| recommend::hidden(connection)).await
}

#[tauri::command]
pub async fn restore_recommendation(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    restore: serde_json::Value,
) -> Result<FeedbackResult> {
    authorize(window.label(), MAIN)?;
    let input: recommend::RestoreInput = decode(restore)?;
    let result = db
        .call(move |connection| recommend::restore(connection, input))
        .await?;
    if result.changed {
        emit_changed(&window, "recommendations");
    }
    Ok(result)
}

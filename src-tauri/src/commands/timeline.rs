//! M5 activity timeline, manual entry and export commands. Owner: Agent P. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::timeline` use
//! case on the database worker and emits `timeline` only after a commit that
//! changed something. Exports are read-only and emit nothing. No network work.

use homebase::{
    timeline::{
        self, Entry, EntryResult, ExportResult, HeatmapView, TimelineSettings, TimelineView,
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
        emit_changed(window, "timeline");
    }
    value
}

#[tauri::command]
pub async fn get_timeline(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<TimelineView> {
    authorize(window.label(), MAIN)?;
    let query: timeline::TimelineQuery = decode(query)?;
    db.call(move |connection| timeline::timeline(connection, &query))
        .await
}

#[tauri::command]
pub async fn get_timeline_heatmap(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<HeatmapView> {
    authorize(window.label(), MAIN)?;
    let query: timeline::HeatmapQuery = decode(query)?;
    db.call(move |connection| timeline::heatmap(connection, &query))
        .await
}

#[tauri::command]
pub async fn get_timeline_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<TimelineSettings> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| timeline::read_policy(connection))
        .await
}

#[tauri::command]
pub async fn update_timeline_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<TimelineSettings> {
    authorize(window.label(), MAIN)?;
    let update: timeline::PolicyUpdate = decode(update)?;
    let result = db
        .call(move |connection| timeline::update_policy(connection, update, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn create_timeline_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    entry: serde_json::Value,
) -> Result<EntryResult> {
    authorize(window.label(), MAIN)?;
    let entry: timeline::NewEntry = decode(entry)?;
    let result = db
        .call(move |connection| timeline::create_entry(connection, entry, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "timeline");
    }
    Ok(result)
}

#[tauri::command]
pub async fn edit_timeline_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Entry> {
    authorize(window.label(), MAIN)?;
    let edit: timeline::EntryEdit = decode(edit)?;
    let result = db
        .call(move |connection| timeline::edit_entry(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Permanent; `confirmed` must be true.
#[tauri::command]
pub async fn delete_timeline_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let request: timeline::EntryDelete = decode(request)?;
    db.call(move |connection| timeline::delete_entry(connection, request))
        .await?;
    emit_changed(&window, "timeline");
    Ok(())
}

#[tauri::command]
pub async fn set_timeline_event_hidden(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let change: timeline::EventHidden = decode(change)?;
    let changed_any = db
        .call(move |connection| timeline::set_event_hidden(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, (changed_any, changed_any)))
}

/// Permanent; `confirmed` must be true.
#[tauri::command]
pub async fn delete_timeline_event(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let request: timeline::EventDelete = decode(request)?;
    db.call(move |connection| timeline::delete_event(connection, request))
        .await?;
    emit_changed(&window, "timeline");
    Ok(())
}

/// Redacted JSON or CSV text of a range; `confirmed` must be true.
#[tauri::command]
pub async fn export_timeline(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ExportResult> {
    authorize(window.label(), MAIN)?;
    let request: timeline::ExportRequest = decode(request)?;
    db.call(move |connection| timeline::export(connection, &request, now_ms()))
        .await
}

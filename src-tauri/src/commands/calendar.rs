//! Calendar event and ICS commands. Owner: Agent E (M2). Main window only.
//! Emits `calendar` after a committed change.
//!
//! ICS import receives the file's text from the webview (the user picks it
//! with a plain `<input type=file>`; size is bounded here and in the parser),
//! so no file-system permission or dialog plugin is needed. Export returns
//! ICS text that the webview saves through a blob download link.

use homebase::{
    calendar::{
        self, external,
        ics::{self, ImportReport},
        CalendarEvent, EventResult, OccurrenceRange,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, result: &EventResult) {
    if result.changed {
        emit_changed(window, "calendar");
    }
}

#[tauri::command]
pub async fn get_calendar_occurrences(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<OccurrenceRange> {
    authorize(window.label(), MAIN)?;
    let query: calendar::RangeQuery = decode(query)?;
    db.call(move |connection| calendar::list(connection, &query))
        .await
}

#[tauri::command]
pub async fn get_calendar_event(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<Option<CalendarEvent>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| calendar::get(connection, &id))
        .await
}

#[tauri::command]
pub async fn get_task_calendar_events(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task_id: String,
) -> Result<Vec<CalendarEvent>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| calendar::for_task(connection, &task_id))
        .await
}

#[tauri::command]
pub async fn create_calendar_event(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    event: serde_json::Value,
) -> Result<EventResult> {
    authorize(window.label(), MAIN)?;
    let event: calendar::NewEvent = decode(event)?;
    let result = db
        .call(move |connection| calendar::create(connection, event, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn edit_calendar_event(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<EventResult> {
    authorize(window.label(), MAIN)?;
    let edit: calendar::EventEdit = decode(edit)?;
    let result = db
        .call(move |connection| calendar::edit(connection, edit, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn move_calendar_event(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<EventResult> {
    authorize(window.label(), MAIN)?;
    let change: calendar::EventMove = decode(change)?;
    let result = db
        .call(move |connection| calendar::move_event(connection, change, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn delete_calendar_event(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let request: calendar::EventDelete = decode(request)?;
    let removed = db
        .call(move |connection| calendar::delete(connection, request, now_ms()))
        .await?;
    if removed {
        emit_changed(&window, "calendar");
    }
    Ok(removed)
}

#[tauri::command]
pub async fn import_calendar_ics(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ImportReport> {
    authorize(window.label(), MAIN)?;
    let request: ics::IcsImport = decode(request)?;
    let report = db
        .call(move |connection| ics::import(connection, request, now_ms()))
        .await?;
    if report.created > 0 || report.updated > 0 {
        emit_changed(&window, "calendar");
        emit_changed(&window, "search");
    }
    Ok(report)
}

#[tauri::command]
pub async fn export_calendar_ics(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<String> {
    authorize(window.label(), MAIN)?;
    let request: ics::IcsExport = decode(request)?;
    db.call(move |connection| ics::export(connection, &request, now_ms()))
        .await
}

#[tauri::command]
pub async fn list_external_calendars(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<external::Source>> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| external::sources(connection)).await
}

macro_rules! external_write {
    ($command:ident, $request:ty, $output:ty, $handler:expr) => {
        #[tauri::command]
        pub async fn $command(
            window: WebviewWindow,
            db: tauri::State<'_, DatabaseWorker>,
            request: serde_json::Value,
        ) -> Result<$output> {
            authorize(window.label(), MAIN)?;
            let request: $request = decode(request)?;
            let result = db
                .call(move |connection| ($handler)(connection, request))
                .await?;
            emit_changed(&window, "calendar");
            Ok(result)
        }
    };
}

external_write!(
    connect_external_calendar,
    external::Connect,
    external::Source,
    external::connect
);
external_write!(
    set_external_calendar_enabled,
    external::SetEnabled,
    external::Source,
    external::set_enabled
);
external_write!(
    remove_external_calendar,
    external::Remove,
    bool,
    external::remove
);
external_write!(
    refresh_external_calendar,
    external::Refresh,
    external::RefreshResult,
    |connection, request| external::refresh(connection, request, now_ms())
);

#[tauri::command]
pub async fn preview_external_calendar(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<external::Changes> {
    authorize(window.label(), MAIN)?;
    let request: external::Snapshot = decode(request)?;
    db.call(move |connection| external::preview(connection, &request))
        .await
}

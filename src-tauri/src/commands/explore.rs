//! M4 Explore item commands. Owner: Agent L. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::explore` use
//! case on the database worker and emits `explore` only after a commit that
//! changed something. Library saves also emit `resources`; conversions emit
//! `tasks` or `projects`; Inbox conversion emits `capture`. No network work.

use homebase::{
    explore::{
        self, ConversionResult, CreateResult, ExploreInboxConversion, ExploreItem, Overview,
        SaveResult,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, (item, changed): (ExploreItem, bool)) -> ExploreItem {
    if changed {
        emit_changed(window, "explore");
    }
    item
}

#[tauri::command]
pub async fn get_explore(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| explore::overview(connection)).await
}

#[tauri::command]
pub async fn create_explore_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    item: serde_json::Value,
) -> Result<CreateResult> {
    authorize(window.label(), MAIN)?;
    let new: explore::NewExploreItem = decode(item)?;
    let library = new.library_resource_id.is_some();
    let result = db
        .call(move |connection| explore::create(connection, new, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "explore");
        if library {
            emit_changed(&window, "resources");
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn edit_explore_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<ExploreItem> {
    authorize(window.label(), MAIN)?;
    let edit: explore::ExploreEdit = decode(edit)?;
    let result = db
        .call(move |connection| explore::edit(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn set_explore_bookmarked(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<ExploreItem> {
    authorize(window.label(), MAIN)?;
    let change: explore::BookmarkChange = decode(change)?;
    let result = db
        .call(move |connection| explore::set_bookmarked(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Experienced, or back to saved (revisit).
#[tauri::command]
pub async fn set_explore_state(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<ExploreItem> {
    authorize(window.label(), MAIN)?;
    let change: explore::StateChange = decode(change)?;
    let result = db
        .call(move |connection| explore::set_state(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn archive_explore_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<ExploreItem> {
    authorize(window.label(), MAIN)?;
    let change: explore::ArchiveChange = decode(change)?;
    let result = db
        .call(move |connection| explore::set_archived(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Records last viewed (tracking only, no revision change).
#[tauri::command]
pub async fn record_explore_viewed(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ExploreItem> {
    authorize(window.label(), MAIN)?;
    let request: explore::ItemId = decode(request)?;
    let item = db
        .call(move |connection| explore::record_viewed(connection, &request.id, now_ms()))
        .await?;
    emit_changed(&window, "explore");
    Ok(item)
}

#[tauri::command]
pub async fn save_explore_to_library(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<SaveResult> {
    authorize(window.label(), MAIN)?;
    let request: explore::LibrarySave = decode(request)?;
    let result = db
        .call(move |connection| explore::save_to_library(connection, request, now_ms()))
        .await?;
    emit_changed(&window, "explore");
    if result.resource_created {
        emit_changed(&window, "resources");
    }
    Ok(result)
}

/// Intentional conversion into a task or project (`confirmed` must be true).
#[tauri::command]
pub async fn convert_explore_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ConversionResult> {
    authorize(window.label(), MAIN)?;
    let request: explore::ConvertExplore = decode(request)?;
    let project = matches!(request.target, explore::ConvertTarget::Project { .. });
    let result = db
        .call(move |connection| explore::convert(connection, request, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "explore");
        emit_changed(&window, if project { "projects" } else { "tasks" });
        if project {
            emit_changed(&window, "boards");
        }
    }
    Ok(result)
}

/// Converts an Inbox capture into an Explore item.
#[tauri::command]
pub async fn convert_inbox_to_explore(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ExploreInboxConversion> {
    authorize(window.label(), MAIN)?;
    let request: explore::InboxToExplore = decode(request)?;
    let result = db
        .call(move |connection| explore::convert_inbox_item(connection, request, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "capture");
        emit_changed(&window, "explore");
    }
    Ok(result)
}

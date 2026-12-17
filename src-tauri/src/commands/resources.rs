//! M3 resource and project-link commands. Owner: Agent J. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::resources` use
//! case on the database worker and emits `resources` only after a commit that
//! changed something. Inbox conversion also emits `capture`. No command does
//! network work: link checks are the user's own action.

use homebase::{
    resources::{self, CreateResult, InboxConversion, Library, Resource},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, (resource, changed): (Resource, bool)) -> Resource {
    if changed {
        emit_changed(window, "resources");
    }
    resource
}

#[tauri::command]
pub async fn get_library(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Library> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| resources::library(connection)).await
}

#[tauri::command]
pub async fn get_project_resources(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<Resource>> {
    authorize(window.label(), MAIN)?;
    let request: resources::ProjectRef = decode(request)?;
    db.call(move |connection| resources::list_by_project(connection, &request.project_id))
        .await
}

#[tauri::command]
pub async fn create_resource(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    resource: serde_json::Value,
) -> Result<CreateResult> {
    authorize(window.label(), MAIN)?;
    let new: resources::NewResource = decode(resource)?;
    let result = db
        .call(move |connection| resources::create(connection, new, now_ms()))
        .await?;
    if result.created || result.linked {
        emit_changed(&window, "resources");
    }
    Ok(result)
}

#[tauri::command]
pub async fn edit_resource(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Resource> {
    authorize(window.label(), MAIN)?;
    let edit: resources::ResourceEdit = decode(edit)?;
    let result = db
        .call(move |connection| resources::edit(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn set_resource_flags(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    flags: serde_json::Value,
) -> Result<Resource> {
    authorize(window.label(), MAIN)?;
    let flags: resources::ResourceFlags = decode(flags)?;
    let result = db
        .call(move |connection| resources::set_flags(connection, flags, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn archive_resource(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Resource> {
    authorize(window.label(), MAIN)?;
    let change: resources::ResourceArchive = decode(change)?;
    let result = db
        .call(move |connection| resources::set_archived(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Records last-opened time. The client then opens the link through
/// `open_external_url` or previews the managed file.
#[tauri::command]
pub async fn record_resource_opened(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Resource> {
    authorize(window.label(), MAIN)?;
    let request: resources::ResourceId = decode(request)?;
    let resource = db
        .call(move |connection| resources::record_opened(connection, &request.id, now_ms()))
        .await?;
    emit_changed(&window, "resources");
    Ok(resource)
}

#[tauri::command]
pub async fn link_resource_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<Resource> {
    authorize(window.label(), MAIN)?;
    let link: resources::ProjectLink = decode(link)?;
    let result = db
        .call(move |connection| resources::link_project(connection, link, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn unlink_resource_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<Resource> {
    authorize(window.label(), MAIN)?;
    let link: resources::ProjectLink = decode(link)?;
    let result = db
        .call(move |connection| resources::unlink_project(connection, link))
        .await?;
    Ok(changed(&window, result))
}

/// Converts an Inbox URL or file capture into a resource (or the existing
/// resource for that URL or file).
#[tauri::command]
pub async fn convert_inbox_to_resource(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<InboxConversion> {
    authorize(window.label(), MAIN)?;
    let request: resources::InboxToResource = decode(request)?;
    let result = db
        .call(move |connection| resources::convert_inbox_item(connection, request, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "capture");
        emit_changed(&window, "resources");
    }
    Ok(result)
}

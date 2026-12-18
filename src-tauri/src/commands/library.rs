//! M4 library enrichment commands. Owner: Agent N. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::library` use
//! case on the database worker and emits `resources` only after a commit
//! that changed something. No command does network work.

use homebase::{
    library::{
        self, collections, enrich, Annotation, Collection, Enrichment, Overview, RecentResource,
        ResourceDetails,
    },
    Result,
};
use serde::Deserialize;
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed<T>(window: &WebviewWindow, (value, changed): (T, bool)) -> T {
    if changed {
        emit_changed(window, "resources");
    }
    value
}

fn flag(window: &WebviewWindow, changed: bool) -> bool {
    if changed {
        emit_changed(window, "resources");
    }
    changed
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResourceRequest {
    resource_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecentRequest {
    limit: usize,
}

#[tauri::command]
pub async fn get_library_overview(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| library::overview(connection)).await
}

#[tauri::command]
pub async fn get_resource_enrichment(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Enrichment> {
    authorize(window.label(), MAIN)?;
    let request: ResourceRequest = decode(request)?;
    db.call(move |connection| enrich::enrichment(connection, &request.resource_id))
        .await
}

#[tauri::command]
pub async fn get_recent_resources(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<RecentResource>> {
    authorize(window.label(), MAIN)?;
    let request: RecentRequest = decode(request)?;
    db.call(move |connection| enrich::recently_accessed(connection, request.limit))
        .await
}

#[tauri::command]
pub async fn create_collection(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    collection: serde_json::Value,
) -> Result<Collection> {
    authorize(window.label(), MAIN)?;
    let new: library::NewCollection = decode(collection)?;
    let result = db
        .call(move |connection| collections::create(connection, new, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn edit_collection(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Collection> {
    authorize(window.label(), MAIN)?;
    let edit: library::CollectionEdit = decode(edit)?;
    let result = db
        .call(move |connection| collections::edit(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn archive_collection(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Collection> {
    authorize(window.label(), MAIN)?;
    let change: library::CollectionArchive = decode(change)?;
    let result = db
        .call(move |connection| collections::set_archived(connection, change, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn reorder_collections(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    order: serde_json::Value,
) -> Result<Vec<Collection>> {
    authorize(window.label(), MAIN)?;
    let order: library::CollectionOrder = decode(order)?;
    let result = db
        .call(move |connection| collections::reorder(connection, order))
        .await?;
    emit_changed(&window, "resources");
    Ok(result)
}

#[tauri::command]
pub async fn add_to_collection(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    membership: serde_json::Value,
) -> Result<Collection> {
    authorize(window.label(), MAIN)?;
    let membership: library::Membership = decode(membership)?;
    let result = db
        .call(move |connection| collections::add(connection, membership, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn remove_from_collection(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    membership: serde_json::Value,
) -> Result<Collection> {
    authorize(window.label(), MAIN)?;
    let membership: library::Membership = decode(membership)?;
    let result = db
        .call(move |connection| collections::remove(connection, membership))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn reorder_collection(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    order: serde_json::Value,
) -> Result<Collection> {
    authorize(window.label(), MAIN)?;
    let order: library::MemberOrder = decode(order)?;
    let result = db
        .call(move |connection| collections::reorder_members(connection, order))
        .await?;
    emit_changed(&window, "resources");
    Ok(result)
}

#[tauri::command]
pub async fn set_resource_details(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<ResourceDetails> {
    authorize(window.label(), MAIN)?;
    let edit: library::DetailsEdit = decode(edit)?;
    let result = db
        .call(move |connection| enrich::set_details(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn create_annotation(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    annotation: serde_json::Value,
) -> Result<Annotation> {
    authorize(window.label(), MAIN)?;
    let new: library::NewAnnotation = decode(annotation)?;
    let result = db
        .call(move |connection| enrich::create_annotation(connection, new, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

#[tauri::command]
pub async fn edit_annotation(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Annotation> {
    authorize(window.label(), MAIN)?;
    let edit: library::AnnotationEdit = decode(edit)?;
    let result = db
        .call(move |connection| enrich::edit_annotation(connection, edit, now_ms()))
        .await?;
    Ok(changed(&window, result))
}

/// Returns the id of the resource the deleted annotation belonged to.
#[tauri::command]
pub async fn delete_annotation(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    target: serde_json::Value,
) -> Result<String> {
    authorize(window.label(), MAIN)?;
    let target: library::AnnotationRef = decode(target)?;
    let resource = db
        .call(move |connection| enrich::delete_annotation(connection, target))
        .await?;
    emit_changed(&window, "resources");
    Ok(resource)
}

/// Links are shared with Agent K's topic side, so `learning` is emitted too.
#[tauri::command]
pub async fn link_resource_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let link: library::TopicLink = decode(link)?;
    let added = db
        .call(move |connection| enrich::link_topic(connection, link, now_ms()))
        .await?;
    if flag(&window, added) {
        emit_changed(&window, "learning");
    }
    Ok(added)
}

#[tauri::command]
pub async fn unlink_resource_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let link: library::TopicLink = decode(link)?;
    let removed = db
        .call(move |connection| enrich::unlink_topic(connection, link))
        .await?;
    if flag(&window, removed) {
        emit_changed(&window, "learning");
    }
    Ok(removed)
}

#[tauri::command]
pub async fn link_resource_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let link: library::NoteLink = decode(link)?;
    let added = db
        .call(move |connection| enrich::link_note(connection, link, now_ms()))
        .await?;
    Ok(flag(&window, added))
}

#[tauri::command]
pub async fn unlink_resource_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let link: library::NoteLink = decode(link)?;
    let removed = db
        .call(move |connection| enrich::unlink_note(connection, link))
        .await?;
    Ok(flag(&window, removed))
}

#[tauri::command]
pub async fn dismiss_duplicate_hint(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    dismissal: serde_json::Value,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let dismissal: library::DuplicateDismissal = decode(dismissal)?;
    let added = db
        .call(move |connection| enrich::dismiss_hint(connection, dismissal, now_ms()))
        .await?;
    Ok(flag(&window, added))
}

//! Task commands. Owner: Agent A.

use homebase::{
    tasks::{self, Overview, Task},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

fn changed(window: &WebviewWindow, changed: bool) {
    if changed {
        emit_changed(window, "tasks");
    }
}

#[tauri::command]
pub async fn get_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| tasks::overview(connection)).await
}

#[tauri::command]
pub async fn create_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task: serde_json::Value,
) -> Result<Task> {
    authorize(window.label(), MAIN)?;
    let task: tasks::NewTask = decode(task)?;
    let (task, created) = db
        .call(move |connection| tasks::create(connection, task, now_ms()))
        .await?;
    changed(&window, created);
    Ok(task)
}

#[tauri::command]
pub async fn edit_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Task> {
    authorize(window.label(), MAIN)?;
    let edit: tasks::TaskEdit = decode(edit)?;
    let (task, edited) = db
        .call(move |connection| tasks::edit(connection, edit, now_ms()))
        .await?;
    changed(&window, edited);
    Ok(task)
}

#[tauri::command]
pub async fn set_task_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Task> {
    authorize(window.label(), MAIN)?;
    let change: tasks::StatusChange = decode(change)?;
    let (task, updated) = db
        .call(move |connection| tasks::set_status(connection, change, now_ms()))
        .await?;
    changed(&window, updated);
    Ok(task)
}

#[tauri::command]
pub async fn archive_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    archive: serde_json::Value,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let archive: tasks::Archive = decode(archive)?;
    db.call(move |connection| tasks::archive(connection, archive, now_ms()))
        .await?;
    changed(&window, true);
    Ok(())
}

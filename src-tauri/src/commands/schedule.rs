//! Time block commands (lead-owned M2 shared contract). Main window only.
//! Emits `schedule` after a committed change, and `tasks` when a block
//! changed its task's planned date.

use homebase::{
    schedule::{self, BlockResult, TimeBlock},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

fn changed(window: &WebviewWindow, result: &BlockResult) {
    if result.changed {
        emit_changed(window, "schedule");
    }
    if result.task_changed {
        emit_changed(window, "tasks");
    }
}

#[tauri::command]
pub async fn get_time_blocks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Vec<TimeBlock>> {
    authorize(window.label(), MAIN)?;
    let query: schedule::RangeQuery = decode(query)?;
    db.call(move |connection| schedule::list(connection, &query))
        .await
}

#[tauri::command]
pub async fn get_task_time_blocks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task_id: String,
) -> Result<Vec<TimeBlock>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| schedule::for_task(connection, &task_id))
        .await
}

#[tauri::command]
pub async fn create_time_block(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    block: serde_json::Value,
) -> Result<BlockResult> {
    authorize(window.label(), MAIN)?;
    let block: schedule::NewBlock = decode(block)?;
    let result = db
        .call(move |connection| schedule::create(connection, block, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn edit_time_block(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<BlockResult> {
    authorize(window.label(), MAIN)?;
    let edit: schedule::BlockEdit = decode(edit)?;
    let result = db
        .call(move |connection| schedule::edit(connection, edit, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn reschedule_time_block(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<BlockResult> {
    authorize(window.label(), MAIN)?;
    let change: schedule::Reschedule = decode(change)?;
    let result = db
        .call(move |connection| schedule::reschedule(connection, change, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn delete_time_block(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let removed = db
        .call(move |connection| schedule::delete(connection, &id))
        .await?;
    if removed {
        emit_changed(&window, "schedule");
    }
    Ok(removed)
}

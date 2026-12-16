//! Task commands. Owner: Agent A. Every command is main-window only, decodes a
//! typed request, runs one use case on the database worker and emits the
//! `tasks` change scope only after a commit that changed something.

use homebase::{
    tasks::{self, ArchivedOverview, Area, Overview, Task, TaskList, Transition},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

fn changed(window: &WebviewWindow, changed: bool) {
    if changed {
        emit_changed(window, "tasks");
    }
}

/// Decodes `value`, runs `run` with the clock and reports whether it changed.
macro_rules! write_command {
    ($window:ident, $db:ident, $value:ident : $ty:ty, |$c:ident, $v:ident, $now:ident| $body:expr) => {{
        authorize($window.label(), MAIN)?;
        let $v: $ty = decode($value)?;
        let (result, did_change) = $db
            .call(move |$c| {
                let $now = now_ms();
                $body
            })
            .await?;
        changed(&$window, did_change);
        Ok(result)
    }};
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
pub async fn get_archived_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<ArchivedOverview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| tasks::archived(connection)).await
}

#[tauri::command]
pub async fn get_task_history(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<Vec<Transition>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| tasks::history(connection, &id))
        .await
}

#[tauri::command]
pub async fn create_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, task: tasks::CreateTask, |c, v, now| tasks::create(c, v, now))
}

#[tauri::command]
pub async fn edit_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, edit: tasks::TaskEdit, |c, v, now| tasks::edit(c, v, now))
}

#[tauri::command]
pub async fn set_task_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, change: tasks::StatusChange, |c, v, now| {
        tasks::set_status(c, v, now)
    })
}

#[tauri::command]
pub async fn set_task_stage(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, change: tasks::StageChange, |c, v, now| {
        tasks::set_stage(c, v, now)
    })
}

#[tauri::command]
pub async fn archive_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    archive: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, archive: tasks::Archive, |c, v, now| {
        tasks::archive(c, v, now).map(|()| ((), true))
    })
}

#[tauri::command]
pub async fn duplicate_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, request: tasks::Duplicate, |c, v, now| {
        tasks::duplicate(c, v, now)
    })
}

#[tauri::command]
pub async fn add_task_dependency(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, change: tasks::DependencyChange, |c, v, now| {
        tasks::add_dependency(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn remove_task_dependency(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, change: tasks::DependencyChange, |c, v, _now| {
        tasks::remove_dependency(c, v).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn move_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: tasks::MoveTasks, |c, v, now| {
        tasks::move_many(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn reschedule_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: tasks::Reschedule, |c, v, now| {
        tasks::reschedule_many(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn set_tasks_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<Task>> {
    write_command!(window, db, request: tasks::StatusChanges, |c, v, now| {
        tasks::set_status_many(c, v, now)
    })
}

#[tauri::command]
pub async fn archive_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: tasks::ArchiveTasks, |c, v, now| {
        tasks::archive_many(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn restore_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, request: tasks::Restore, |c, v, now| tasks::restore(c, v, now))
}

#[tauri::command]
pub async fn delete_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: tasks::DeleteTasks, |c, v, now| {
        tasks::delete_many(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn create_area(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    area: serde_json::Value,
) -> Result<Area> {
    write_command!(window, db, area: tasks::NewArea, |c, v, now| tasks::create_area(c, v, now))
}

#[tauri::command]
pub async fn edit_area(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Area> {
    write_command!(window, db, edit: tasks::AreaEdit, |c, v, now| tasks::edit_area(c, v, now))
}

#[tauri::command]
pub async fn reorder_areas(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    order: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, order: tasks::AreaOrder, |c, v, now| {
        tasks::reorder_areas(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn set_area_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, change: tasks::ContainerArchive, |c, v, now| {
        tasks::set_area_archived(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn create_list(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    list: serde_json::Value,
) -> Result<TaskList> {
    write_command!(window, db, list: tasks::NewList, |c, v, now| tasks::create_list(c, v, now))
}

#[tauri::command]
pub async fn edit_list(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<TaskList> {
    write_command!(window, db, edit: tasks::ListEdit, |c, v, now| tasks::edit_list(c, v, now))
}

#[tauri::command]
pub async fn reorder_lists(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    order: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, order: tasks::ListOrder, |c, v, now| {
        tasks::reorder_lists(c, v, now).map(|changed| ((), changed))
    })
}

#[tauri::command]
pub async fn set_list_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, change: tasks::ContainerArchive, |c, v, now| {
        tasks::set_list_archived(c, v, now).map(|changed| ((), changed))
    })
}

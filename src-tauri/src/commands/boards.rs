//! M3 board, placement and connector commands. Owner: Agent I. Main window
//! only. Each write emits `boards` after a committed change, plus `tasks`
//! when a canonical task changed (a task created or completed on a board) and
//! `capture` when a note or Inbox capture changed, so every view refreshes.

use homebase::{
    boards::{
        self, BoardSummary, BoardView, BoardsOverview, Changes, Connector, Item, ItemGeometry,
        Placeable, TemplateResult,
    },
    tasks::Task,
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn emit(window: &WebviewWindow, changes: Changes) {
    if changes.boards {
        emit_changed(window, "boards");
    }
    if changes.tasks {
        emit_changed(window, "tasks");
    }
    if changes.capture {
        emit_changed(window, "capture");
    }
}

/// Decodes `value`, runs `run` on the worker and emits what it changed.
macro_rules! write_command {
    ($window:ident, $db:ident, $value:ident : $ty:ty, |$c:ident, $v:ident, $now:ident| $body:expr) => {{
        authorize($window.label(), MAIN)?;
        let $v: $ty = decode($value)?;
        let (result, changes) = $db
            .call(move |$c| {
                let $now = now_ms();
                $body
            })
            .await?;
        emit(&$window, changes);
        Ok(result)
    }};
}

#[tauri::command]
pub async fn get_boards(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<BoardsOverview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| boards::overview(connection)).await
}

#[tauri::command]
pub async fn get_board(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<BoardView> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| boards::view(connection, &id))
        .await
}

#[tauri::command]
pub async fn create_board(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    board: serde_json::Value,
) -> Result<BoardSummary> {
    write_command!(window, db, board: boards::NewSpace, |c, v, now| boards::create(c, v, now))
}

#[tauri::command]
pub async fn rename_board(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<BoardSummary> {
    write_command!(window, db, edit: boards::BoardEdit, |c, v, now| boards::rename(c, v, now))
}

#[tauri::command]
pub async fn set_board_pinned(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<BoardSummary> {
    write_command!(window, db, change: boards::PinChange, |c, v, now| {
        boards::set_pinned(c, v, now)
    })
}

#[tauri::command]
pub async fn reorder_boards(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    order: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, order: boards::BoardOrder, |c, v, now| {
        boards::reorder(c, v, now).map(|changes| ((), changes))
    })
}

#[tauri::command]
pub async fn move_board(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<BoardSummary> {
    write_command!(window, db, request: boards::BoardMove, |c, v, now| {
        boards::move_board(c, v, now)
    })
}

#[tauri::command]
pub async fn set_board_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<BoardSummary> {
    write_command!(window, db, change: boards::BoardArchive, |c, v, now| {
        boards::set_archived(c, v, now)
    })
}

/// View state only: no revision, no change event.
#[tauri::command]
pub async fn save_board_viewport(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
    viewport: serde_json::Value,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let viewport: boards::Viewport = decode(viewport)?;
    db.call(move |connection| boards::save_viewport(connection, &id, viewport))
        .await
}

#[tauri::command]
pub async fn apply_board_template(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<TemplateResult> {
    write_command!(window, db, request: boards::TemplateApply, |c, v, now| {
        boards::apply_template(c, v, now)
    })
}

#[tauri::command]
pub async fn create_board_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    item: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, item: boards::NewItem, |c, v, now| boards::create_item(c, v, now))
}

#[tauri::command]
pub async fn update_board_items(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<Vec<ItemGeometry>> {
    write_command!(window, db, update: boards::ItemsUpdate, |c, v, now| {
        boards::update_items(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_board_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, edit: boards::ItemContentEdit, |c, v, now| {
        boards::edit_item_content(c, v, now)
    })
}

#[tauri::command]
pub async fn remove_board_items(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    write_command!(window, db, request: boards::ItemsRemove, |c, v, now| {
        boards::remove_items(c, v, now).map(|changes| ((), changes))
    })
}

#[tauri::command]
pub async fn set_board_task_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Task> {
    write_command!(window, db, change: boards::TaskStatusChange, |c, v, now| {
        boards::set_task_status(c, v, now)
    })
}

#[tauri::command]
pub async fn convert_inbox_to_card(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, request: boards::InboxToCard, |c, v, now| {
        boards::convert_inbox_to_card(c, v, now)
    })
}

#[tauri::command]
pub async fn get_placeable(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    query: serde_json::Value,
) -> Result<Vec<Placeable>> {
    authorize(window.label(), MAIN)?;
    let query: boards::PlaceableQuery = decode(query)?;
    db.call(move |connection| boards::placeable(connection, query))
        .await
}

#[tauri::command]
pub async fn create_board_connector(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    connector: serde_json::Value,
) -> Result<Connector> {
    write_command!(window, db, connector: boards::NewConnector, |c, v, now| {
        boards::create_connector(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_board_connector(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Connector> {
    write_command!(window, db, edit: boards::ConnectorEdit, |c, v, now| {
        boards::edit_connector(c, v, now)
    })
}

#[tauri::command]
pub async fn delete_board_connector(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let request: boards::ConnectorDelete = decode(request)?;
    let changes = db
        .call(move |connection| boards::delete_connector(connection, request))
        .await?;
    emit(&window, changes);
    Ok(())
}

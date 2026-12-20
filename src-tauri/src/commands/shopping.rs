//! M6 Agent T (shopping) commands. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::shopping` use
//! case on the database worker and emits `shopping` only after a commit that
//! changed something. A confirmed expense also emits `finance`; an Inbox
//! conversion also emits `capture`. No network work.

use homebase::{
    shopping::{self, CreateResult, ExpenseResult, InboxConversion, Item, Overview},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, changed: bool) {
    if changed {
        emit_changed(window, "shopping");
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
pub async fn get_shopping(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| shopping::overview(connection, now_ms()))
        .await
}

#[tauri::command]
pub async fn create_shopping_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    item: serde_json::Value,
) -> Result<CreateResult> {
    write_command!(window, db, item: shopping::NewItem, |c, v, now| {
        shopping::create_item(c, v, now).map(|result| {
            let created = result.created;
            (result, created)
        })
    })
}

#[tauri::command]
pub async fn edit_shopping_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, edit: shopping::ItemEdit, |c, v, now| {
        shopping::edit_item(c, v, now)
    })
}

#[tauri::command]
pub async fn move_shopping_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, change: shopping::MoveChange, |c, v, now| {
        shopping::move_item(c, v, now)
    })
}

#[tauri::command]
pub async fn reorder_shopping_items(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<Item>> {
    write_command!(window, db, request: shopping::ReorderRequest, |c, v, now| {
        shopping::reorder_items(c, v, now)
    })
}

#[tauri::command]
pub async fn archive_shopping_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, change: shopping::ArchiveChange, |c, v, now| {
        shopping::archive_item(c, v, now)
    })
}

/// Marks purchased (records `shopping.purchased`). Never creates an expense.
#[tauri::command]
pub async fn mark_shopping_purchased(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, request: shopping::PurchaseRequest, |c, v, now| {
        shopping::mark_purchased(c, v, now)
    })
}

/// Needed again or skipped; a confirmed expense stays in Finances.
#[tauri::command]
pub async fn set_shopping_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, change: shopping::StatusChange, |c, v, now| {
        shopping::set_status(c, v, now)
    })
}

/// The user's explicit "Record expense". Retries never add a second expense.
#[tauri::command]
pub async fn confirm_shopping_expense(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    confirmation: serde_json::Value,
) -> Result<ExpenseResult> {
    authorize(window.label(), MAIN)?;
    let confirmation: shopping::ExpenseConfirmation = decode(confirmation)?;
    let result = db
        .call(move |connection| shopping::confirm_expense(connection, confirmation, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "shopping");
        emit_changed(&window, "finance");
    }
    Ok(result)
}

/// Keep, snooze, dismiss or reset a resurfaced wishlist item.
#[tauri::command]
pub async fn set_shopping_rediscovery(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Item> {
    write_command!(window, db, change: shopping::RediscoveryChange, |c, v, now| {
        shopping::set_rediscovery(c, v, now)
    })
}

/// Converts an Inbox capture into a shopping item (idempotent by operation).
#[tauri::command]
pub async fn convert_inbox_to_shopping(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<InboxConversion> {
    authorize(window.label(), MAIN)?;
    let request: shopping::InboxToShopping = decode(request)?;
    let result = db
        .call(move |connection| shopping::convert_inbox_item(connection, request, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "shopping");
        emit_changed(&window, "capture");
    }
    Ok(result)
}

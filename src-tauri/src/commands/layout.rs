//! Layout commands. Owner: Agent C. Every command is main-window only and
//! emits the `layout` scope only after a committed change.

use homebase::{
    layout::{self, Layout, Navigation},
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
        emit_changed(window, "layout");
    }
}

#[tauri::command]
pub async fn get_layout(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Layout> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| layout::active(connection)).await
}

#[tauri::command]
pub async fn save_layout(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    draft: serde_json::Value,
) -> Result<Layout> {
    authorize(window.label(), MAIN)?;
    let draft: layout::LayoutDraft = decode(draft)?;
    let (saved, updated) = db
        .call(move |connection| layout::save(connection, draft, now_ms()))
        .await?;
    changed(&window, updated);
    Ok(saved)
}

#[tauri::command]
pub async fn reset_layout(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    reset: serde_json::Value,
) -> Result<Layout> {
    authorize(window.label(), MAIN)?;
    let reset: layout::LayoutReset = decode(reset)?;
    let saved = db
        .call(move |connection| layout::reset(connection, reset, now_ms()))
        .await?;
    changed(&window, true);
    Ok(saved)
}

#[tauri::command]
pub async fn get_navigation(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Navigation> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| layout::navigation(connection)).await
}

#[tauri::command]
pub async fn save_navigation(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    navigation: serde_json::Value,
) -> Result<Navigation> {
    authorize(window.label(), MAIN)?;
    let navigation: Navigation = decode(navigation)?;
    let (saved, updated) = db
        .call(move |connection| layout::save_navigation(connection, navigation, now_ms()))
        .await?;
    changed(&window, updated);
    Ok(saved)
}

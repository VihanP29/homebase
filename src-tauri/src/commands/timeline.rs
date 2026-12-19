//! M5 activity timeline, manual entry and export commands. Owner: Agent P. Main window only unless noted.

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

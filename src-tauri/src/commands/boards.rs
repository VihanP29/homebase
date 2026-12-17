//! M3 board, placement and connector commands. Owner: Agent I. Main window only unless noted.

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

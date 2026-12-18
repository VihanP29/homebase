//! M4 Free-Time and resurfacing commands. Owner: Agent M. Main window only unless noted.

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

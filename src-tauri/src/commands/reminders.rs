//! recurring tasks, reminders and native notifications commands. Owner: Agent G (M2). Main window only unless noted.

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

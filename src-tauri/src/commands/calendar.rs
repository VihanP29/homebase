//! calendar events, ICS, itinerary widgets commands. Owner: Agent E (M2). Main window only unless noted.

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

//! M6 utility commands for the main window.

use homebase::{utilities as data, Result};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

#[tauri::command]
pub async fn get_utilities(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<data::Overview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| data::overview(connection, now_ms()))
        .await
}

#[tauri::command]
pub async fn get_utility_boards(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<data::BoardShortcut>> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| data::shortcut_boards(connection))
        .await
}

macro_rules! write_command {
    ($name:ident, $operation:ident, $request:ty => $result:ty, $run:expr) => {
        #[tauri::command]
        pub async fn $name(
            window: WebviewWindow,
            db: tauri::State<'_, DatabaseWorker>,
            request: serde_json::Value,
        ) -> Result<$result> {
            authorize(window.label(), MAIN)?;
            let request: $request = decode(request)?;
            let (result, changed) = db.call(move |connection| $run(connection, request, data::$operation)).await?;
            if changed {
                emit_changed(&window, "utilities");
            }
            Ok(result)
        }
    };
    ($name:ident, $operation:ident, $request:ty => $result:ty) => {
        write_command!($name, $operation, $request => $result, with_clock);
    };
    ($name:ident, $operation:ident, $request:ty) => {
        write_command!($name, $operation, $request => bool, change_only);
    };
}

fn with_clock<T, R>(
    connection: &mut rusqlite::Connection,
    request: T,
    operation: fn(&mut rusqlite::Connection, T, i64) -> Result<(R, bool)>,
) -> Result<(R, bool)> {
    operation(connection, request, now_ms())
}

fn change_only<T>(
    connection: &mut rusqlite::Connection,
    request: T,
    operation: fn(&mut rusqlite::Connection, T) -> Result<bool>,
) -> Result<(bool, bool)> {
    operation(connection, request).map(|changed| (changed, changed))
}

write_command!(create_utility_countdown, create_countdown, data::NewCountdown => data::Countdown);
write_command!(edit_utility_countdown, edit_countdown, data::CountdownEdit => data::Countdown);
write_command!(archive_utility_countdown, archive_countdown, data::ArchiveChange => data::Countdown);
write_command!(delete_utility_countdown, delete_countdown, data::Revisioned);

write_command!(create_utility_photo, create_photo, data::NewPhoto => data::Photo);
write_command!(edit_utility_photo, edit_photo, data::PhotoEdit => data::Photo);
write_command!(delete_utility_photo, delete_photo, data::Revisioned);
write_command!(reorder_utility_photos, reorder_photos, data::Reorder);

write_command!(create_utility_link, create_link, data::NewLink => data::QuickLink);
write_command!(edit_utility_link, edit_link, data::LinkEdit => data::QuickLink);
write_command!(delete_utility_link, delete_link, data::Revisioned);
write_command!(reorder_utility_links, reorder_links, data::Reorder);
write_command!(import_utility_links, import_links, data::LinkImport => Vec<data::QuickLink>);

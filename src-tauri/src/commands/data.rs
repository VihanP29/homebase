//! Backup and restore commands. Owner: lead.

use homebase::{
    portable_export::{self, Exported, Preview},
    recovery::{self, BackupInfo},
    AppError, ErrorCode, Result,
};
use serde::Deserialize;
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Every scope, so all windows drop caches built from the replaced profile.
const ALL_SCOPES: [&str; 23] = [
    "settings",
    "tasks",
    "capture",
    "layout",
    "search",
    "schedule",
    "calendar",
    "planner",
    "reminders",
    "projects",
    "boards",
    "resources",
    "learning",
    "explore",
    "recommendations",
    "journal",
    "timeline",
    "reviews",
    "goals",
    "finance",
    "shopping",
    "weather",
    "utilities",
];

#[tauri::command]
pub async fn list_backups(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<BackupInfo>> {
    authorize(window.label(), MAIN)?;
    db.maintain(|root, _| recovery::list_backups(root)).await
}

#[tauri::command]
pub async fn create_backup(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<BackupInfo> {
    authorize(window.label(), MAIN)?;
    db.maintain(|root, active| {
        let (connection, _) = active
            .as_ref()
            .ok_or(AppError::new(ErrorCode::Unavailable))?;
        recovery::create_backup(connection, root)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RestoreRequest {
    id: String,
    /// The Settings dialog sets this only after explicit confirmation.
    confirmed: bool,
}

#[tauri::command]
pub async fn restore_backup(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let request: RestoreRequest = decode(request)?;
    if !request.confirmed {
        return Err(AppError::new(ErrorCode::Permission));
    }
    let result = db
        .maintain(move |_, active| {
            let (connection, profile) =
                active.take().ok_or(AppError::new(ErrorCode::Unavailable))?;
            let restored = recovery::restore_backup(&profile, connection, &request.id);
            // Reopen whatever happened: the restore keeps or rolls back a valid file.
            let reopened = profile.open();
            match reopened {
                Ok(connection) => *active = Some((connection, profile)),
                Err(error) => return restored.and(Err(error)),
            }
            restored
        })
        .await;
    super::weather::settings_changed(&window);
    for scope in ALL_SCOPES {
        emit_changed(&window, scope);
    }
    result
}

/// Shows the backups folder in Finder so the user can copy backups elsewhere.
#[tauri::command]
pub async fn reveal_backups(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let directory = db
        .maintain(|root, _| {
            let directory = root.join("backups");
            std::fs::create_dir_all(&directory)?;
            Ok(directory)
        })
        .await?;
    reveal_directory(&directory).await
}

#[tauri::command]
pub async fn preview_portable_export(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    selection: serde_json::Value,
) -> Result<Preview> {
    authorize(window.label(), MAIN)?;
    let selection = decode(selection)?;
    db.call(move |db| portable_export::preview(db, &selection))
        .await
}

#[tauri::command]
pub async fn write_portable_export(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Exported> {
    authorize(window.label(), MAIN)?;
    let request = decode(request)?;
    db.maintain(move |root, active| {
        let (connection, _) = active
            .as_mut()
            .ok_or(AppError::new(ErrorCode::Unavailable))?;
        portable_export::write(connection, &root.join("exports"), &request, now_ms())
    })
    .await
}

#[tauri::command]
pub async fn reveal_portable_exports(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let directory = db
        .maintain(|root, _| {
            let directory = root.join("exports");
            std::fs::create_dir_all(&directory)?;
            Ok(directory)
        })
        .await?;
    reveal_directory(&directory).await
}

async fn reveal_directory(directory: &std::path::Path) -> Result<()> {
    if !cfg!(target_os = "macos") {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let status = std::process::Command::new("/usr/bin/open")
        .arg(directory)
        .status()
        .map_err(|_| AppError::new(ErrorCode::Unavailable))?;
    if status.success() {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::Unavailable))
    }
}

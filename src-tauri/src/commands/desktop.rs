//! Opt-in macOS menu bar lifecycle. The main window only hides on close once
//! the native item exists, so a refused item cannot strand a hidden app.

use homebase::{
    settings::{self, DesktopSettings, DesktopSettingsUpdate},
    AppError, ErrorCode, Result,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Listener, Manager, WebviewWindow, WindowEvent};
use tokio::sync::oneshot;

use crate::{authorize, decode, emit_changed, DatabaseWorker, MAIN};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopStatus {
    #[serde(flatten)]
    saved: DesktopSettings,
    supported: bool,
    active: bool,
}

#[derive(Deserialize)]
struct Change {
    scope: String,
}

const SUPPORTED: bool = cfg!(target_os = "macos");

pub fn setup(main: &WebviewWindow) {
    let handle = main.app_handle();
    let window = main.clone();
    main.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if !tray_active(window.app_handle()) || window.hide().is_err() {
                window.app_handle().exit(0);
            }
        }
    });

    #[cfg(target_os = "macos")]
    native_menu::setup(handle);

    // Restore already broadcasts settings changes after reopening the
    // database. Queue a fresh read, including when the profile changed.
    let listener = handle.clone();
    handle.listen("homebase://changed", move |event| {
        if serde_json::from_str::<Change>(event.payload())
            .is_ok_and(|change| change.scope == "settings")
        {
            refresh(listener.clone());
        }
    });
    refresh(handle.clone());
}

fn refresh(app: AppHandle) {
    if SUPPORTED {
        tauri::async_runtime::spawn(async move {
            let _ = read_status(&app, &app.state::<DatabaseWorker>()).await;
        });
    }
}

pub fn run(app: &AppHandle, event: &tauri::RunEvent) {
    #[cfg(target_os = "macos")]
    if matches!(event, tauri::RunEvent::Reopen { .. }) {
        show_main(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}

#[cfg(target_os = "macos")]
fn show_main(app: &AppHandle) {
    if let Some(main) = app.get_webview_window(MAIN[0]) {
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
}

fn tray_active(app: &AppHandle) -> bool {
    #[cfg(target_os = "macos")]
    return native_menu::active(app);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        false
    }
}

/// Enqueue on the UI thread from inside the serialized database job. This
/// preserves the order of reads and writes without blocking the worker on
/// AppKit or blocking app shutdown.
fn enqueue(app: &AppHandle, saved: DesktopSettings) -> oneshot::Receiver<bool> {
    let (send, receive) = oneshot::channel();
    let ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        let active = native_menu::apply(&ui, saved.keep_running_in_menu_bar);
        #[cfg(not(target_os = "macos"))]
        let active = {
            let _ = (ui, saved);
            false
        };
        let _ = send.send(active);
    });
    receive
}

async fn read_status(app: &AppHandle, db: &DatabaseWorker) -> Result<DesktopStatus> {
    let app = app.clone();
    let (saved, active) = db
        .call(move |connection| {
            let saved = settings::read_desktop(connection)?;
            Ok((saved, enqueue(&app, saved)))
        })
        .await?;
    Ok(DesktopStatus {
        saved,
        supported: SUPPORTED,
        active: active.await.unwrap_or(false),
    })
}

#[tauri::command]
pub async fn get_desktop_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<DesktopStatus> {
    authorize(window.label(), MAIN)?;
    read_status(window.app_handle(), &db).await
}

#[tauri::command]
pub async fn update_desktop_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<DesktopStatus> {
    authorize(window.label(), MAIN)?;
    let update: DesktopSettingsUpdate = decode(update)?;
    if !SUPPORTED {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let app = window.app_handle().clone();
    let (saved, changed, active) = db
        .call(move |connection| {
            let (saved, changed) = settings::update_desktop(connection, update)?;
            Ok((saved, changed, enqueue(&app, saved)))
        })
        .await?;
    let active = active.await.unwrap_or(false);
    if changed {
        emit_changed(&window, "settings");
    }
    Ok(DesktopStatus {
        saved,
        active,
        supported: true,
    })
}

#[cfg(target_os = "macos")]
mod native_menu {
    use tauri::{
        image::Image,
        menu::{Menu, MenuItem, PredefinedMenuItem},
        tray::TrayIconBuilder,
    };

    use super::*;

    const ITEM: &str = "app.homebase.menu-bar";
    const OPEN: &str = "homebase-menu-bar-open";
    const CAPTURE: &str = "homebase-menu-bar-capture";
    const QUIT: &str = "homebase-menu-bar-quit";

    pub fn setup(app: &AppHandle) {
        app.on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => show_main(app),
            CAPTURE => {
                let _ = crate::commands::capture::show_capture(app, None);
            }
            QUIT => app.exit(0),
            _ => {}
        });
    }

    pub fn active(app: &AppHandle) -> bool {
        app.tray_by_id(ITEM).is_some()
    }

    pub fn apply(app: &AppHandle, enabled: bool) -> bool {
        if !enabled {
            if app.remove_tray_by_id(ITEM).is_some()
                && app
                    .get_webview_window(MAIN[0])
                    .is_some_and(|main| main.is_visible().is_ok_and(|visible| !visible))
            {
                show_main(app);
            }
            return false;
        }
        active(app) || install(app).is_ok()
    }

    fn install(app: &AppHandle) -> tauri::Result<()> {
        let open = MenuItem::with_id(app, OPEN, "Open Homebase", true, None::<&str>)?;
        let capture = MenuItem::with_id(app, CAPTURE, "Quick Capture", true, None::<&str>)?;
        let divider = PredefinedMenuItem::separator(app)?;
        let quit = MenuItem::with_id(app, QUIT, "Quit Homebase", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&open, &capture, &divider, &quit])?;
        TrayIconBuilder::with_id(ITEM)
            .menu(&menu)
            .icon_templated(icon())
            .tooltip("Homebase")
            .autosave_name(ITEM)
            .build(app)?;
        Ok(())
    }

    /// Template alpha mask so the menu bar chooses the appearance.
    fn icon() -> Image<'static> {
        const HOUSE: [&str; 16] = [
            "................",
            ".......##.......",
            "......####......",
            ".....##..##.....",
            "....##....##....",
            "...##......##...",
            "..##........##..",
            ".###........###.",
            "...#........#...",
            "...#..####..#...",
            "...#..#..#..#...",
            "...#..#..#..#...",
            "...#..#..#..#...",
            "...####..####...",
            "...####..####...",
            "................",
        ];
        let rgba = HOUSE
            .iter()
            .flat_map(|row| {
                row.bytes()
                    .flat_map(|mark| [0, 0, 0, if mark == b'#' { 255 } else { 0 }])
            })
            .collect();
        Image::new_owned(rgba, 16, 16)
    }
}

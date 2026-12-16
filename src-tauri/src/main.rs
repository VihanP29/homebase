#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    path::PathBuf,
    sync::{
        mpsc::{self, SyncSender, TrySendError},
        Mutex,
    },
    thread::{self, JoinHandle},
};

use homebase::{
    db::Profile,
    settings::{self, Settings, SettingsUpdate},
    tasks::{self, Overview, Task},
    AppError, ErrorCode, Result,
};
use rusqlite::Connection;
use serde::Serialize;
use tauri::{webview::NewWindowResponse, Emitter, Manager, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;

type Job = Box<dyn FnOnce(Result<&mut Connection>) + Send>;

struct DatabaseWorker {
    sender: Mutex<Option<SyncSender<Job>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl DatabaseWorker {
    fn start(root: PathBuf) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Job>(8);
        let thread = thread::Builder::new()
            .name("homebase-sqlite".into())
            .spawn(move || {
                let mut active = None;
                for job in receiver {
                    if let Some((db, _)) = &mut active {
                        job(Ok(db));
                        continue;
                    }
                    match Profile::lock(&root).and_then(|profile| {
                        let connection = profile.open()?;
                        Ok((connection, profile))
                    }) {
                        Ok(opened) => {
                            let (db, _) = active.insert(opened);
                            job(Ok(db));
                        }
                        Err(error) => job(Err(error)),
                    }
                }
            })?;
        Ok(Self {
            sender: Mutex::new(Some(sender)),
            thread: Mutex::new(Some(thread)),
        })
    }

    async fn call<T: Send + 'static>(
        &self,
        query: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (send, receive) = oneshot::channel();
        {
            let sender = self
                .sender
                .lock()
                .map_err(|_| AppError::new(ErrorCode::Unexpected))?;
            sender
                .as_ref()
                .ok_or(AppError::new(ErrorCode::Unavailable))?
                .try_send(Box::new(move |connection| {
                    let _ = send.send(connection.and_then(query));
                }))
                .map_err(|error| match error {
                    TrySendError::Full(_) => AppError::busy(),
                    TrySendError::Disconnected(_) => AppError::new(ErrorCode::Unavailable),
                })?;
        }
        receive
            .await
            .map_err(|_| AppError::new(ErrorCode::Unavailable))?
    }

    fn shutdown(&self) {
        if let Ok(mut sender) = self.sender.lock() {
            drop(sender.take());
        }
        if let Ok(mut thread) = self.thread.lock() {
            if let Some(thread) = thread.take() {
                let _ = thread.join();
            }
        }
    }
}

fn authorize(label: &str) -> Result<()> {
    if label == "main" {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::Permission))
    }
}

#[derive(Clone, Serialize)]
struct Changed {
    scope: &'static str,
}

#[tauri::command]
async fn get_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Settings> {
    authorize(window.label())?;
    db.call(|connection| settings::read(connection)).await
}

#[tauri::command]
async fn update_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<Settings> {
    authorize(window.label())?;
    let update: SettingsUpdate =
        serde_json::from_value(update).map_err(|_| AppError::validation("update"))?;
    let (settings, changed) = db
        .call(move |connection| settings::update(connection, update))
        .await?;
    if changed {
        // Commit already succeeded. Absence of a listener is reconciled by a
        // fresh read on focus. Returning a write error would invite a retry.
        let _ = window.emit_to("main", "homebase://changed", Changed { scope: "settings" });
    }
    Ok(settings)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| AppError::validation("request"))
}

fn tasks_changed(window: &WebviewWindow, changed: bool) {
    if changed {
        // Committed already; a missed event is reconciled by focus refresh.
        let _ = window.emit_to("main", "homebase://changed", Changed { scope: "tasks" });
    }
}

#[tauri::command]
async fn get_tasks(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Overview> {
    authorize(window.label())?;
    db.call(|connection| tasks::overview(connection)).await
}

#[tauri::command]
async fn create_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task: serde_json::Value,
) -> Result<Task> {
    authorize(window.label())?;
    let task: tasks::NewTask = decode(task)?;
    let (task, changed) = db
        .call(move |connection| tasks::create(connection, task, now_ms()))
        .await?;
    tasks_changed(&window, changed);
    Ok(task)
}

#[tauri::command]
async fn edit_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Task> {
    authorize(window.label())?;
    let edit: tasks::TaskEdit = decode(edit)?;
    let (task, changed) = db
        .call(move |connection| tasks::edit(connection, edit, now_ms()))
        .await?;
    tasks_changed(&window, changed);
    Ok(task)
}

#[tauri::command]
async fn set_task_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Task> {
    authorize(window.label())?;
    let change: tasks::StatusChange = decode(change)?;
    let (task, changed) = db
        .call(move |connection| tasks::set_status(connection, change, now_ms()))
        .await?;
    tasks_changed(&window, changed);
    Ok(task)
}

#[tauri::command]
async fn archive_task(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    archive: serde_json::Value,
) -> Result<()> {
    authorize(window.label())?;
    let archive: tasks::Archive = decode(archive)?;
    db.call(move |connection| tasks::archive(connection, archive, now_ms()))
        .await?;
    tasks_changed(&window, true);
    Ok(())
}

fn main() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let root = if cfg!(feature = "custom-protocol") {
                app.path().app_data_dir()?
            } else {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.homebase-dev")
            };
            app.manage(DatabaseWorker::start(root)?);
            let main = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main" && !window.create)
                .ok_or("missing manually created main window configuration")?;
            WebviewWindowBuilder::from_config(app, main)?
                .on_navigation(|url| {
                    let local = url.scheme() == "tauri"
                        && url.host_str() == Some("localhost")
                        && url.port().is_none();
                    let dev = !cfg!(feature = "custom-protocol")
                        && url.scheme() == "http"
                        && url.host_str() == Some("127.0.0.1")
                        && url.port() == Some(1420);
                    (local || dev) && url.username().is_empty() && url.password().is_none()
                })
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            get_tasks,
            create_task,
            edit_task,
            set_task_status,
            archive_task
        ])
        .build(tauri::generate_context!())
        .expect("start Homebase");
    app.run(|handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            handle.state::<DatabaseWorker>().shutdown();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_main_window_can_access_settings() {
        assert!(authorize("main").is_ok());
        assert_eq!(authorize("other").unwrap_err().code, ErrorCode::Permission);
    }
}

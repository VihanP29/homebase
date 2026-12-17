//! Recurring tasks, reminders and native notifications commands. Owner:
//! Agent G (M2). Main window only.
//!
//! Emits `reminders` after a committed reminder change and `tasks` when a
//! series change created or changed task rows.
//!
//! The scheduler thread started in `setup` runs one pass at launch (which
//! reconciles reminders that came due while Homebase was closed), then sleeps
//! until the next due reminder, at most a minute, and wakes early when a
//! command changes reminders. Reminders fire only while Homebase is running:
//! there is no background agent or login item, and nothing is handed to the
//! OS notification scheduler, so a reminder due after quit is reported as
//! missed at the next launch. Recurring series are materialized at launch
//! and every `MATERIALIZE_EVERY_MS` on the same thread.

use std::{
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::Duration,
};

use homebase::{
    recurrence::{self, SeriesResult, TaskRecurrence},
    reminders::{self, Preferences, Reminder, ReminderResult},
    AppError, ErrorCode, Result,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use tauri_plugin_notification::NotificationExt;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

const MATERIALIZE_EVERY_MS: i64 = 15 * 60_000;
/// Wait after a failed pass (for example a busy database) before retrying.
const RETRY_MS: u64 = 5_000;

/// Wakes the scheduler thread after a reminder change.
#[derive(Default)]
pub struct Scheduler {
    wake: Mutex<Option<Sender<()>>>,
}

impl Scheduler {
    fn wake(&self) {
        if let Ok(sender) = self.wake.lock() {
            if let Some(sender) = sender.as_ref() {
                let _ = sender.send(());
            }
        }
    }
}

/// Startup hook called from `main` after the main window is built.
pub fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (sender, receiver) = mpsc::channel();
    app.manage(Scheduler {
        wake: Mutex::new(Some(sender)),
    });
    let handle = app.handle().clone();
    thread::Builder::new()
        .name("homebase-reminders".into())
        .spawn(move || run(&handle, &receiver))?;
    Ok(())
}

fn run<R: Runtime>(app: &AppHandle<R>, wake: &mpsc::Receiver<()>) {
    let mut last_materialized: Option<i64> = None;
    loop {
        let now = now_ms();
        if last_materialized.is_none_or(|at| now - at >= MATERIALIZE_EVERY_MS) {
            let db = app.state::<DatabaseWorker>();
            match tauri::async_runtime::block_on(
                db.call(move |connection| recurrence::materialize_all(connection, now)),
            ) {
                Ok(created) => {
                    last_materialized = Some(now);
                    if created > 0 {
                        emit_changed(app, "tasks");
                    }
                }
                Err(_) => last_materialized = None,
            }
        }
        let wait = match pass(app, now) {
            Ok(next_due) => reminders::next_wake(next_due, now_ms()),
            Err(_) => RETRY_MS,
        };
        match wake.recv_timeout(Duration::from_millis(wait)) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// One scheduler pass: commit state changes, then notify, then emit.
fn pass<R: Runtime>(app: &AppHandle<R>, now: i64) -> Result<Option<i64>> {
    let db = app.state::<DatabaseWorker>();
    let tick = tauri::async_runtime::block_on(
        db.call(move |connection| reminders::tick(connection, now)),
    )?;
    let notices = reminders::notices(&tick.delivered, &tick.missed, tick.notifications_enabled);
    let mut failed = false;
    for notice in notices {
        failed |= app
            .notification()
            .builder()
            .title(notice.title)
            .body(notice.body)
            .show()
            .is_err();
    }
    if failed && tick.notifications_enabled {
        // Record the failure in the log; the reminders stay delivered and
        // visible in Homebase.
        let keys: Vec<(String, i64)> = tick
            .delivered
            .iter()
            .map(|fired| (fired.reminder.id.clone(), fired.due_at))
            .collect();
        let _ = tauri::async_runtime::block_on(db.call(move |connection| {
            for (id, due_at) in keys {
                reminders::record_failure(connection, &id, due_at)?;
            }
            Ok(())
        }));
    }
    if tick.changed() {
        emit_changed(app, "reminders");
    }
    Ok(tick.next_due)
}

fn changed(window: &WebviewWindow, result: &ReminderResult) {
    if result.changed {
        window.state::<Scheduler>().wake();
        emit_changed(window, "reminders");
    }
}

fn series_changed(window: &WebviewWindow, result: &SeriesResult) {
    if result.changed {
        emit_changed(window, "reminders");
    }
    if result.tasks_changed {
        emit_changed(window, "tasks");
    }
}

// ---- Reminders ----

#[tauri::command]
pub async fn get_reminders(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<Reminder>> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| reminders::list(connection)).await
}

#[tauri::command]
pub async fn get_task_reminders(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task_id: String,
) -> Result<Vec<Reminder>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| reminders::for_task(connection, &task_id))
        .await
}

#[tauri::command]
pub async fn create_reminder(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    reminder: serde_json::Value,
) -> Result<ReminderResult> {
    authorize(window.label(), MAIN)?;
    let reminder: reminders::NewReminder = decode(reminder)?;
    let result = db
        .call(move |connection| reminders::create(connection, reminder, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn edit_reminder(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<ReminderResult> {
    authorize(window.label(), MAIN)?;
    let edit: reminders::ReminderEdit = decode(edit)?;
    let result = db
        .call(move |connection| reminders::edit(connection, edit, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn snooze_reminder(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<ReminderResult> {
    authorize(window.label(), MAIN)?;
    let change: reminders::Snooze = decode(change)?;
    let result = db
        .call(move |connection| reminders::snooze(connection, change, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn dismiss_reminder(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<ReminderResult> {
    authorize(window.label(), MAIN)?;
    let change: reminders::Dismiss = decode(change)?;
    let result = db
        .call(move |connection| reminders::dismiss(connection, change, now_ms()))
        .await?;
    changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn acknowledge_missed_reminders(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<usize> {
    authorize(window.label(), MAIN)?;
    let count = db
        .call(|connection| reminders::acknowledge_missed(connection, now_ms()))
        .await?;
    if count > 0 {
        emit_changed(&window, "reminders");
    }
    Ok(count)
}

#[tauri::command]
pub async fn delete_reminder(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let removed = db
        .call(move |connection| reminders::delete(connection, &id))
        .await?;
    if removed {
        window.state::<Scheduler>().wake();
        emit_changed(&window, "reminders");
    }
    Ok(removed)
}

#[tauri::command]
pub async fn get_notification_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Preferences> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| reminders::preferences(connection))
        .await
}

#[tauri::command]
pub async fn update_notification_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<Preferences> {
    authorize(window.label(), MAIN)?;
    let update: reminders::PreferencesUpdate = decode(update)?;
    let (saved, changed) = db
        .call(move |connection| reminders::update_preferences(connection, update))
        .await?;
    if changed {
        emit_changed(&window, "reminders");
    }
    Ok(saved)
}

/// Shows a sample native notification so the user can check macOS settings.
#[tauri::command]
pub async fn send_test_notification(window: WebviewWindow) -> Result<()> {
    authorize(window.label(), MAIN)?;
    window
        .app_handle()
        .notification()
        .builder()
        .title("Homebase test notification")
        .body("Reminders will look like this while Homebase is running.")
        .show()
        .map_err(|_| AppError::new(ErrorCode::Unavailable))
}

// ---- Recurring tasks ----

#[tauri::command]
pub async fn get_task_recurrence(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task_id: String,
) -> Result<Option<TaskRecurrence>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| recurrence::for_task(connection, &task_id))
        .await
}

#[tauri::command]
pub async fn create_task_series(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    series: serde_json::Value,
) -> Result<SeriesResult> {
    authorize(window.label(), MAIN)?;
    let series: recurrence::NewSeries = decode(series)?;
    let result = db
        .call(move |connection| recurrence::create(connection, series, now_ms()))
        .await?;
    series_changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn edit_task_series(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<SeriesResult> {
    authorize(window.label(), MAIN)?;
    let edit: recurrence::SeriesEdit = decode(edit)?;
    let result = db
        .call(move |connection| recurrence::edit(connection, edit, now_ms()))
        .await?;
    series_changed(&window, &result);
    Ok(result)
}

#[tauri::command]
pub async fn set_task_series_state(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<SeriesResult> {
    authorize(window.label(), MAIN)?;
    let change: recurrence::SeriesStateChange = decode(change)?;
    let result = db
        .call(move |connection| recurrence::set_state(connection, change, now_ms()))
        .await?;
    series_changed(&window, &result);
    Ok(result)
}

/// "This occurrence only": series edits leave the task alone from now on.
#[tauri::command]
pub async fn detach_task_occurrence(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task_id: String,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let changed = db
        .call(move |connection| recurrence::detach(connection, &task_id, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "reminders");
    }
    Ok(changed)
}

#[tauri::command]
pub async fn skip_task_occurrence(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    task_id: String,
) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let changed = db
        .call(move |connection| recurrence::skip(connection, &task_id, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "reminders");
        emit_changed(&window, "tasks");
    }
    Ok(changed)
}

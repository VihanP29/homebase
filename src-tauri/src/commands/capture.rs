//! Capture commands. Owner: Agent B.
//!
//! Inbox, notes, attachments, the Quick Capture window and its global
//! shortcut. Capture-window commands accept `MAIN_AND_CAPTURE`; the rest are
//! main-window only. Global capture works only while Homebase is running.

use std::sync::Mutex;

use homebase::{
    capture::{
        self, attachments, convert, inbox, notes,
        shortcut::{self, ShortcutSetting},
        Attachment, CaptureResult, ConvertResult, InboxItem, InboxOverview, Note, Target,
    },
    AppError, ErrorCode, Result,
};
use serde::{Deserialize, Serialize};
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{
    authorize, decode, emit_changed, now_ms, secured, DatabaseWorker, MAIN, MAIN_AND_CAPTURE,
};

pub const CAPTURE_WINDOW: &str = "capture";
/// Sent to the capture window each time it is shown (optional prefill).
const OPENED_EVENT: &str = "homebase://capture-opened";
const MAX_PREFILL_CHARS: usize = inbox::MAX_TEXT_CHARS;

/// The accelerator currently registered with the OS, if any.
#[derive(Default)]
struct ShortcutRuntime {
    active: Mutex<Option<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutStatus {
    pub enabled: bool,
    pub accelerator: String,
    pub revision: i64,
    /// The accelerator that currently opens Quick Capture, if any. It differs
    /// from `accelerator` when the OS refused registration at startup.
    pub active: Option<String>,
}

#[derive(Clone, Serialize)]
struct Opened {
    text: Option<String>,
}

/// Startup hook called from `main` after the main window is built.
pub fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    app.handle()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())?;
    app.manage(ShortcutRuntime::default());
    let window = secured(WebviewWindowBuilder::new(
        app,
        CAPTURE_WINDOW,
        WebviewUrl::App("index.html?window=capture".into()),
    ))
    .title("Quick Capture")
    .inner_size(560.0, 280.0)
    .min_inner_size(420.0, 240.0)
    .resizable(true)
    .maximizable(false)
    .minimizable(false)
    .always_on_top(true)
    .visible(false)
    .center()
    .build()?;
    let hide = window.clone();
    window.on_window_event(move |event| {
        // Closing hides the window so the next shortcut press is instant.
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hide.hide();
        }
    });
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        let db = handle.state::<DatabaseWorker>();
        if let Ok(setting) = db.call(|connection| shortcut::read(connection)).await {
            let app = handle.clone();
            // Failure is reported through `get_capture_shortcut` (active is null).
            let _ = tauri::async_runtime::spawn_blocking(move || apply(&app, &setting)).await;
        }
        let _ = db
            .call(|connection| {
                attachments::cleanup_orphans(connection, now_ms(), attachments::ORPHAN_SAFETY_MS)
            })
            .await;
    });
    Ok(())
}

fn unavailable<E>(_: E) -> AppError {
    AppError::new(ErrorCode::Unavailable)
}

pub(crate) fn show_capture<R: Runtime>(app: &AppHandle<R>, text: Option<String>) -> Result<()> {
    let window = app
        .get_webview_window(CAPTURE_WINDOW)
        .ok_or(AppError::new(ErrorCode::Unavailable))?;
    window.show().map_err(unavailable)?;
    let _ = window.unminimize();
    window.set_focus().map_err(unavailable)?;
    let _ = window.emit_to(CAPTURE_WINDOW, OPENED_EVENT, Opened { text });
    Ok(())
}

/// Brings the OS registration in line with `desired`. A new accelerator is
/// registered before the old one is released, so a refused change keeps the
/// previous working shortcut.
fn apply<R: Runtime>(app: &AppHandle<R>, desired: &ShortcutSetting) -> Result<()> {
    let runtime = app.state::<ShortcutRuntime>();
    let mut active = runtime
        .active
        .lock()
        .map_err(|_| AppError::new(ErrorCode::Unexpected))?;
    let target = desired.enabled.then(|| desired.accelerator.clone());
    if *active == target {
        return Ok(());
    }
    let shortcuts = app.global_shortcut();
    if let Some(accelerator) = &target {
        shortcuts
            .on_shortcut(accelerator.as_str(), |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    let _ = show_capture(app, None);
                }
            })
            .map_err(|_| AppError {
                field: Some("accelerator"),
                ..AppError::new(ErrorCode::Conflict)
            })?;
    }
    if let Some(previous) = active.take() {
        let _ = shortcuts.unregister(previous.as_str());
    }
    *active = target;
    Ok(())
}

fn status<R: Runtime>(app: &AppHandle<R>, setting: ShortcutSetting) -> ShortcutStatus {
    let active = app
        .state::<ShortcutRuntime>()
        .active
        .lock()
        .ok()
        .and_then(|active| active.clone());
    ShortcutStatus {
        enabled: setting.enabled,
        accelerator: setting.accelerator,
        revision: setting.revision,
        active,
    }
}

async fn apply_blocking(app: &AppHandle, setting: ShortcutSetting) -> Result<()> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || apply(&app, &setting))
        .await
        .map_err(|_| AppError::new(ErrorCode::Unexpected))?
}

#[tauri::command]
pub async fn get_capture_shortcut(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<ShortcutStatus> {
    authorize(window.label(), MAIN)?;
    let setting = db.call(|connection| shortcut::read(connection)).await?;
    Ok(status(window.app_handle(), setting))
}

/// Registers the requested shortcut with the OS first and saves it only if
/// registration succeeded. A refused accelerator returns `conflict` with
/// field `accelerator` and the previous shortcut keeps working.
#[tauri::command]
pub async fn update_capture_shortcut(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<ShortcutStatus> {
    authorize(window.label(), MAIN)?;
    let update: shortcut::ShortcutUpdate = decode(update)?;
    let check = update.clone();
    let (previous, next) = db
        .call(move |connection| {
            Ok((
                shortcut::read(connection)?,
                shortcut::validate(connection, &check)?,
            ))
        })
        .await?;
    let app = window.app_handle().clone();
    apply_blocking(&app, next).await?;
    match db
        .call(move |connection| shortcut::save(connection, update, now_ms()))
        .await
    {
        Ok((saved, changed)) => {
            if changed {
                emit_changed(&window, "capture");
            }
            Ok(status(&app, saved))
        }
        Err(error) => {
            // Keep the OS registration consistent with the saved preference.
            let _ = apply_blocking(&app, previous).await;
            Err(error)
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenCapture {
    #[serde(default)]
    text: Option<String>,
}

/// Opens Quick Capture from the main window (command palette, buttons).
#[tauri::command]
pub async fn show_capture_window(window: WebviewWindow, request: serde_json::Value) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let request: OpenCapture = decode(request)?;
    let text = request
        .text
        .filter(|text| !text.trim().is_empty())
        .map(|text| capture_prefill(&text))
        .transpose()?;
    show_capture(window.app_handle(), text)
}

fn capture_prefill(text: &str) -> Result<String> {
    if text.chars().count() > MAX_PREFILL_CHARS {
        return Err(AppError::validation("text"));
    }
    Ok(text.to_owned())
}

/// Hides the Quick Capture window (Esc, or after a successful save).
#[tauri::command]
pub async fn hide_capture_window(window: WebviewWindow) -> Result<()> {
    authorize(window.label(), MAIN_AND_CAPTURE)?;
    if let Some(capture) = window.app_handle().get_webview_window(CAPTURE_WINDOW) {
        capture.hide().map_err(unavailable)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_inbox(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<InboxOverview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| inbox::overview(connection)).await
}

#[tauri::command]
pub async fn get_capture_destinations(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<capture::Destinations> {
    authorize(window.label(), MAIN_AND_CAPTURE)?;
    db.call(|connection| capture::destinations(connection))
        .await
}

#[tauri::command]
pub async fn capture_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    capture: serde_json::Value,
) -> Result<CaptureResult> {
    authorize(window.label(), MAIN_AND_CAPTURE)?;
    let capture: inbox::NewCapture = decode(capture)?;
    let result = db
        .call(move |connection| inbox::capture(connection, capture, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "capture");
        let task = result
            .item
            .conversion
            .as_ref()
            .is_some_and(|conversion| conversion.target_type == Target::Task);
        if task {
            emit_changed(&window, "tasks");
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn convert_inbox_items(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<ConvertResult> {
    authorize(window.label(), MAIN)?;
    let request: convert::ConvertRequest = decode(request)?;
    let target = request.target;
    let result = db
        .call(move |connection| convert::convert(connection, request, now_ms()))
        .await?;
    if result.created {
        emit_changed(&window, "capture");
        if target == Target::Task {
            emit_changed(&window, "tasks");
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn archive_inbox_items(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<InboxItem>> {
    authorize(window.label(), MAIN_AND_CAPTURE)?;
    let request: inbox::ArchiveRequest = decode(request)?;
    let (items, changed) = db
        .call(move |connection| inbox::set_archived(connection, request, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "capture");
    }
    Ok(items)
}

#[tauri::command]
pub async fn tag_inbox_items(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<InboxItem>> {
    authorize(window.label(), MAIN)?;
    let request: inbox::TagRequest = decode(request)?;
    let (items, changed) = db
        .call(move |connection| inbox::tag(connection, request, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "capture");
    }
    Ok(items)
}

#[tauri::command]
pub async fn set_inbox_item_privacy(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<InboxItem> {
    authorize(window.label(), MAIN)?;
    let change: inbox::PrivacyChange = decode(change)?;
    let (item, changed) = db
        .call(move |connection| inbox::set_privacy(connection, change, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "capture");
    }
    Ok(item)
}

fn header(request: &Request<'_>, name: &str) -> Result<String> {
    let value = request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .ok_or(AppError::validation("headers"))?;
    percent_decode(value).ok_or(AppError::validation("headers"))
}

/// Decodes `encodeURIComponent` output. Invalid escapes or UTF-8 are rejected.
pub(super) fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Stores a file the user explicitly pasted, dropped or picked. The body is
/// the raw bytes; `x-homebase-id` (client UUID) and `x-homebase-name`
/// (percent-encoded display name) travel as headers. Paths are never accepted.
#[tauri::command]
pub async fn upload_attachment(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: Request<'_>,
) -> Result<Attachment> {
    authorize(window.label(), MAIN_AND_CAPTURE)?;
    let InvokeBody::Raw(body) = request.body() else {
        return Err(AppError::validation("file"));
    };
    if body.is_empty() || body.len() > attachments::MAX_ATTACHMENT_BYTES {
        return Err(AppError::validation("file"));
    }
    let id = header(&request, "x-homebase-id")?;
    let name = header(&request, "x-homebase-name")?;
    let bytes = body.clone();
    let (attachment, _) = db
        .call(move |connection| attachments::store(connection, &id, &name, &bytes, now_ms()))
        .await?;
    Ok(attachment)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentRef {
    id: String,
}

/// Returns a managed file's bytes for a blob URL preview. The client uses the
/// sniffed MIME type from the attachment record.
#[tauri::command]
pub async fn read_attachment(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Response> {
    authorize(window.label(), MAIN)?;
    let request: AttachmentRef = decode(request)?;
    let (_, bytes) = db
        .call(move |connection| attachments::read(connection, &request.id))
        .await?;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub async fn get_notes(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<Note>> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| notes::list(connection)).await
}

fn note_changed(window: &WebviewWindow, (note, changed): (Note, bool)) -> Note {
    if changed {
        emit_changed(window, "capture");
    }
    note
}

#[tauri::command]
pub async fn create_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    note: serde_json::Value,
) -> Result<Note> {
    authorize(window.label(), MAIN)?;
    let note: notes::NewNote = decode(note)?;
    let result = db
        .call(move |connection| notes::create(connection, note, now_ms()))
        .await?;
    Ok(note_changed(&window, result))
}

#[tauri::command]
pub async fn edit_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Note> {
    authorize(window.label(), MAIN)?;
    let edit: notes::NoteEdit = decode(edit)?;
    let result = db
        .call(move |connection| notes::edit(connection, edit, now_ms()))
        .await?;
    Ok(note_changed(&window, result))
}

#[tauri::command]
pub async fn archive_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Note> {
    authorize(window.label(), MAIN)?;
    let change: notes::NoteArchive = decode(change)?;
    let result = db
        .call(move |connection| notes::set_archived(connection, change, now_ms()))
        .await?;
    Ok(note_changed(&window, result))
}

#[tauri::command]
pub async fn attach_note_file(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    attach: serde_json::Value,
) -> Result<Note> {
    authorize(window.label(), MAIN)?;
    let attach: notes::NoteAttach = decode(attach)?;
    let result = db
        .call(move |connection| notes::attach(connection, attach, now_ms()))
        .await?;
    Ok(note_changed(&window, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_percent_encoded_headers() {
        assert_eq!(
            percent_decode("caf%C3%A9%20menu.png").as_deref(),
            Some("café menu.png")
        );
        assert_eq!(
            percent_decode("..%2F..%2Fetc").as_deref(),
            Some("../../etc")
        );
        assert!(percent_decode("%ZZ").is_none());
        assert!(percent_decode("%C3").is_none());
        assert!(percent_decode("%4").is_none());
        assert!(capture_prefill(&"x".repeat(MAX_PREFILL_CHARS + 1)).is_err());
    }
}

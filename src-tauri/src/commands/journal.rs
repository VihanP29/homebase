//! M5 journal entry, template and link commands. Owner: Agent O. Main window only.
//!
//! Each command decodes a typed request, runs one `homebase::journal` use
//! case on the database worker and emits `journal` only after a commit that
//! changed something. Entry writes also emit `search` (022's index holds a
//! date title per entry). No network work.

use homebase::{
    journal::{
        self, CreateResult, DayActivity, DeleteResult, Entry, LinkTarget, Month, SearchHit, Status,
        Template,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn entries_changed(window: &WebviewWindow) {
    emit_changed(window, "journal");
    emit_changed(window, "search");
}

/// Decodes `value`, runs `run` with the clock and emits after a change.
macro_rules! write_command {
    ($window:ident, $db:ident, $value:ident : $ty:ty, $emit:expr, |$c:ident, $v:ident, $now:ident| $body:expr) => {{
        authorize($window.label(), MAIN)?;
        let $v: $ty = decode($value)?;
        let (result, did_change) = $db
            .call(move |$c| {
                let $now = now_ms();
                $body
            })
            .await?;
        if did_change {
            $emit(&$window);
        }
        Ok(result)
    }};
}

macro_rules! read_command {
    ($window:ident, $db:ident, $value:ident : $ty:ty, |$c:ident, $v:ident| $body:expr) => {{
        authorize($window.label(), MAIN)?;
        let $v: $ty = decode($value)?;
        $db.call(move |$c| $body).await
    }};
}

fn templates_changed(window: &WebviewWindow) {
    emit_changed(window, "journal");
}

#[tauri::command]
pub async fn get_journal_month(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Month> {
    read_command!(window, db, request: journal::MonthQuery, |c, v| journal::month(c, &v))
}

#[tauri::command]
pub async fn get_journal_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Entry> {
    read_command!(window, db, request: journal::EntryId, |c, v| journal::require(c, &v.id))
}

/// The Home widget's data: counts and dates only.
#[tauri::command]
pub async fn get_journal_status(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Status> {
    read_command!(window, db, request: journal::StatusQuery, |c, v| journal::status(c, &v))
}

/// In-page private search (never the global index).
#[tauri::command]
pub async fn search_journal(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<SearchHit>> {
    read_command!(window, db, request: journal::SearchQuery, |c, v| journal::search(c, &v))
}

/// An optional activity summary of a day, for the user to insert.
#[tauri::command]
pub async fn get_journal_day_activity(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<DayActivity> {
    read_command!(window, db, request: journal::DayActivityQuery, |c, v| {
        journal::day_activity(c, &v)
    })
}

#[tauri::command]
pub async fn get_journal_link_targets(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<LinkTarget>> {
    read_command!(window, db, request: journal::LinkTargetQuery, |c, v| {
        journal::link_targets(c, &v)
    })
}

#[tauri::command]
pub async fn get_journal_templates(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Vec<Template>> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| journal::list_templates(connection))
        .await
}

#[tauri::command]
pub async fn create_journal_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    entry: serde_json::Value,
) -> Result<CreateResult> {
    write_command!(window, db, entry: journal::NewEntry, entries_changed, |c, v, now| {
        journal::create(c, v, now).map(|result| {
            let created = result.created;
            (result, created)
        })
    })
}

#[tauri::command]
pub async fn edit_journal_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Entry> {
    write_command!(window, db, edit: journal::EntryEdit, entries_changed, |c, v, now| {
        journal::edit(c, v, now)
    })
}

#[tauri::command]
pub async fn archive_journal_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Entry> {
    write_command!(window, db, change: journal::ArchiveChange, entries_changed, |c, v, now| {
        journal::set_archived(c, v, now)
    })
}

/// Permanent delete (`confirmed` must be true). A weekly review that pointed
/// at the entry loses only that pointer, so `reviews` refreshes too.
#[tauri::command]
pub async fn delete_journal_entry(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<DeleteResult> {
    write_command!(window, db, request: journal::DeleteRequest, |window: &WebviewWindow| {
        entries_changed(window);
        emit_changed(window, "reviews");
    }, |c, v, _now| {
        journal::delete(c, v).map(|result| {
            let deleted = result.deleted;
            (result, deleted)
        })
    })
}

#[tauri::command]
pub async fn create_journal_template(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    template: serde_json::Value,
) -> Result<Template> {
    write_command!(window, db, template: journal::NewTemplate, templates_changed, |c, v, now| {
        journal::create_template(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_journal_template(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<Template> {
    write_command!(window, db, edit: journal::TemplateEdit, templates_changed, |c, v, now| {
        journal::edit_template(c, v, now)
    })
}

#[tauri::command]
pub async fn delete_journal_template(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, request: journal::TemplateDelete, templates_changed, |c, v, _now| {
        journal::delete_template(c, v).map(|deleted| (deleted, deleted))
    })
}

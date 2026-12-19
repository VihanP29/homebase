//! M4 learning topic, path and session commands. Owner: Agent K. Main window
//! only. Each write decodes a typed request, runs one use case on the
//! database worker and, after a commit that changed something, emits
//! `learning` plus every other scope whose views show the change (`boards`
//! for knowledge boards, `projects` and `resources` for links, `capture` for
//! notes and Inbox conversion).

use homebase::{
    learning::{
        self, InboxTopicConversion, LearningItem, LearningOverview, LearningSettings, PathSummary,
        Session, TopicDetail, TopicRef, TopicSummary,
    },
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

/// Startup hook called from `main` after the main window is built.
pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, changed: bool, scopes: &[&'static str]) {
    if changed {
        emit_changed(window, "learning");
        for scope in scopes {
            emit_changed(window, scope);
        }
    }
}

/// Decodes `value`, runs `run` with the clock, emits on change and returns
/// the result. `$body` yields `(result, changed)`.
macro_rules! write_command {
    ($window:ident, $db:ident, $value:ident : $ty:ty, [$($scope:literal),*], |$c:ident, $v:ident, $now:ident| $body:expr) => {{
        authorize($window.label(), MAIN)?;
        let $v: $ty = decode($value)?;
        let (result, did_change) = $db
            .call(move |$c| {
                let $now = now_ms();
                $body
            })
            .await?;
        changed(&$window, did_change, &[$($scope),*]);
        Ok(result)
    }};
}

/// For writes that only report whether anything changed.
fn flag(changed: bool) -> Result<(bool, bool)> {
    Ok((changed, changed))
}

#[tauri::command]
pub async fn get_learning(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<LearningOverview> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| learning::overview(connection)).await
}

#[tauri::command]
pub async fn get_learning_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    id: String,
) -> Result<TopicDetail> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| learning::detail(connection, &id))
        .await
}

/// The topic an Inbox capture became, if it was converted into one.
#[tauri::command]
pub async fn get_inbox_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    item_id: String,
) -> Result<Option<String>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| learning::topic_for_item(connection, &item_id))
        .await
}

#[tauri::command]
pub async fn get_project_topics(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    project_id: String,
) -> Result<Vec<TopicRef>> {
    authorize(window.label(), MAIN)?;
    db.call(move |connection| learning::project_topics(connection, &project_id))
        .await
}

#[tauri::command]
pub async fn create_learning_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    topic: serde_json::Value,
) -> Result<TopicSummary> {
    write_command!(window, db, topic: learning::NewTopic, [], |c, v, now| {
        learning::create(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_learning_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<TopicSummary> {
    write_command!(window, db, edit: learning::TopicEdit, ["boards"], |c, v, now| {
        learning::edit(c, v, now)
    })
}

#[tauri::command]
pub async fn set_learning_topic_state(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<TopicSummary> {
    write_command!(window, db, change: learning::StateChange, [], |c, v, now| {
        learning::set_state(c, v, now)
    })
}

#[tauri::command]
pub async fn set_learning_topic_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<TopicSummary> {
    write_command!(window, db, change: learning::TopicArchive, ["boards"], |c, v, now| {
        learning::set_archived(c, v, now)
    })
}

#[tauri::command]
pub async fn set_learning_topic_queued(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<Vec<String>> {
    write_command!(window, db, change: learning::QueueChange, [], |c, v, _now| {
        learning::set_queued(c, v)
    })
}

#[tauri::command]
pub async fn reorder_learning_queue(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    order: serde_json::Value,
) -> Result<Vec<String>> {
    write_command!(window, db, order: learning::QueueOrder, [], |c, v, _now| {
        learning::reorder_queue(c, v)
    })
}

#[tauri::command]
pub async fn create_knowledge_board(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<TopicSummary> {
    write_command!(window, db, request: learning::KnowledgeBoard, ["boards"], |c, v, now| {
        learning::create_knowledge_board(c, v, now)
    })
}

#[tauri::command]
pub async fn link_learning_topic_project(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, link: learning::ProjectLink, ["projects"], |c, v, now| {
        flag(learning::link_project(c, v, now)?)
    })
}

#[tauri::command]
pub async fn link_learning_topic_resource(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, link: learning::ResourceLink, ["resources"], |c, v, now| {
        flag(learning::link_resource(c, v, now)?)
    })
}

#[tauri::command]
pub async fn link_learning_topics(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, link: learning::TopicLink, [], |c, v, now| {
        flag(learning::link_topic(c, v, now)?)
    })
}

#[tauri::command]
pub async fn capture_learning_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    capture: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, capture: learning::NoteCapture, ["capture"], |c, v, now| {
        flag(learning::capture_note(c, v, now)?)
    })
}

#[tauri::command]
pub async fn link_learning_note(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    link: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, link: learning::NoteLink, [], |c, v, now| {
        flag(learning::link_note(c, v, now)?)
    })
}

#[tauri::command]
pub async fn create_learning_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    item: serde_json::Value,
) -> Result<LearningItem> {
    write_command!(window, db, item: learning::NewItem, [], |c, v, now| {
        learning::create_item(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_learning_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<LearningItem> {
    write_command!(window, db, edit: learning::ItemEdit, [], |c, v, now| {
        learning::edit_item(c, v, now)
    })
}

#[tauri::command]
pub async fn delete_learning_item(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, request: learning::ItemDelete, [], |c, v, _now| {
        flag(learning::delete_item(c, v)?)
    })
}

#[tauri::command]
pub async fn create_learning_path(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    path: serde_json::Value,
) -> Result<PathSummary> {
    write_command!(window, db, path: learning::NewPath, [], |c, v, now| {
        learning::create_path(c, v, now)
    })
}

#[tauri::command]
pub async fn edit_learning_path(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<PathSummary> {
    write_command!(window, db, edit: learning::PathEdit, [], |c, v, now| {
        learning::edit_path(c, v, now)
    })
}

#[tauri::command]
pub async fn set_learning_path_archived(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    change: serde_json::Value,
) -> Result<PathSummary> {
    write_command!(window, db, change: learning::PathArchive, [], |c, v, now| {
        learning::set_path_archived(c, v, now)
    })
}

#[tauri::command]
pub async fn start_learning_session(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    start: serde_json::Value,
) -> Result<Session> {
    write_command!(window, db, start: learning::SessionStart, [], |c, v, now| {
        learning::start_session(c, v, now)
    })
}

#[tauri::command]
pub async fn save_learning_session(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    save: serde_json::Value,
) -> Result<Session> {
    write_command!(window, db, save: learning::SessionSave, [], |c, v, now| {
        learning::save_session(c, v, now)
    })
}

#[tauri::command]
pub async fn finish_learning_session(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    finish: serde_json::Value,
) -> Result<Session> {
    write_command!(window, db, finish: learning::SessionFinish, [], |c, v, now| {
        learning::finish_session(c, v, now)
    })
}

#[tauri::command]
pub async fn discard_learning_session(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    discard: serde_json::Value,
) -> Result<bool> {
    write_command!(window, db, discard: learning::SessionDiscard, [], |c, v, _now| {
        flag(learning::discard_session(c, v)?)
    })
}

#[tauri::command]
pub async fn edit_learning_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    edit: serde_json::Value,
) -> Result<LearningSettings> {
    write_command!(window, db, edit: learning::SettingsEdit, [], |c, v, _now| {
        learning::edit_settings(c, v)
    })
}

/// Converts an Inbox capture into a topic (the lead wires the Inbox menu).
#[tauri::command]
pub async fn convert_inbox_to_topic(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<InboxTopicConversion> {
    write_command!(window, db, request: learning::InboxToTopic, ["capture", "resources"], |c, v, now| {
        let result = learning::convert_inbox_item(c, v, now)?;
        let created = result.created;
        Ok((result, created))
    })
}

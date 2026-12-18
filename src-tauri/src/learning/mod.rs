//! M4 Learning (Agent K, PROJECT_BRIEF §10). A learning topic is a subject
//! of study or curiosity with questions, exercises, optional milestones,
//! prerequisites, related topics, resources, notes, an optional knowledge
//! board and a history of learning sessions. Topics live in the 017 core
//! table `learning_topics`; everything else is in `018_learning.sql`.
//!
//! Learning is low-pressure: there are no deadlines, and progress is shown
//! only when the user opts in (`learning_settings.show_progress`).
//!
//! Submodules: `rules` (pure derivations: queue order, prerequisite cycles,
//! path next topic, session minutes), `read` (overview, topic detail,
//! project topics), `topics` (topic writes, queue, board, links, items),
//! `paths`, `sessions` and `inbox` (Inbox conversion for the lead to wire).

mod inbox;
mod paths;
mod read;
mod rules;
mod sessions;
#[cfg(test)]
mod tests;
mod topics;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub use inbox::{
    convert_inbox_item, convert_inbox_item_in, topic_for_item, InboxToTopic, InboxTopicConversion,
};
pub use paths::{create_path, edit_path, set_path_archived, NewPath, PathArchive, PathEdit};
pub use read::{
    detail, overview, project_topics, settings, LearningOverview, LearningSettings, PathSummary,
    ProjectRef, QueueResource, Session, SessionRef, TopicDetail, TopicNote, TopicRef,
    TopicResource, TopicSummary,
};
pub use rules::{continue_order, path_next, queue_order, reaches, session_minutes};
pub use sessions::{
    discard_session, finish_session, save_session, start_session, SessionDiscard, SessionFinish,
    SessionSave, SessionStart,
};
pub use topics::{
    capture_note, create, create_item, create_knowledge_board, delete_item, edit, edit_item,
    edit_settings, link_note, link_project, link_resource, link_topic, reorder_queue, set_archived,
    set_queued, set_state, ItemDelete, ItemEdit, KnowledgeBoard, LinkKind, NewItem, NewTopic,
    NoteCapture, NoteLink, ProjectLink, QueueChange, QueueOrder, ResourceLink, SettingsEdit,
    StateChange, TopicArchive, TopicEdit, TopicLink,
};

use crate::{tasks, AppError, ErrorCode, Result};

const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicState {
    #[default]
    Curious,
    Queued,
    Exploring,
    InProgress,
    Completed,
    RevisitLater,
}

impl TopicState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Curious => "curious",
            Self::Queued => "queued",
            Self::Exploring => "exploring",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::RevisitLater => "revisit_later",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "curious" => Self::Curious,
            "queued" => Self::Queued,
            "exploring" => Self::Exploring,
            "in_progress" => Self::InProgress,
            "completed" => Self::Completed,
            "revisit_later" => Self::RevisitLater,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Question,
    Exercise,
    Milestone,
}

impl ItemKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::Exercise => "exercise",
            Self::Milestone => "milestone",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "question" => Self::Question,
            "exercise" => Self::Exercise,
            "milestone" => Self::Milestone,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

/// The stored topic row (017 `learning_topics`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub id: String,
    pub title: String,
    pub description: String,
    pub motivation: String,
    pub category: String,
    pub state: TopicState,
    pub understanding: String,
    pub next_step: String,
    pub interest_level: Option<u8>,
    pub estimated_minutes: Option<u32>,
    pub board_id: Option<String>,
    pub area_id: Option<String>,
    pub queue_position: Option<i64>,
    pub last_session_at: Option<i64>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

/// A question (done = answered), exercise (done = practiced) or optional
/// milestone (done = reached).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningItem {
    pub id: String,
    pub topic_id: String,
    pub kind: ItemKind,
    pub text: String,
    pub details: String,
    pub done_at: Option<i64>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

// ---- Validation ----

pub(crate) use tasks::uuid;

/// Trimmed, non-empty, at most `max` characters.
fn text(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

/// Free text kept as entered, at most `max` characters.
fn long_text(value: String, max: usize, field: &'static str) -> Result<String> {
    if value.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(value)
}

/// Trimmed text that may be empty.
fn short_text(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

fn bump_guard(revision: i64) -> Result<()> {
    if revision >= MAX_REVISION {
        Err(AppError::new(ErrorCode::Unavailable))
    } else {
        Ok(())
    }
}

fn check_revision(current: i64, expected: i64) -> Result<()> {
    if current != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(current)
}

const TOPIC_COLUMNS: &str = "id, title, description, motivation, category, state, understanding,
    next_step, interest_level, estimated_minutes, board_id, area_id, queue_position,
    last_session_at, sort_order, created_at, updated_at, archived_at, revision";

fn topic_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Topic> {
    Ok(Topic {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        motivation: row.get(3)?,
        category: row.get(4)?,
        state: TopicState::parse(&row.get::<_, String>(5)?)?,
        understanding: row.get(6)?,
        next_step: row.get(7)?,
        interest_level: row.get(8)?,
        estimated_minutes: row.get(9)?,
        board_id: row.get(10)?,
        area_id: row.get(11)?,
        queue_position: row.get(12)?,
        last_session_at: row.get(13)?,
        sort_order: row.get(14)?,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
        archived_at: row.get(17)?,
        revision: row.get(18)?,
    })
}

fn get_topic(connection: &Connection, id: &str) -> Result<Option<Topic>> {
    Ok(connection
        .query_row(
            &format!("SELECT {TOPIC_COLUMNS} FROM learning_topics WHERE id = ?1"),
            [id],
            topic_from_row,
        )
        .optional()?)
}

fn require_topic(connection: &Connection, id: &str) -> Result<Topic> {
    uuid(id, "id")?;
    get_topic(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// A topic that accepts changes: exists and is not archived. `field` names
/// the request field holding the id.
fn writable_topic(connection: &Connection, id: &str, field: &'static str) -> Result<Topic> {
    uuid(id, field)?;
    match get_topic(connection, id)? {
        Some(topic) if topic.archived_at.is_none() => Ok(topic),
        Some(_) => Err(AppError::validation(field)),
        None if field == "id" => Err(AppError::new(ErrorCode::NotFound)),
        None => Err(AppError::validation(field)),
    }
}

/// Records learning activity on a topic: moves `last_session_at` forward
/// without touching the revision, so it never conflicts with an open form.
fn touch(connection: &Connection, topic_id: &str, at_ms: i64) -> Result<()> {
    connection.execute(
        "UPDATE learning_topics SET last_session_at = max(coalesce(last_session_at, 0), ?2)
         WHERE id = ?1",
        rusqlite::params![topic_id, at_ms],
    )?;
    Ok(())
}

/// Checks the schema introduced by `018_learning.sql` (Agent K).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, topic_id, kind, text, details, done_at, sort_order, created_at, updated_at,
                revision FROM learning_items LIMIT 0",
    )?;
    connection.prepare(
        "SELECT topic_id, prerequisite_id, created_at FROM learning_prerequisites LIMIT 0",
    )?;
    connection.prepare("SELECT topic_a, topic_b, created_at FROM learning_related LIMIT 0")?;
    connection.prepare(
        "SELECT id, title, description, sort_order, created_at, updated_at, archived_at, revision
         FROM learning_paths LIMIT 0",
    )?;
    connection.prepare(
        "SELECT path_id, topic_id, position, created_at FROM learning_path_topics LIMIT 0",
    )?;
    connection.prepare("SELECT topic_id, note_id, created_at FROM learning_topic_notes LIMIT 0")?;
    connection.prepare(
        "SELECT id, topic_id, resumed_from_id, starting_point, started_at, ended_at, notes,
                insights, questions_remaining, next_step, created_at, updated_at, revision
         FROM learning_sessions LIMIT 0",
    )?;
    connection.prepare("SELECT session_id, topic_id FROM learning_session_topics LIMIT 0")?;
    connection.prepare("SELECT session_id, resource_id FROM learning_session_resources LIMIT 0")?;
    connection.prepare("SELECT id, show_progress, revision FROM learning_settings LIMIT 0")?;
    connection.prepare(
        "SELECT inbox_item_id, topic_id, operation_id, converted_at FROM learning_inbox_conversions
         LIMIT 0",
    )?;
    let open_index: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'index'
                        AND name = 'learning_sessions_one_open')",
        [],
        |row| row.get(0),
    )?;
    if !open_index {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

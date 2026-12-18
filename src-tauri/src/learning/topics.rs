//! Topic writes: create, edit, state, archive and restore, the learning
//! queue, the knowledge board, links to projects, resources, notes and
//! other topics, and a topic's questions, exercises and milestones. Every
//! edit checks a revision; creates take a client id so a retry returns the
//! original record.

use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    check_revision, get_topic, long_text, read, require_topic, rules, short_text, text, uuid,
    writable_topic, ItemKind, LearningItem, Topic, TopicState,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{notes, Privacy},
    workspace::{self, BoardKind, NewBoard},
    AppError, ErrorCode, Result,
};

use super::read::{LearningSettings, TopicSummary};

pub const MAX_ITEMS_PER_TOPIC: i64 = 500;
pub const MAX_LINKS_PER_TOPIC: i64 = 200;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTopic {
    /// Client-generated so a retried create returns the same topic.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub motivation: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub state: TopicState,
    #[serde(default)]
    pub interest_level: Option<u8>,
    #[serde(default)]
    pub estimated_minutes: Option<u32>,
    #[serde(default)]
    pub area_id: Option<String>,
}

/// Full replacement of a topic's editable text and attributes. State,
/// queue and board have their own requests.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopicEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub description: String,
    pub motivation: String,
    pub category: String,
    pub understanding: String,
    pub next_step: String,
    pub interest_level: Option<u8>,
    pub estimated_minutes: Option<u32>,
    pub area_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateChange {
    pub id: String,
    pub expected_revision: i64,
    pub state: TopicState,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopicArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// Adds a topic to the end of the queue or takes it out. Queue position is
/// ordering, not content: it never bumps the topic's revision.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueueChange {
    pub id: String,
    pub queued: bool,
}

/// The whole queue in its new order. Must name exactly the queued topics,
/// so a reorder against a stale queue is a conflict, never a silent drop.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueueOrder {
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnowledgeBoard {
    pub topic_id: String,
    /// Client-generated id of the board, so a retry returns the same board.
    pub board_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectLink {
    pub topic_id: String,
    pub project_id: String,
    pub linked: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceLink {
    pub topic_id: String,
    pub resource_id: String,
    pub linked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// `topic_id` builds on `other_id`.
    Prerequisite,
    Related,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopicLink {
    pub topic_id: String,
    pub other_id: String,
    pub kind: LinkKind,
    pub linked: bool,
}

/// A new canonical note linked to the topic.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteCapture {
    pub id: String,
    pub topic_id: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteLink {
    pub topic_id: String,
    pub note_id: String,
    pub linked: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewItem {
    pub id: String,
    pub topic_id: String,
    pub kind: ItemKind,
    pub text: String,
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemEdit {
    pub id: String,
    pub expected_revision: i64,
    pub text: String,
    pub details: String,
    pub done: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemDelete {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsEdit {
    pub expected_revision: i64,
    pub show_progress: bool,
}

// ---- Validation helpers ----

struct Fields {
    title: String,
    description: String,
    motivation: String,
    category: String,
}

fn fields(title: &str, description: String, motivation: String, category: &str) -> Result<Fields> {
    Ok(Fields {
        title: text(title, 200, "title")?,
        description: long_text(description, 5000, "description")?,
        motivation: long_text(motivation, 2000, "motivation")?,
        category: short_text(category, 80, "category")?,
    })
}

fn attributes(interest: Option<u8>, minutes: Option<u32>) -> Result<()> {
    if interest.is_some_and(|value| !(1..=5).contains(&value)) {
        return Err(AppError::validation("interestLevel"));
    }
    if minutes.is_some_and(|value| !(1..=100_000).contains(&value)) {
        return Err(AppError::validation("estimatedMinutes"));
    }
    Ok(())
}

fn require_area(connection: &Connection, id: &str) -> Result<()> {
    uuid(id, "areaId")?;
    let active: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM areas WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if active {
        Ok(())
    } else {
        Err(AppError::validation("areaId"))
    }
}

pub(super) fn record(
    transaction: &Transaction<'_>,
    kind: ActivityKind,
    entity: &str,
    operation: Option<Uuid>,
    now_ms: i64,
) -> Result<()> {
    activity::record(
        transaction,
        Activity {
            kind,
            entity_id: uuid(entity, "id")?,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: operation,
        },
    )?;
    Ok(())
}

fn next_queue_position(connection: &Connection) -> Result<i64> {
    Ok(connection.query_row(
        "SELECT coalesce(max(queue_position), 0) + 1 FROM learning_topics
         WHERE archived_at IS NULL AND queue_position IS NOT NULL",
        [],
        |row| row.get(0),
    )?)
}

/// Puts a topic at the end of the queue unless it is already queued.
fn enqueue(connection: &Connection, id: &str) -> Result<bool> {
    let position = next_queue_position(connection)?;
    Ok(connection.execute(
        "UPDATE learning_topics SET queue_position = ?2 WHERE id = ?1 AND queue_position IS NULL",
        params![id, position],
    )? == 1)
}

fn dequeue(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection.execute(
        "UPDATE learning_topics SET queue_position = NULL WHERE id = ?1 AND queue_position IS NOT NULL",
        [id],
    )? == 1)
}

// ---- Topics ----

/// Inserts a topic inside the caller's transaction (also used by Inbox
/// conversion). Returns `false` for an identical retry.
pub(super) fn insert(transaction: &Transaction<'_>, new: NewTopic, now_ms: i64) -> Result<bool> {
    uuid(&new.id, "id")?;
    let values = fields(&new.title, new.description, new.motivation, &new.category)?;
    attributes(new.interest_level, new.estimated_minutes)?;
    if let Some(existing) = get_topic(transaction, &new.id)? {
        return if existing.title == values.title {
            Ok(false)
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    if let Some(area) = &new.area_id {
        require_area(transaction, area)?;
    }
    let order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM learning_topics",
        [],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO learning_topics (id, title, description, motivation, category, state,
             interest_level, estimated_minutes, area_id, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            new.id,
            values.title,
            values.description,
            values.motivation,
            values.category,
            new.state.as_str(),
            new.interest_level,
            new.estimated_minutes,
            new.area_id,
            order,
            now_ms
        ],
    )?;
    if new.state == TopicState::Queued {
        enqueue(transaction, &new.id)?;
    }
    Ok(true)
}

pub fn create(
    connection: &mut Connection,
    new: NewTopic,
    now_ms: i64,
) -> Result<(TopicSummary, bool)> {
    let id = new.id.clone();
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let created = insert(&transaction, new, now_ms)?;
    let summary = read::summary(&transaction, &id)?;
    transaction.commit()?;
    Ok((summary, created))
}

fn editable(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Topic> {
    let current = require_topic(transaction, id)?;
    check_revision(current.revision, expected)?;
    if current.archived_at.is_some() {
        // Restore before editing: an archived topic is read-only.
        return Err(AppError::validation("id"));
    }
    Ok(current)
}

pub fn edit(
    connection: &mut Connection,
    edit: TopicEdit,
    now_ms: i64,
) -> Result<(TopicSummary, bool)> {
    let values = fields(
        &edit.title,
        edit.description,
        edit.motivation,
        &edit.category,
    )?;
    let understanding = long_text(edit.understanding, 5000, "understanding")?;
    let next_step = short_text(&edit.next_step, 1000, "nextStep")?;
    attributes(edit.interest_level, edit.estimated_minutes)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = editable(&transaction, &edit.id, edit.expected_revision)?;
    if edit.area_id != current.area_id {
        if let Some(area) = &edit.area_id {
            require_area(&transaction, area)?;
        }
    }
    let changed = current.title != values.title
        || current.description != values.description
        || current.motivation != values.motivation
        || current.category != values.category
        || current.understanding != understanding
        || current.next_step != next_step
        || current.interest_level != edit.interest_level
        || current.estimated_minutes != edit.estimated_minutes
        || current.area_id != edit.area_id;
    if !changed {
        return Ok((read::summary(&transaction, &edit.id)?, false));
    }
    transaction.execute(
        "UPDATE learning_topics SET title = ?2, description = ?3, motivation = ?4, category = ?5,
             understanding = ?6, next_step = ?7, interest_level = ?8, estimated_minutes = ?9,
             area_id = ?10, updated_at = ?11, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            values.title,
            values.description,
            values.motivation,
            values.category,
            understanding,
            next_step,
            edit.interest_level,
            edit.estimated_minutes,
            edit.area_id,
            now_ms
        ],
    )?;
    if let (Some(board), true) = (&current.board_id, current.title != values.title) {
        // Keep the knowledge board's title in step unless the user renamed it.
        transaction.execute(
            "UPDATE boards SET title = ?2, updated_at = ?3, revision = revision + 1
             WHERE id = ?1 AND title = ?4 AND revision < 9007199254740991",
            params![board, values.title, now_ms, current.title],
        )?;
    }
    let summary = read::summary(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

/// Changes a topic's state. Queued joins the end of the queue; completed
/// leaves it and records `learning.topic_completed`.
pub fn set_state(
    connection: &mut Connection,
    change: StateChange,
    now_ms: i64,
) -> Result<(TopicSummary, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_topic(&transaction, &change.id)?;
    if current.state == change.state {
        return Ok((read::summary(&transaction, &change.id)?, false));
    }
    let current = editable(&transaction, &change.id, change.expected_revision)?;
    transaction.execute(
        "UPDATE learning_topics SET state = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.state.as_str(), now_ms],
    )?;
    match change.state {
        TopicState::Queued => {
            enqueue(&transaction, &change.id)?;
        }
        TopicState::Completed => {
            dequeue(&transaction, &change.id)?;
            record(
                &transaction,
                ActivityKind::LearningTopicCompleted,
                &current.id,
                None,
                now_ms,
            )?;
        }
        _ => {}
    }
    let summary = read::summary(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

/// Archives or restores a topic with its knowledge board. Sessions, items
/// and links are kept, so restoring brings everything back. Archiving
/// leaves the queue; an open session on the topic must be finished first.
pub fn set_archived(
    connection: &mut Connection,
    change: TopicArchive,
    now_ms: i64,
) -> Result<(TopicSummary, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_topic(&transaction, &change.id)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((read::summary(&transaction, &change.id)?, false));
    }
    check_revision(current.revision, change.expected_revision)?;
    if change.archived {
        let open: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM learning_sessions WHERE topic_id = ?1 AND ended_at IS NULL)",
            [&change.id],
            |row| row.get(0),
        )?;
        if open {
            return Err(AppError::validation("openSession"));
        }
    }
    let archived_at = change.archived.then_some(now_ms);
    transaction.execute(
        "UPDATE learning_topics SET archived_at = ?2, queue_position = NULL, updated_at = ?3,
             revision = revision + 1 WHERE id = ?1",
        params![change.id, archived_at, now_ms],
    )?;
    if let Some(board) = &current.board_id {
        // The knowledge board follows its topic. A board archived on its own
        // before the topic stays archived after a restore.
        if change.archived {
            transaction.execute(
                "UPDATE boards SET archived_at = ?2, updated_at = ?2, revision = revision + 1
                 WHERE id = ?1 AND archived_at IS NULL AND revision < 9007199254740991",
                params![board, now_ms],
            )?;
        } else {
            transaction.execute(
                "UPDATE boards SET archived_at = NULL, updated_at = ?3, revision = revision + 1
                 WHERE id = ?1 AND archived_at = ?2 AND revision < 9007199254740991",
                params![board, current.archived_at, now_ms],
            )?;
        }
    }
    let summary = read::summary(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

// ---- Queue ----

pub fn set_queued(connection: &mut Connection, change: QueueChange) -> Result<(Vec<String>, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    writable_topic(&transaction, &change.id, "id")?;
    let changed = if change.queued {
        enqueue(&transaction, &change.id)?
    } else {
        dequeue(&transaction, &change.id)?
    };
    let queue = current_queue(&transaction)?;
    transaction.commit()?;
    Ok((queue, changed))
}

fn current_queue(connection: &Connection) -> Result<Vec<String>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {} FROM learning_topics WHERE queue_position IS NOT NULL",
        super::TOPIC_COLUMNS
    ))?;
    let topics = statement
        .query_map([], super::topic_from_row)?
        .collect::<rusqlite::Result<Vec<Topic>>>()?;
    Ok(rules::queue_order(&topics))
}

pub fn reorder_queue(
    connection: &mut Connection,
    order: QueueOrder,
) -> Result<(Vec<String>, bool)> {
    for id in &order.ids {
        uuid(id, "ids")?;
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = current_queue(&transaction)?;
    let mut wanted = order.ids.clone();
    wanted.sort();
    wanted.dedup();
    let mut have = current.clone();
    have.sort();
    if wanted.len() != order.ids.len() || wanted != have {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current == order.ids {
        return Ok((current, false));
    }
    for (index, id) in order.ids.iter().enumerate() {
        transaction.execute(
            "UPDATE learning_topics SET queue_position = ?2 WHERE id = ?1",
            params![id, i64::try_from(index).unwrap_or(i64::MAX) + 1],
        )?;
    }
    let queue = current_queue(&transaction)?;
    transaction.commit()?;
    Ok((queue, true))
}

// ---- Knowledge board ----

/// Creates the topic's knowledge board: a `space` root board linked from
/// `learning_topics.board_id`. A retry with the same board id returns the
/// topic unchanged; a topic with a different board is a conflict.
pub fn create_knowledge_board(
    connection: &mut Connection,
    request: KnowledgeBoard,
    now_ms: i64,
) -> Result<(TopicSummary, bool)> {
    uuid(&request.board_id, "boardId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let topic = writable_topic(&transaction, &request.topic_id, "topicId")?;
    match &topic.board_id {
        Some(board) if *board == request.board_id => {
            return Ok((read::summary(&transaction, &topic.id)?, false));
        }
        Some(_) => return Err(AppError::new(ErrorCode::Conflict)),
        None => {}
    }
    let owned: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE board_id = ?1)
             OR EXISTS (SELECT 1 FROM learning_topics WHERE board_id = ?1)",
        [&request.board_id],
        |row| row.get(0),
    )?;
    if owned {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let board = NewBoard {
        id: request.board_id.clone(),
        title: topic.title.clone(),
        parent_board_id: None,
        kind: BoardKind::Space,
    };
    if !workspace::insert_board(&transaction, &board, now_ms)? {
        // An identical board exists (a retry after the topic link was lost
        // is impossible: both commit together). It must be an unowned space.
        let kind: String = transaction.query_row(
            "SELECT kind FROM boards WHERE id = ?1",
            [&request.board_id],
            |row| row.get(0),
        )?;
        if kind != BoardKind::Space.as_str() {
            return Err(AppError::new(ErrorCode::Conflict));
        }
    }
    transaction.execute(
        "UPDATE learning_topics SET board_id = ?2, updated_at = ?3 WHERE id = ?1",
        params![topic.id, request.board_id, now_ms],
    )?;
    let summary = read::summary(&transaction, &topic.id)?;
    transaction.commit()?;
    Ok((summary, true))
}

// ---- Links ----

fn link_count(transaction: &Transaction<'_>, sql: &str, topic: &str) -> Result<()> {
    let count: i64 = transaction.query_row(sql, [topic], |row| row.get(0))?;
    if count >= MAX_LINKS_PER_TOPIC {
        return Err(AppError::validation("topicId"));
    }
    Ok(())
}

/// Links or unlinks a project. Linking twice is a no-op (no duplicates).
pub fn link_project(connection: &mut Connection, link: ProjectLink, now_ms: i64) -> Result<bool> {
    uuid(&link.project_id, "projectId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    writable_topic(&transaction, &link.topic_id, "topicId")?;
    let changed = if link.linked {
        let active: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM projects WHERE id = ?1 AND archived_at IS NULL)",
            [&link.project_id],
            |row| row.get(0),
        )?;
        if !active {
            return Err(AppError::validation("projectId"));
        }
        link_count(
            &transaction,
            "SELECT count(*) FROM project_topics WHERE topic_id = ?1",
            &link.topic_id,
        )?;
        transaction.execute(
            "INSERT INTO project_topics (project_id, topic_id, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT DO NOTHING",
            params![link.project_id, link.topic_id, now_ms],
        )? == 1
    } else {
        transaction.execute(
            "DELETE FROM project_topics WHERE project_id = ?1 AND topic_id = ?2",
            params![link.project_id, link.topic_id],
        )? == 1
    };
    transaction.commit()?;
    Ok(changed)
}

/// Links or unlinks a Library resource. One row per pair (017 primary key).
pub fn link_resource(connection: &mut Connection, link: ResourceLink, now_ms: i64) -> Result<bool> {
    uuid(&link.resource_id, "resourceId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    writable_topic(&transaction, &link.topic_id, "topicId")?;
    let changed = if link.linked {
        link_resource_in(&transaction, &link.topic_id, &link.resource_id, now_ms)?
    } else {
        transaction.execute(
            "DELETE FROM topic_resources WHERE topic_id = ?1 AND resource_id = ?2",
            params![link.topic_id, link.resource_id],
        )? == 1
    };
    transaction.commit()?;
    Ok(changed)
}

pub(super) fn link_resource_in(
    transaction: &Transaction<'_>,
    topic: &str,
    resource: &str,
    now_ms: i64,
) -> Result<bool> {
    let active: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM resources WHERE id = ?1 AND archived_at IS NULL)",
        [resource],
        |row| row.get(0),
    )?;
    if !active {
        return Err(AppError::validation("resourceId"));
    }
    link_count(
        transaction,
        "SELECT count(*) FROM topic_resources WHERE topic_id = ?1",
        topic,
    )?;
    Ok(transaction.execute(
        "INSERT INTO topic_resources (topic_id, resource_id, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT DO NOTHING",
        params![topic, resource, now_ms],
    )? == 1)
}

fn prerequisite_edges(connection: &Connection) -> Result<Vec<(String, String)>> {
    let mut statement =
        connection.prepare("SELECT topic_id, prerequisite_id FROM learning_prerequisites")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Links two topics as prerequisite ("topic builds on other") or related.
/// A prerequisite that would make a cycle is refused (`otherId`).
pub fn link_topic(connection: &mut Connection, link: TopicLink, now_ms: i64) -> Result<bool> {
    uuid(&link.other_id, "otherId")?;
    if link.topic_id == link.other_id {
        return Err(AppError::validation("otherId"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    writable_topic(&transaction, &link.topic_id, "topicId")?;
    let changed = match (link.kind, link.linked) {
        (_, true) => {
            match get_topic(&transaction, &link.other_id)? {
                Some(other) if other.archived_at.is_none() => {}
                _ => return Err(AppError::validation("otherId")),
            }
            match link.kind {
                LinkKind::Prerequisite => {
                    let edges = prerequisite_edges(&transaction)?;
                    if rules::reaches(&edges, &link.other_id, &link.topic_id) {
                        return Err(AppError::validation("otherId"));
                    }
                    link_count(
                        &transaction,
                        "SELECT count(*) FROM learning_prerequisites WHERE topic_id = ?1",
                        &link.topic_id,
                    )?;
                    transaction.execute(
                        "INSERT INTO learning_prerequisites (topic_id, prerequisite_id, created_at)
                         VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                        params![link.topic_id, link.other_id, now_ms],
                    )? == 1
                }
                LinkKind::Related => {
                    let (a, b) = ordered(&link.topic_id, &link.other_id);
                    link_count(
                        &transaction,
                        "SELECT count(*) FROM learning_related WHERE topic_a = ?1 OR topic_b = ?1",
                        &link.topic_id,
                    )?;
                    transaction.execute(
                        "INSERT INTO learning_related (topic_a, topic_b, created_at) VALUES (?1, ?2, ?3)
                         ON CONFLICT DO NOTHING",
                        params![a, b, now_ms],
                    )? == 1
                }
            }
        }
        (LinkKind::Prerequisite, false) => {
            transaction.execute(
                "DELETE FROM learning_prerequisites WHERE topic_id = ?1 AND prerequisite_id = ?2",
                params![link.topic_id, link.other_id],
            )? == 1
        }
        (LinkKind::Related, false) => {
            let (a, b) = ordered(&link.topic_id, &link.other_id);
            transaction.execute(
                "DELETE FROM learning_related WHERE topic_a = ?1 AND topic_b = ?2",
                params![a, b],
            )? == 1
        }
    };
    transaction.commit()?;
    Ok(changed)
}

fn ordered<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Creates a canonical note from text and links it to the topic.
pub fn capture_note(
    connection: &mut Connection,
    capture: NoteCapture,
    now_ms: i64,
) -> Result<bool> {
    uuid(&capture.id, "id")?;
    if capture.text.trim().is_empty() {
        return Err(AppError::validation("text"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    writable_topic(&transaction, &capture.topic_id, "topicId")?;
    let note = notes::NewNote {
        id: capture.id.clone(),
        title: None,
        body: capture.text,
        privacy: Privacy::Standard,
    };
    let (_, created) = notes::insert(&transaction, note, now_ms).map_err(|error| {
        if error.code == ErrorCode::Validation {
            AppError::validation("text")
        } else {
            error
        }
    })?;
    let linked = transaction.execute(
        "INSERT INTO learning_topic_notes (topic_id, note_id, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT DO NOTHING",
        params![capture.topic_id, capture.id, now_ms],
    )? == 1;
    if !created && linked {
        // The id names a note from somewhere else; never adopt it.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    transaction.commit()?;
    Ok(created)
}

/// Links an existing note or unlinks one (the note itself is kept).
pub fn link_note(connection: &mut Connection, link: NoteLink, now_ms: i64) -> Result<bool> {
    uuid(&link.note_id, "noteId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    writable_topic(&transaction, &link.topic_id, "topicId")?;
    let changed = if link.linked {
        let active: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM notes WHERE id = ?1 AND archived_at IS NULL)",
            [&link.note_id],
            |row| row.get(0),
        )?;
        if !active {
            return Err(AppError::validation("noteId"));
        }
        link_count(
            &transaction,
            "SELECT count(*) FROM learning_topic_notes WHERE topic_id = ?1",
            &link.topic_id,
        )?;
        transaction.execute(
            "INSERT INTO learning_topic_notes (topic_id, note_id, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT DO NOTHING",
            params![link.topic_id, link.note_id, now_ms],
        )? == 1
    } else {
        transaction.execute(
            "DELETE FROM learning_topic_notes WHERE topic_id = ?1 AND note_id = ?2",
            params![link.topic_id, link.note_id],
        )? == 1
    };
    transaction.commit()?;
    Ok(changed)
}

// ---- Questions, exercises and milestones ----

fn get_item(connection: &Connection, id: &str) -> Result<Option<LearningItem>> {
    use rusqlite::OptionalExtension;
    Ok(connection
        .query_row(
            &format!(
                "SELECT {} FROM learning_items WHERE id = ?1",
                read::ITEM_COLUMNS
            ),
            [id],
            read::item_row,
        )
        .optional()?)
}

fn require_item(connection: &Connection, id: &str) -> Result<LearningItem> {
    uuid(id, "id")?;
    get_item(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub fn create_item(
    connection: &mut Connection,
    new: NewItem,
    now_ms: i64,
) -> Result<(LearningItem, bool)> {
    uuid(&new.id, "id")?;
    let item_text = text(&new.text, 500, "text")?;
    let details = long_text(new.details, 5000, "details")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get_item(&transaction, &new.id)? {
        return if existing.topic_id == new.topic_id && existing.text == item_text {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    writable_topic(&transaction, &new.topic_id, "topicId")?;
    let (count, order): (i64, i64) = transaction.query_row(
        "SELECT count(*), coalesce(max(sort_order), 0) + 1 FROM learning_items WHERE topic_id = ?1",
        [&new.topic_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if count >= MAX_ITEMS_PER_TOPIC {
        return Err(AppError::validation("topicId"));
    }
    transaction.execute(
        "INSERT INTO learning_items (id, topic_id, kind, text, details, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![new.id, new.topic_id, new.kind.as_str(), item_text, details, order, now_ms],
    )?;
    let item = require_item(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((item, true))
}

fn editable_item(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<LearningItem> {
    let item = require_item(transaction, id)?;
    check_revision(item.revision, expected)?;
    writable_topic(transaction, &item.topic_id, "id")?;
    Ok(item)
}

pub fn edit_item(
    connection: &mut Connection,
    edit: ItemEdit,
    now_ms: i64,
) -> Result<(LearningItem, bool)> {
    let item_text = text(&edit.text, 500, "text")?;
    let details = long_text(edit.details, 5000, "details")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = editable_item(&transaction, &edit.id, edit.expected_revision)?;
    let done_at = match (current.done_at, edit.done) {
        (Some(at), true) => Some(at),
        (None, true) => Some(now_ms),
        (_, false) => None,
    };
    if current.text == item_text && current.details == details && current.done_at == done_at {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE learning_items SET text = ?2, details = ?3, done_at = ?4, updated_at = ?5,
             revision = revision + 1 WHERE id = ?1",
        params![edit.id, item_text, details, done_at, now_ms],
    )?;
    let item = require_item(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((item, true))
}

/// Deletes a question, exercise or milestone the user removes. Missing
/// items are a no-op so a retried delete succeeds.
pub fn delete_item(connection: &mut Connection, request: ItemDelete) -> Result<bool> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if get_item(&transaction, &request.id)?.is_none() {
        return Ok(false);
    }
    editable_item(&transaction, &request.id, request.expected_revision)?;
    transaction.execute("DELETE FROM learning_items WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(true)
}

// ---- Settings ----

pub fn edit_settings(
    connection: &mut Connection,
    edit: SettingsEdit,
) -> Result<(LearningSettings, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = read::settings(&transaction)?;
    if current.show_progress == edit.show_progress {
        return Ok((current, false));
    }
    check_revision(current.revision, edit.expected_revision)?;
    transaction.execute(
        "UPDATE learning_settings SET show_progress = ?1, revision = revision + 1 WHERE id = 1",
        [edit.show_progress],
    )?;
    let settings = read::settings(&transaction)?;
    transaction.commit()?;
    Ok((settings, true))
}

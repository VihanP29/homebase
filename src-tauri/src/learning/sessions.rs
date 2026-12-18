//! Learning sessions. At most one session is open at a time (a partial
//! unique index, checked first for a field-level error). Start is idempotent
//! by its client id. A session can resume from the previous stopping point:
//! it links the topic's latest finished session and copies its next step as
//! the starting point. Finishing records the end, the session's notes and
//! next step, moves the topic's next step and last session forward and
//! records `learning.session_completed`, all in one transaction.
//!
//! open --save--> open --finish--> finished --save--> finished
//! open --discard--> (deleted; only an unfinished session can be discarded)

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Deserialize;

use super::{
    check_revision, long_text, read, short_text, topics::record, touch, uuid, writable_topic,
    Session,
};
use crate::{activity::ActivityKind, AppError, ErrorCode, Result};

pub const MAX_SESSION_TOPICS: usize = 20;
pub const MAX_SESSION_RESOURCES: usize = 50;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionStart {
    /// Client-generated so a retried start returns the same session.
    pub id: String,
    pub topic_id: String,
    /// Continue from the topic's latest finished session.
    #[serde(default)]
    pub resume: bool,
}

/// What a session records. Saving and finishing replace the stored values.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionSave {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub insights: String,
    #[serde(default)]
    pub questions_remaining: String,
    #[serde(default)]
    pub next_step: String,
    /// Other topics covered.
    #[serde(default)]
    pub topic_ids: Vec<String>,
    #[serde(default)]
    pub resource_ids: Vec<String>,
}

/// Finishing carries the same fields as a save.
pub type SessionFinish = SessionSave;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionDiscard {
    pub id: String,
    pub expected_revision: i64,
}

struct Clean {
    notes: String,
    insights: String,
    questions_remaining: String,
    next_step: String,
    topic_ids: Vec<String>,
    resource_ids: Vec<String>,
}

fn clean(fields: SessionSave) -> Result<Clean> {
    let mut topic_ids = fields.topic_ids;
    let mut resource_ids = fields.resource_ids;
    for id in &topic_ids {
        uuid(id, "topicIds")?;
    }
    for id in &resource_ids {
        uuid(id, "resourceIds")?;
    }
    topic_ids.sort();
    topic_ids.dedup();
    resource_ids.sort();
    resource_ids.dedup();
    if topic_ids.len() > MAX_SESSION_TOPICS {
        return Err(AppError::validation("topicIds"));
    }
    if resource_ids.len() > MAX_SESSION_RESOURCES {
        return Err(AppError::validation("resourceIds"));
    }
    Ok(Clean {
        notes: long_text(fields.notes, 10_000, "notes")?,
        insights: long_text(fields.insights, 5000, "insights")?,
        questions_remaining: long_text(fields.questions_remaining, 5000, "questionsRemaining")?,
        next_step: short_text(&fields.next_step, 1000, "nextStep")?,
        topic_ids,
        resource_ids,
    })
}

fn require(connection: &Connection, id: &str) -> Result<Session> {
    uuid(id, "id")?;
    read::session(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Covered topics and used resources. Entries already on the session may
/// stay even when archived since; new ones must be active.
fn check_links(transaction: &Transaction<'_>, session: &Session, values: &Clean) -> Result<()> {
    let known_topics: HashSet<&str> = session.topic_ids.iter().map(String::as_str).collect();
    for id in &values.topic_ids {
        if *id == session.topic_id {
            return Err(AppError::validation("topicIds"));
        }
        if known_topics.contains(id.as_str()) {
            continue;
        }
        let active: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM learning_topics WHERE id = ?1 AND archived_at IS NULL)",
            [id],
            |row| row.get(0),
        )?;
        if !active {
            return Err(AppError::validation("topicIds"));
        }
    }
    let known_resources: HashSet<&str> = session.resource_ids.iter().map(String::as_str).collect();
    for id in &values.resource_ids {
        if known_resources.contains(id.as_str()) {
            continue;
        }
        let active: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM resources WHERE id = ?1 AND archived_at IS NULL)",
            [id],
            |row| row.get(0),
        )?;
        if !active {
            return Err(AppError::validation("resourceIds"));
        }
    }
    Ok(())
}

fn same(session: &Session, values: &Clean) -> bool {
    session.notes == values.notes
        && session.insights == values.insights
        && session.questions_remaining == values.questions_remaining
        && session.next_step == values.next_step
        && session.topic_ids == values.topic_ids
        && session.resource_ids == values.resource_ids
}

fn write(
    transaction: &Transaction<'_>,
    id: &str,
    values: &Clean,
    ended_at: Option<i64>,
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "UPDATE learning_sessions SET notes = ?2, insights = ?3, questions_remaining = ?4,
             next_step = ?5, ended_at = coalesce(ended_at, ?6), updated_at = ?7,
             revision = revision + 1
         WHERE id = ?1",
        params![
            id,
            values.notes,
            values.insights,
            values.questions_remaining,
            values.next_step,
            ended_at,
            now_ms
        ],
    )?;
    transaction.execute(
        "DELETE FROM learning_session_topics WHERE session_id = ?1",
        [id],
    )?;
    for topic in &values.topic_ids {
        transaction.execute(
            "INSERT INTO learning_session_topics (session_id, topic_id) VALUES (?1, ?2)",
            params![id, topic],
        )?;
    }
    transaction.execute(
        "DELETE FROM learning_session_resources WHERE session_id = ?1",
        [id],
    )?;
    for resource in &values.resource_ids {
        transaction.execute(
            "INSERT INTO learning_session_resources (session_id, resource_id) VALUES (?1, ?2)",
            params![id, resource],
        )?;
    }
    Ok(())
}

pub fn start_session(
    connection: &mut Connection,
    start: SessionStart,
    now_ms: i64,
) -> Result<(Session, bool)> {
    uuid(&start.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = read::session(&transaction, &start.id)? {
        return if existing.topic_id == start.topic_id {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let topic = writable_topic(&transaction, &start.topic_id, "topicId")?;
    if read::open_session(&transaction)?.is_some() {
        return Err(AppError::validation("openSession"));
    }
    let previous: Option<(String, String)> = transaction
        .query_row(
            "SELECT id, next_step FROM learning_sessions
             WHERE topic_id = ?1 AND ended_at IS NOT NULL ORDER BY ended_at DESC, id DESC LIMIT 1",
            [&topic.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (resumed_from, starting_point) = match previous.filter(|_| start.resume) {
        Some((id, step)) if !step.is_empty() => (Some(id), step),
        Some((id, _)) => (Some(id), topic.next_step.clone()),
        None => (None, topic.next_step.clone()),
    };
    transaction.execute(
        "INSERT INTO learning_sessions (id, topic_id, resumed_from_id, starting_point, started_at,
             next_step, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?4, ?5, ?5)",
        params![start.id, topic.id, resumed_from, starting_point, now_ms],
    )?;
    let session = require(&transaction, &start.id)?;
    transaction.commit()?;
    Ok((session, true))
}

/// Saves a session's notes while it is open, or corrects them afterwards.
/// Never changes the topic: only finishing moves the topic forward.
pub fn save_session(
    connection: &mut Connection,
    save: SessionSave,
    now_ms: i64,
) -> Result<(Session, bool)> {
    let (id, expected) = (save.id.clone(), save.expected_revision);
    let values = clean(save)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &id)?;
    check_revision(current.revision, expected)?;
    writable_topic(&transaction, &current.topic_id, "id")?;
    if same(&current, &values) {
        return Ok((current, false));
    }
    check_links(&transaction, &current, &values)?;
    write(&transaction, &id, &values, None, now_ms)?;
    let session = require(&transaction, &id)?;
    transaction.commit()?;
    Ok((session, true))
}

/// Finishes the open session. A retry after a lost reply (the session is
/// already finished) returns it unchanged.
pub fn finish_session(
    connection: &mut Connection,
    finish: SessionFinish,
    now_ms: i64,
) -> Result<(Session, bool)> {
    let (id, expected) = (finish.id.clone(), finish.expected_revision);
    let values = clean(finish)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require(&transaction, &id)?;
    if current.ended_at.is_some() {
        return Ok((current, false));
    }
    check_revision(current.revision, expected)?;
    let topic = writable_topic(&transaction, &current.topic_id, "id")?;
    check_links(&transaction, &current, &values)?;
    let ended_at = now_ms.max(current.started_at);
    write(&transaction, &id, &values, Some(ended_at), now_ms)?;
    if !values.next_step.is_empty() && values.next_step != topic.next_step {
        // The topic's next step is an edited field: bump its revision so an
        // open edit form reloads instead of overwriting it.
        transaction.execute(
            "UPDATE learning_topics SET next_step = ?2, updated_at = ?3, revision = revision + 1
             WHERE id = ?1 AND revision < 9007199254740991",
            params![topic.id, values.next_step, now_ms],
        )?;
    }
    touch(&transaction, &topic.id, ended_at)?;
    for covered in &values.topic_ids {
        touch(&transaction, covered, ended_at)?;
    }
    record(
        &transaction,
        ActivityKind::LearningSessionCompleted,
        &id,
        Some(uuid(&id, "id")?),
        ended_at,
    )?;
    let session = require(&transaction, &id)?;
    transaction.commit()?;
    Ok((session, true))
}

/// Discards the open session (the user chose not to keep it). A finished
/// session is history and is never discarded. Missing is a no-op.
pub fn discard_session(connection: &mut Connection, discard: SessionDiscard) -> Result<bool> {
    uuid(&discard.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some(current) = read::session(&transaction, &discard.id)? else {
        return Ok(false);
    };
    if current.ended_at.is_some() {
        return Err(AppError::validation("id"));
    }
    check_revision(current.revision, discard.expected_revision)?;
    transaction.execute("DELETE FROM learning_sessions WHERE id = ?1", [&discard.id])?;
    transaction.commit()?;
    Ok(true)
}

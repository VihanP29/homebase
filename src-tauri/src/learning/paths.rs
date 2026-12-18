//! Structured paths: ordered collections of topics. A path shows each
//! topic's prerequisites and exercises from the topic itself, so nothing is
//! copied. The path's next topic is derived on read (`rules::path_next`).

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Deserialize;

use super::{check_revision, get_topic, long_text, read, text, uuid, PathSummary};
use crate::{AppError, ErrorCode, Result};

pub const MAX_PATH_TOPICS: usize = 100;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPath {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub topic_ids: Vec<String>,
}

/// Full replacement of a path's title, description and ordered topics.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PathEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub description: String,
    pub topic_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PathArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// Validates an ordered topic list. Topics already on the path may stay
/// even when archived; new ones must be active.
fn topic_list(connection: &Connection, ids: &[String], existing: &[String]) -> Result<()> {
    if ids.len() > MAX_PATH_TOPICS {
        return Err(AppError::validation("topicIds"));
    }
    let mut seen = HashSet::new();
    for id in ids {
        uuid(id, "topicIds")?;
        if !seen.insert(id.as_str()) {
            return Err(AppError::validation("topicIds"));
        }
        match get_topic(connection, id)? {
            Some(topic) if topic.archived_at.is_none() || existing.contains(id) => {}
            _ => return Err(AppError::validation("topicIds")),
        }
    }
    Ok(())
}

fn write_topics(
    transaction: &Transaction<'_>,
    path: &str,
    ids: &[String],
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "DELETE FROM learning_path_topics WHERE path_id = ?1",
        [path],
    )?;
    for (index, id) in ids.iter().enumerate() {
        transaction.execute(
            "INSERT INTO learning_path_topics (path_id, topic_id, position, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![path, id, i64::try_from(index).unwrap_or(i64::MAX), now_ms],
        )?;
    }
    Ok(())
}

type Row = (String, String, Option<i64>, i64);

fn row(connection: &Connection, id: &str) -> Result<Option<Row>> {
    Ok(connection
        .query_row(
            "SELECT title, description, archived_at, revision FROM learning_paths WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?)
}

pub fn create_path(
    connection: &mut Connection,
    new: NewPath,
    now_ms: i64,
) -> Result<(PathSummary, bool)> {
    uuid(&new.id, "id")?;
    let title = text(&new.title, 200, "title")?;
    let description = long_text(new.description, 2000, "description")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some((existing, ..)) = row(&transaction, &new.id)? {
        return if existing == title {
            Ok((read::path(&transaction, &new.id)?, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    topic_list(&transaction, &new.topic_ids, &[])?;
    let order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM learning_paths",
        [],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO learning_paths (id, title, description, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![new.id, title, description, order, now_ms],
    )?;
    write_topics(&transaction, &new.id, &new.topic_ids, now_ms)?;
    let path = read::path(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((path, true))
}

pub fn edit_path(
    connection: &mut Connection,
    edit: PathEdit,
    now_ms: i64,
) -> Result<(PathSummary, bool)> {
    uuid(&edit.id, "id")?;
    let title = text(&edit.title, 200, "title")?;
    let description = long_text(edit.description, 2000, "description")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (current_title, current_description, archived_at, revision) =
        row(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    check_revision(revision, edit.expected_revision)?;
    if archived_at.is_some() {
        return Err(AppError::validation("id"));
    }
    let existing = read::path_topic_ids(&transaction, &edit.id)?;
    topic_list(&transaction, &edit.topic_ids, &existing)?;
    if current_title == title && current_description == description && existing == edit.topic_ids {
        return Ok((read::path(&transaction, &edit.id)?, false));
    }
    transaction.execute(
        "UPDATE learning_paths SET title = ?2, description = ?3, updated_at = ?4,
             revision = revision + 1 WHERE id = ?1",
        params![edit.id, title, description, now_ms],
    )?;
    if existing != edit.topic_ids {
        write_topics(&transaction, &edit.id, &edit.topic_ids, now_ms)?;
    }
    let path = read::path(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((path, true))
}

pub fn set_path_archived(
    connection: &mut Connection,
    change: PathArchive,
    now_ms: i64,
) -> Result<(PathSummary, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (_, _, archived_at, revision) =
        row(&transaction, &change.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if archived_at.is_some() == change.archived {
        return Ok((read::path(&transaction, &change.id)?, false));
    }
    check_revision(revision, change.expected_revision)?;
    transaction.execute(
        "UPDATE learning_paths SET archived_at = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let path = read::path(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((path, true))
}

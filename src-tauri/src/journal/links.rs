//! Explicit typed links from an entry to a task, project, milestone, learning
//! topic, resource, calendar event or goal. Titles are resolved at read time
//! from the owning tables (read-only SQL); the Journal never copies them.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{text_enum, MAX_LINKS, MAX_QUERY_CHARS};
use crate::{tasks::uuid, AppError, Result};

text_enum!(TargetType {
    Task => "task",
    Project => "project",
    Milestone => "milestone",
    LearningTopic => "learning_topic",
    Resource => "resource",
    CalendarEvent => "calendar_event",
    Goal => "goal",
});

/// How many candidates of each type the link picker offers.
pub const TARGETS_PER_TYPE: usize = 6;

impl TargetType {
    /// The typed foreign-key column in `journal_entry_links`.
    fn column(self) -> &'static str {
        match self {
            Self::Task => "task_id",
            Self::Project => "project_id",
            Self::Milestone => "milestone_id",
            Self::LearningTopic => "learning_topic_id",
            Self::Resource => "resource_id",
            Self::CalendarEvent => "calendar_event_id",
            Self::Goal => "goal_id",
        }
    }

    /// `SELECT title, archived, context FROM … WHERE id = ?1`, plus the
    /// table's title expression and archive filter for the picker.
    fn source(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ) {
        // (table, title, archived expression, context expression, recency)
        match self {
            Self::Task => (
                "tasks",
                "title",
                "archived_at IS NOT NULL",
                "NULL",
                "updated_at",
            ),
            Self::Project => (
                "projects",
                "name",
                "archived_at IS NOT NULL",
                "NULL",
                "updated_at",
            ),
            Self::Milestone => (
                "milestones",
                "title",
                "archived_at IS NOT NULL",
                "project_id",
                "updated_at",
            ),
            Self::LearningTopic => (
                "learning_topics",
                "title",
                "archived_at IS NOT NULL",
                "NULL",
                "updated_at",
            ),
            Self::Resource => (
                "resources",
                "title",
                "archived_at IS NOT NULL",
                "NULL",
                "updated_at",
            ),
            Self::CalendarEvent => ("calendar_events", "title", "0", "start_date", "start_date"),
            Self::Goal => (
                "goals",
                "title",
                "archived_at IS NOT NULL",
                "NULL",
                "updated_at",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkInput {
    pub target_type: TargetType,
    pub target_id: String,
}

/// A stored link with its target's current title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryLink {
    pub id: String,
    pub target_type: TargetType,
    pub target_id: String,
    pub title: String,
    /// The target is archived (it opens read-only in its workspace).
    pub archived: bool,
    /// A milestone's project id, or a calendar event's start date.
    pub context: Option<String>,
}

/// A candidate for the link picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTarget {
    pub target_type: TargetType,
    pub target_id: String,
    pub title: String,
    pub context: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkTargetQuery {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub target_type: Option<TargetType>,
}

struct Resolved {
    title: String,
    archived: bool,
    context: Option<String>,
}

fn resolve(connection: &Connection, kind: TargetType, id: &str) -> Result<Option<Resolved>> {
    let (table, title, archived, context, _) = kind.source();
    Ok(connection
        .query_row(
            &format!("SELECT {title}, {archived}, {context} FROM {table} WHERE id = ?1"),
            [id],
            |row| {
                Ok(Resolved {
                    title: row.get(0)?,
                    archived: row.get::<_, i64>(1)? != 0,
                    context: row.get(2)?,
                })
            },
        )
        .optional()?)
}

pub(crate) fn of_entry(connection: &Connection, entry_id: &str) -> Result<Vec<EntryLink>> {
    let mut statement = connection.prepare(
        "SELECT id, target_type, target_id FROM journal_entry_links
         WHERE entry_id = ?1 ORDER BY position, id",
    )?;
    let rows = statement
        .query_map([entry_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                TargetType::parse(&row.get::<_, String>(1)?)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut links = Vec::with_capacity(rows.len());
    for (id, target_type, target_id) in rows {
        // The foreign key removes a link with its target, so it resolves.
        if let Some(resolved) = resolve(connection, target_type, &target_id)? {
            links.push(EntryLink {
                id,
                target_type,
                target_id,
                title: resolved.title,
                archived: resolved.archived,
                context: resolved.context,
            });
        }
    }
    Ok(links)
}

/// Replaces an entry's links in the caller's transaction. Kept links keep
/// their id; a newly added link must point at an existing, unarchived target.
/// Returns whether anything changed.
pub(crate) fn write(
    transaction: &Transaction<'_>,
    entry_id: &str,
    links: &[LinkInput],
    now_ms: i64,
) -> Result<bool> {
    if links.len() > MAX_LINKS {
        return Err(AppError::validation("links"));
    }
    let mut seen = std::collections::HashSet::new();
    for link in links {
        uuid(&link.target_id, "links")?;
        if !seen.insert(link) {
            return Err(AppError::validation("links"));
        }
    }
    let current: Vec<(String, TargetType, String, i64)> = {
        let mut statement = transaction.prepare(
            "SELECT id, target_type, target_id, position FROM journal_entry_links
             WHERE entry_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement
            .query_map([entry_id], |row| {
                Ok((
                    row.get(0)?,
                    TargetType::parse(&row.get::<_, String>(1)?)?,
                    row.get(2)?,
                    row.get(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let mut existing: HashMap<(TargetType, String), (String, i64)> = current
        .into_iter()
        .map(|(id, kind, target, position)| ((kind, target), (id, position)))
        .collect();
    let mut changed = false;
    let mut kept = Vec::new();
    for (position, link) in links.iter().enumerate() {
        let position = position as i64;
        let key = (link.target_type, link.target_id.clone());
        match existing.remove(&key) {
            Some((id, old)) => {
                if old != position {
                    changed = true;
                }
                kept.push((id, position));
            }
            None => {
                match resolve(transaction, link.target_type, &link.target_id)? {
                    Some(target) if !target.archived => {}
                    _ => return Err(AppError::validation("links")),
                }
                changed = true;
                kept.push((String::new(), position));
            }
        }
    }
    for (id, _) in existing.values() {
        transaction.execute("DELETE FROM journal_entry_links WHERE id = ?1", [id])?;
        changed = true;
    }
    for ((id, position), link) in kept.iter().zip(links) {
        if id.is_empty() {
            transaction.execute(
                &format!(
                    "INSERT INTO journal_entry_links (id, entry_id, target_type, target_id, {}, position, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6)",
                    link.target_type.column()
                ),
                params![
                    Uuid::new_v4().to_string(),
                    entry_id,
                    link.target_type.as_str(),
                    link.target_id,
                    position,
                    now_ms
                ],
            )?;
        } else {
            transaction.execute(
                "UPDATE journal_entry_links SET position = ?2 WHERE id = ?1 AND position <> ?2",
                params![id, position],
            )?;
        }
    }
    Ok(changed)
}

/// Escapes `%`, `_` and `\` for a `LIKE … ESCAPE '\'` pattern.
fn like_pattern(value: &str) -> String {
    let mut out = String::from("%");
    for character in value.chars() {
        if matches!(character, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(character);
    }
    out.push('%');
    out
}

/// Link picker candidates: unarchived targets whose title contains the query
/// (the most recent ones for an empty query), a few of each type.
pub fn link_targets(connection: &Connection, query: &LinkTargetQuery) -> Result<Vec<LinkTarget>> {
    let needle = query.query.trim();
    if needle.chars().count() > MAX_QUERY_CHARS {
        return Err(AppError::validation("query"));
    }
    let pattern = like_pattern(needle);
    let kinds: Vec<TargetType> = match query.target_type {
        Some(kind) => vec![kind],
        None => TargetType::ALL.to_vec(),
    };
    let mut out = Vec::new();
    for kind in kinds {
        let (table, title, archived, context, recency) = kind.source();
        let mut statement = connection.prepare(&format!(
            "SELECT id, {title}, {context} FROM {table}
             WHERE NOT ({archived}) AND {title} LIKE ?1 ESCAPE '\\'
             ORDER BY {recency} DESC, id LIMIT ?2"
        ))?;
        let rows = statement
            .query_map(params![pattern, TARGETS_PER_TYPE as i64], |row| {
                Ok(LinkTarget {
                    target_type: kind,
                    target_id: row.get(0)?,
                    title: row.get(1)?,
                    context: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        out.extend(rows);
    }
    Ok(out)
}

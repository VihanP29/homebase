//! Quick links: titled http(s) URLs in the user's order. URLs follow the
//! capture rules (absolute http or https, a host, no credentials, no
//! whitespace or control characters), the same rule `open_external_url`
//! enforces before anything is opened. The scheme is stored lowercase.

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{
    check_revision, required_text, same_set, Reorder, Revisioned, MAX_LINKS, MAX_LINK_TITLE_CHARS,
};
use crate::{capture::url, tasks::uuid, AppError, ErrorCode, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickLink {
    pub id: String,
    pub title: String,
    pub url: String,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLink {
    pub id: String,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub url: String,
}

/// Links from an older widget configuration, moved into the shared table.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinkImport {
    pub links: Vec<NewLink>,
}

/// An absolute http(s) URL as entered, with a lowercase scheme.
pub(super) fn web_url(value: &str) -> Result<(String, String)> {
    let parsed = url::parse(value).ok_or(AppError::validation("url"))?;
    let (scheme, rest) = parsed
        .original
        .split_once("://")
        .ok_or(AppError::validation("url"))?;
    Ok((
        format!("{}://{rest}", scheme.to_ascii_lowercase()),
        parsed.normalized,
    ))
}

const COLUMNS: &str = "id, title, url, sort_order, created_at, updated_at, revision";

fn from_row(row: &Row<'_>) -> rusqlite::Result<QuickLink> {
    Ok(QuickLink {
        id: row.get(0)?,
        title: row.get(1)?,
        url: row.get(2)?,
        sort_order: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        revision: row.get(6)?,
    })
}

fn get(connection: &Connection, id: &str) -> Result<Option<QuickLink>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM quick_links WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

fn require(connection: &Connection, id: &str) -> Result<QuickLink> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub(super) fn list(connection: &Connection) -> Result<Vec<QuickLink>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM quick_links ORDER BY sort_order, created_at, id"
    ))?;
    let rows = statement
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn insert(
    transaction: &Transaction<'_>,
    id: &str,
    title: &str,
    url: &str,
    now_ms: i64,
) -> Result<()> {
    let count: i64 =
        transaction.query_row("SELECT count(*) FROM quick_links", [], |row| row.get(0))?;
    if count >= MAX_LINKS {
        return Err(AppError::validation("limit"));
    }
    transaction.execute(
        "INSERT INTO quick_links (id, title, url, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, (SELECT coalesce(max(sort_order), 0) + 1 FROM quick_links), ?4, ?4)",
        params![id, title, url, now_ms],
    )?;
    Ok(())
}

/// Adds a link at the end. A retried create returns the original (`false`).
pub fn create_link(
    connection: &mut Connection,
    new: NewLink,
    now_ms: i64,
) -> Result<(QuickLink, bool)> {
    uuid(&new.id, "id")?;
    let title = required_text(&new.title, MAX_LINK_TITLE_CHARS, "title")?;
    let (address, _) = web_url(&new.url)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        return if existing.title == title && existing.url == address {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    insert(&transaction, &new.id, &title, &address, now_ms)?;
    let created = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_link(
    connection: &mut Connection,
    edit: LinkEdit,
    now_ms: i64,
) -> Result<(QuickLink, bool)> {
    uuid(&edit.id, "id")?;
    let title = required_text(&edit.title, MAX_LINK_TITLE_CHARS, "title")?;
    let (address, _) = web_url(&edit.url)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = get(&transaction, &edit.id)?;
    check_revision(
        current.as_ref().map(|link| link.revision),
        edit.expected_revision,
    )?;
    let current = current.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.title == title && current.url == address {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE quick_links SET title = ?2, url = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = ?1",
        params![edit.id, title, address, now_ms],
    )?;
    let updated = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((updated, true))
}

/// Deletes a link. Deleting one that no longer exists is a no-op (`false`).
pub fn delete_link(connection: &mut Connection, request: Revisioned) -> Result<bool> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match get(&transaction, &request.id)? {
        None => return Ok(false),
        Some(link) if link.revision != request.expected_revision => {
            return Err(AppError::new(ErrorCode::Conflict))
        }
        Some(_) => {}
    }
    transaction.execute("DELETE FROM quick_links WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(true)
}

/// Sets the order of all links. Order is not content: revisions stay.
pub fn reorder_links(connection: &mut Connection, order: Reorder) -> Result<bool> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = list(&transaction)?;
    let ids: Vec<String> = current.iter().map(|link| link.id.clone()).collect();
    if order.expected_ids != ids {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    same_set(&order.ids, &ids)?;
    if order.ids == ids {
        return Ok(false);
    }
    for (index, id) in order.ids.iter().enumerate() {
        transaction.execute(
            "UPDATE quick_links SET sort_order = ?2 WHERE id = ?1",
            params![id, index as i64 + 1],
        )?;
    }
    transaction.commit()?;
    Ok(true)
}

/// Moves links kept in an older widget configuration into the shared table.
/// Each input resolves to the existing link with the same id or the same
/// normalized URL, or to a new link, so a retried import (even with new ids)
/// never duplicates. Returns one link per input, in input order, and whether
/// anything was inserted. All or nothing.
pub fn import_links(
    connection: &mut Connection,
    import: LinkImport,
    now_ms: i64,
) -> Result<(Vec<QuickLink>, bool)> {
    if import.links.len() as i64 > MAX_LINKS {
        return Err(AppError::validation("links"));
    }
    let mut valid = Vec::with_capacity(import.links.len());
    for link in &import.links {
        uuid(&link.id, "id")?;
        let title = required_text(&link.title, MAX_LINK_TITLE_CHARS, "title")?;
        let (address, normalized) = web_url(&link.url)?;
        valid.push((link.id.clone(), title, address, normalized));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut known: Vec<(String, String)> = list(&transaction)?
        .into_iter()
        .filter_map(|link| {
            web_url(&link.url)
                .ok()
                .map(|(_, normalized)| (link.id, normalized))
        })
        .collect();
    let mut resolved = Vec::with_capacity(valid.len());
    let mut inserted = false;
    for (id, title, address, normalized) in valid {
        let existing = known
            .iter()
            .find(|(known_id, known_url)| *known_id == id || *known_url == normalized)
            .map(|(known_id, _)| known_id.clone());
        let id = match existing {
            Some(existing) => existing,
            None => {
                insert(&transaction, &id, &title, &address, now_ms)?;
                inserted = true;
                known.push((id.clone(), normalized));
                id
            }
        };
        resolved.push(require(&transaction, &id)?);
    }
    transaction.commit()?;
    Ok((resolved, inserted))
}

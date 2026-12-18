//! Resource collections on 017's `resource_collections` and
//! `collection_resources`. A collection is an ordered set: a resource is in
//! it at most once. Archived collections are read-only and keep their
//! members. Ordering and membership do not change the collection revision.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::require_active_resource;
use crate::{
    capture::{bump_guard, uuid},
    AppError, ErrorCode, Result,
};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_DESCRIPTION_CHARS: usize = 2000;
/// Upper bound for one ordering request.
pub const MAX_ORDER_IDS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub title: String,
    pub description: String,
    pub sort_order: i64,
    /// Members in collection order (archived resources included).
    pub resource_ids: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCollection {
    /// Client-generated so a retried create returns the same collection.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollectionEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollectionArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// Every active collection id, in the new order.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CollectionOrder {
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Membership {
    pub collection_id: String,
    pub resource_id: String,
}

/// Every member of the collection, in the new order.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemberOrder {
    pub collection_id: String,
    pub resource_ids: Vec<String>,
}

fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

fn description(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(AppError::validation("description"));
    }
    Ok(trimmed.to_owned())
}

/// Well-formed, unique, bounded ids.
fn id_set(ids: &[String], field: &'static str) -> Result<()> {
    if ids.len() > MAX_ORDER_IDS {
        return Err(AppError::validation(field));
    }
    let mut seen = HashSet::new();
    for id in ids {
        uuid(id, field)?;
        if !seen.insert(id.as_str()) {
            return Err(AppError::validation(field));
        }
    }
    Ok(())
}

fn same_set(current: &[String], given: &[String]) -> bool {
    let mut current: Vec<&str> = current.iter().map(String::as_str).collect();
    let mut given: Vec<&str> = given.iter().map(String::as_str).collect();
    current.sort_unstable();
    given.sort_unstable();
    current == given
}

const SELECT: &str = "SELECT id, title, description, sort_order, created_at, updated_at,
    archived_at, revision FROM resource_collections";

fn load(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Collection>> {
    let mut statement = connection.prepare(&format!(
        "{SELECT} {filter} ORDER BY archived_at IS NOT NULL, sort_order, title COLLATE NOCASE, id"
    ))?;
    let mut collections = statement
        .query_map(args, |row| {
            Ok(Collection {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                sort_order: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
                archived_at: row.get(6)?,
                revision: row.get(7)?,
                resource_ids: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if collections.is_empty() {
        return Ok(collections);
    }
    let wanted: HashSet<String> = collections.iter().map(|c| c.id.clone()).collect();
    let mut members: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT collection_id, resource_id FROM collection_resources
         ORDER BY collection_id, position, created_at, resource_id",
    )?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (collection, resource) = row?;
        if wanted.contains(&collection) {
            members.entry(collection).or_default().push(resource);
        }
    }
    for collection in &mut collections {
        collection.resource_ids = members.remove(&collection.id).unwrap_or_default();
    }
    Ok(collections)
}

pub fn list(connection: &Connection) -> Result<Vec<Collection>> {
    load(connection, "", &[])
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<Collection>> {
    uuid(id, "id")?;
    Ok(load(connection, "WHERE id = ?1", &[&id])?.pop())
}

pub fn require(connection: &Connection, id: &str) -> Result<Collection> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// The collection for a write: missing is `not_found`, archived `conflict`.
fn require_active(connection: &Connection, id: &str, field: &'static str) -> Result<Collection> {
    uuid(id, field)?;
    let collection = require(connection, id)?;
    if collection.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(collection)
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Collection> {
    let collection = require(transaction, id)?;
    if collection.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(collection.revision)?;
    Ok(collection)
}

/// Creates a collection at the end of the order. Idempotent: a retry with
/// the same id and fields returns the stored collection (`created: false`);
/// the same id with other fields is a conflict.
pub fn create(
    connection: &mut Connection,
    new: NewCollection,
    now_ms: i64,
) -> Result<(Collection, bool)> {
    uuid(&new.id, "id")?;
    let title = title(&new.title)?;
    let description = description(new.description.as_deref().unwrap_or_default())?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        if existing.title == title && existing.description == description {
            return Ok((existing, false));
        }
        return Err(AppError::new(ErrorCode::Conflict));
    }
    transaction.execute(
        "INSERT INTO resource_collections (id, title, description, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3,
             (SELECT coalesce(max(sort_order), 0) + 1 FROM resource_collections), ?4, ?4)",
        params![new.id, title, description, now_ms],
    )?;
    let collection = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((collection, true))
}

pub fn edit(
    connection: &mut Connection,
    edit: CollectionEdit,
    now_ms: i64,
) -> Result<(Collection, bool)> {
    uuid(&edit.id, "id")?;
    let title = title(&edit.title)?;
    let description = description(&edit.description)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let collection = current(&transaction, &edit.id, edit.expected_revision)?;
    if collection.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if collection.title == title && collection.description == description {
        return Ok((collection, false));
    }
    transaction.execute(
        "UPDATE resource_collections SET title = ?2, description = ?3, updated_at = ?4,
             revision = revision + 1 WHERE id = ?1",
        params![edit.id, title, description, now_ms],
    )?;
    let collection = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((collection, true))
}

/// Archives or restores. A restored collection returns to the end of the
/// order. Members are kept either way.
pub fn set_archived(
    connection: &mut Connection,
    change: CollectionArchive,
    now_ms: i64,
) -> Result<(Collection, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let collection = current(&transaction, &change.id, change.expected_revision)?;
    if collection.archived_at.is_some() == change.archived {
        return Ok((collection, false));
    }
    transaction.execute(
        "UPDATE resource_collections SET archived_at = ?2, updated_at = ?3, revision = revision + 1,
             sort_order = CASE WHEN ?2 IS NULL
                 THEN (SELECT coalesce(max(sort_order), 0) + 1 FROM resource_collections
                       WHERE archived_at IS NULL)
                 ELSE sort_order END
         WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let collection = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((collection, true))
}

/// Reorders the active collections. `ids` must name each active collection
/// exactly once; a stale list is a conflict.
pub fn reorder(connection: &mut Connection, order: CollectionOrder) -> Result<Vec<Collection>> {
    id_set(&order.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let active: Vec<String> = load(&transaction, "WHERE archived_at IS NULL", &[])?
        .into_iter()
        .map(|collection| collection.id)
        .collect();
    if !same_set(&active, &order.ids) {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    for (position, id) in order.ids.iter().enumerate() {
        transaction.execute(
            "UPDATE resource_collections SET sort_order = ?2 WHERE id = ?1",
            params![id, position as i64 + 1],
        )?;
    }
    let collections = list(&transaction)?;
    transaction.commit()?;
    Ok(collections)
}

/// Adds an active resource to the end of an active collection. Idempotent:
/// returns whether this call added it.
pub fn add(
    connection: &mut Connection,
    membership: Membership,
    now_ms: i64,
) -> Result<(Collection, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &membership.collection_id, "collectionId")?;
    require_active_resource(&transaction, &membership.resource_id, "resourceId")?;
    let added = transaction.execute(
        "INSERT INTO collection_resources (collection_id, resource_id, position, created_at)
         VALUES (?1, ?2,
             (SELECT coalesce(max(position), 0) + 1 FROM collection_resources WHERE collection_id = ?1),
             ?3)
         ON CONFLICT (collection_id, resource_id) DO NOTHING",
        params![membership.collection_id, membership.resource_id, now_ms],
    )? == 1;
    let collection = require(&transaction, &membership.collection_id)?;
    transaction.commit()?;
    Ok((collection, added))
}

/// Removes a resource (archived ones included) from an active collection.
/// Idempotent: returns whether this call removed it.
pub fn remove(connection: &mut Connection, membership: Membership) -> Result<(Collection, bool)> {
    uuid(&membership.resource_id, "resourceId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &membership.collection_id, "collectionId")?;
    let removed = transaction.execute(
        "DELETE FROM collection_resources WHERE collection_id = ?1 AND resource_id = ?2",
        params![membership.collection_id, membership.resource_id],
    )? == 1;
    let collection = require(&transaction, &membership.collection_id)?;
    transaction.commit()?;
    Ok((collection, removed))
}

/// Reorders the members of an active collection. `resourceIds` must name
/// each member exactly once; a stale list is a conflict.
pub fn reorder_members(connection: &mut Connection, order: MemberOrder) -> Result<Collection> {
    id_set(&order.resource_ids, "resourceIds")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let collection = require_active(&transaction, &order.collection_id, "collectionId")?;
    if !same_set(&collection.resource_ids, &order.resource_ids) {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    for (position, resource) in order.resource_ids.iter().enumerate() {
        transaction.execute(
            "UPDATE collection_resources SET position = ?3 WHERE collection_id = ?1 AND resource_id = ?2",
            params![order.collection_id, resource, position as i64 + 1],
        )?;
    }
    let collection = require(&transaction, &order.collection_id)?;
    transaction.commit()?;
    Ok(collection)
}

/// Collections a resource is in (for the resource inspector).
pub fn for_resource(connection: &Connection, resource_id: &str) -> Result<Vec<String>> {
    uuid(resource_id, "resourceId")?;
    let mut statement = connection.prepare(
        "SELECT c.id FROM collection_resources m JOIN resource_collections c ON c.id = m.collection_id
         WHERE m.resource_id = ?1 ORDER BY c.archived_at IS NOT NULL, c.sort_order, c.id",
    )?;
    let ids = statement
        .query_map([resource_id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// Whether a collection exists and is active (for board placement checks).
pub fn is_active(connection: &Connection, id: &str) -> Result<bool> {
    uuid(id, "collectionId")?;
    Ok(connection
        .query_row(
            "SELECT archived_at IS NULL FROM resource_collections WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

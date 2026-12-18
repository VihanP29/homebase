//! Explore writes. Every edit and state change checks a revision; creates
//! take a client id so a retry returns the original item. Viewing is
//! tracking only and never changes the revision.

use std::collections::HashSet;

use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    require, require_resource, title, validate, ArchiveChange, BookmarkChange, ExploreEdit,
    ExploreItem, NewExploreItem, State, StateChange, Valid,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::bump_guard,
    resources::{self, NewResource},
    tags,
    tasks::uuid,
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub item: ExploreItem,
    /// Whether this call inserted the item (false for a retried create).
    pub created: bool,
    /// The link was already in the Library; the item uses that resource.
    pub library_duplicate: bool,
}

/// Keep an item's link in the Library as well.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LibrarySave {
    pub id: String,
    pub expected_revision: i64,
    /// Client-generated id for the resource if a new one is needed.
    pub resource_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub item: ExploreItem,
    /// Whether a new Library resource was inserted.
    pub resource_created: bool,
    /// The link was already in the Library (possibly archived there).
    pub duplicate: bool,
}

pub(crate) fn write_tags(
    transaction: &Transaction<'_>,
    item_id: &str,
    names: &[String],
    now_ms: i64,
) -> Result<bool> {
    let mut ids = HashSet::new();
    for name in names {
        ids.insert(tags::ensure(transaction, name, now_ms)?.id);
    }
    let current: HashSet<String> = {
        let mut statement = transaction
            .prepare("SELECT tag_id FROM explore_item_tags WHERE explore_item_id = ?1")?;
        let rows = statement
            .query_map([item_id], |row| row.get(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        rows
    };
    if current == ids {
        return Ok(false);
    }
    for removed in current.difference(&ids) {
        transaction.execute(
            "DELETE FROM explore_item_tags WHERE explore_item_id = ?1 AND tag_id = ?2",
            params![item_id, removed],
        )?;
    }
    for added in ids.difference(&current) {
        transaction.execute(
            "INSERT INTO explore_item_tags (explore_item_id, tag_id, created_at) VALUES (?1, ?2, ?3)",
            params![item_id, added, now_ms],
        )?;
    }
    Ok(true)
}

/// Keeps a link in the Library through `resources::create_in`: the same URL
/// always resolves to the one existing resource. Returns `(id, created)`.
fn library_resource(
    transaction: &Transaction<'_>,
    resource_id: &str,
    url: &str,
    title: &str,
    now_ms: i64,
) -> Result<(String, bool)> {
    let result = resources::create_in(
        transaction,
        NewResource {
            id: resource_id.to_owned(),
            url: Some(url.to_owned()),
            attachment_id: None,
            title: Some(crate::capture::truncate(title, resources::MAX_TITLE_CHARS)),
            notes: None,
            content_type: None,
            tags: Vec::new(),
            project_id: None,
        },
        now_ms,
    )?;
    Ok((result.resource.id, result.created))
}

/// Inserts a validated item inside the caller's transaction (shared with the
/// Inbox conversion). The caller checked that `id` is new.
pub(crate) fn insert(
    transaction: &Transaction<'_>,
    id: &str,
    title: &str,
    category: super::Category,
    valid: &Valid,
    resource_id: Option<&str>,
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO explore_items (id, title, category, description, url, resource_id,
             image_attachment_id, estimated_minutes, cost_level, location, interest_level,
             setting, medium, energy, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
        params![
            id,
            title,
            category.as_str(),
            valid.description,
            valid.link.as_ref().map(|link| &link.original),
            resource_id,
            valid.image.as_ref().map(|image| &image.id),
            valid.estimated_minutes,
            valid.cost_level,
            valid.location,
            valid.interest_level,
            valid.setting.map(|value| value.as_str()),
            valid.medium.map(|value| value.as_str()),
            valid.energy.map(|value| value.as_str()),
            now_ms
        ],
    )?;
    write_tags(transaction, id, &valid.tags, now_ms)?;
    Ok(())
}

pub fn create(
    connection: &mut Connection,
    new: NewExploreItem,
    now_ms: i64,
) -> Result<CreateResult> {
    uuid(&new.id, "id")?;
    let title = title(&new.title)?;
    if let Some(id) = &new.library_resource_id {
        uuid(id, "libraryResourceId")?;
        if new.resource_id.is_some() {
            return Err(AppError::validation("libraryResourceId"));
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let valid = validate(&transaction, new.properties())?;
    if let Some(existing) = super::get(&transaction, &new.id)? {
        // A retried create after a lost reply; other content is a conflict.
        return if existing.title == title && existing.category == new.category {
            Ok(CreateResult {
                item: existing,
                created: false,
                library_duplicate: false,
            })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    if let Some(resource) = &new.resource_id {
        require_resource(&transaction, resource)?;
    }
    let (resource_id, library_duplicate) = match (&new.library_resource_id, &valid.link) {
        (Some(id), Some(link)) => {
            let (resource, created) =
                library_resource(&transaction, id, &link.original, &title, now_ms)?;
            (Some(resource), !created)
        }
        (Some(_), None) => return Err(AppError::validation("url")),
        (None, _) => (new.resource_id.clone(), false),
    };
    insert(
        &transaction,
        &new.id,
        &title,
        new.category,
        &valid,
        resource_id.as_deref(),
        now_ms,
    )?;
    let item = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok(CreateResult {
        item,
        created: true,
        library_duplicate,
    })
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<ExploreItem> {
    uuid(id, "id")?;
    let item = require(transaction, id)?;
    if item.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(item.revision)?;
    Ok(item)
}

/// An archived item is read-only until restored.
fn writable(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<ExploreItem> {
    let item = current(transaction, id, expected)?;
    if item.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(item)
}

pub fn edit(
    connection: &mut Connection,
    edit: ExploreEdit,
    now_ms: i64,
) -> Result<(ExploreItem, bool)> {
    uuid(&edit.id, "id")?;
    let title = title(&edit.title)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let valid = validate(&transaction, edit.properties())?;
    let item = writable(&transaction, &edit.id, edit.expected_revision)?;
    if edit.resource_id != item.resource_id {
        if let Some(resource) = &edit.resource_id {
            require_resource(&transaction, resource)?;
        }
    }
    let url = valid.link.as_ref().map(|link| link.original.clone());
    let image = valid.image.as_ref().map(|image| image.id.clone());
    let tags_changed = write_tags(&transaction, &edit.id, &valid.tags, now_ms)?;
    let fields_changed = item.title != title
        || item.category != edit.category
        || item.description != valid.description
        || item.url != url
        || item.resource_id != edit.resource_id
        || item.image.as_ref().map(|image| &image.id) != image.as_ref()
        || item.estimated_minutes != valid.estimated_minutes
        || item.cost_level != valid.cost_level
        || item.location != valid.location
        || item.interest_level != valid.interest_level
        || item.setting != valid.setting
        || item.medium != valid.medium
        || item.energy != valid.energy;
    if !fields_changed && !tags_changed {
        return Ok((item, false));
    }
    transaction.execute(
        "UPDATE explore_items SET title = ?2, category = ?3, description = ?4, url = ?5,
             resource_id = ?6, image_attachment_id = ?7, estimated_minutes = ?8, cost_level = ?9,
             location = ?10, interest_level = ?11, setting = ?12, medium = ?13, energy = ?14,
             updated_at = ?15, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            title,
            edit.category.as_str(),
            valid.description,
            url,
            edit.resource_id,
            image,
            valid.estimated_minutes,
            valid.cost_level,
            valid.location,
            valid.interest_level,
            valid.setting.map(|value| value.as_str()),
            valid.medium.map(|value| value.as_str()),
            valid.energy.map(|value| value.as_str()),
            now_ms
        ],
    )?;
    let item = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((item, true))
}

pub fn set_bookmarked(
    connection: &mut Connection,
    change: BookmarkChange,
    now_ms: i64,
) -> Result<(ExploreItem, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = writable(&transaction, &change.id, change.expected_revision)?;
    if item.bookmarked_at.is_some() == change.bookmarked {
        return Ok((item, false));
    }
    transaction.execute(
        "UPDATE explore_items SET bookmarked_at = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.bookmarked.then_some(now_ms), now_ms],
    )?;
    let item = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((item, true))
}

/// Marks an item experienced (history row and activity) or revisits an
/// experienced item (back to saved; its experience history is kept).
pub fn set_state(
    connection: &mut Connection,
    change: StateChange,
    now_ms: i64,
) -> Result<(ExploreItem, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = writable(&transaction, &change.id, change.expected_revision)?;
    if item.state == change.state {
        return Ok((item, false));
    }
    let experienced = change.state == State::Experienced;
    transaction.execute(
        "UPDATE explore_items SET state = ?2, experienced_at = ?3, updated_at = ?4,
             revision = revision + 1
         WHERE id = ?1",
        params![
            change.id,
            change.state.as_str(),
            experienced.then_some(now_ms),
            now_ms
        ],
    )?;
    if experienced {
        transaction.execute(
            "INSERT INTO explore_experiences (id, explore_item_id, experienced_at) VALUES (?1, ?2, ?3)",
            params![Uuid::new_v4().to_string(), change.id, now_ms],
        )?;
        activity::record(
            &transaction,
            Activity {
                kind: ActivityKind::ExploreExperienced,
                entity_id: uuid(&change.id, "id")?,
                area_id: None,
                occurred_at_ms: now_ms,
                operation_id: None,
            },
        )?;
    }
    let item = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((item, true))
}

/// Archives (dismisses) or restores. Archived items keep every property,
/// tag, link and conversion.
pub fn set_archived(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(ExploreItem, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = current(&transaction, &change.id, change.expected_revision)?;
    if item.archived_at.is_some() == change.archived {
        return Ok((item, false));
    }
    transaction.execute(
        "UPDATE explore_items SET archived_at = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let item = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((item, true))
}

/// Records that the user looked at the item. Tracking only: no revision or
/// `updated_at` change, so it never conflicts with an edit in progress.
pub fn record_viewed(connection: &mut Connection, id: &str, now_ms: i64) -> Result<ExploreItem> {
    uuid(id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if transaction.execute(
        "UPDATE explore_items SET last_viewed_at = ?2 WHERE id = ?1",
        params![id, now_ms],
    )? != 1
    {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    let item = require(&transaction, id)?;
    transaction.commit()?;
    Ok(item)
}

/// Keeps the item's link in the Library and links the item to that
/// resource. A URL already in the Library reuses its resource.
pub fn save_to_library(
    connection: &mut Connection,
    save: LibrarySave,
    now_ms: i64,
) -> Result<SaveResult> {
    uuid(&save.resource_id, "resourceId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = super::get(&transaction, &save.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if item.resource_id.is_some() {
        // Already linked (or a retry after a lost reply): nothing to do.
        return Ok(SaveResult {
            item,
            resource_created: false,
            duplicate: false,
        });
    }
    let item = writable(&transaction, &save.id, save.expected_revision)?;
    let url = item.url.clone().ok_or(AppError::validation("url"))?;
    let (resource, created) =
        library_resource(&transaction, &save.resource_id, &url, &item.title, now_ms)?;
    transaction.execute(
        "UPDATE explore_items SET resource_id = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![save.id, resource, now_ms],
    )?;
    let item = require(&transaction, &save.id)?;
    transaction.commit()?;
    Ok(SaveResult {
        item,
        resource_created: created,
        duplicate: !created,
    })
}

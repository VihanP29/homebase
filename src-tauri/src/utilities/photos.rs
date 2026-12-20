//! Personal photos for the photos widget. The image itself is a managed
//! attachment the user uploaded through the existing upload flow
//! (`upload_attachment`); a photo row references it (RESTRICT) with a caption
//! and an order. Removing a photo deletes only the row, so the attachment
//! becomes an ordinary orphan that startup cleanup removes later.

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{
    attachment_of, check_revision, optional_text, same_set, Reorder, Revisioned, MAX_CAPTION_CHARS,
    MAX_PHOTOS,
};
use crate::{capture::attachments::Attachment, tasks::uuid, AppError, ErrorCode, Result};

/// Image types the webview can show (as sniffed by the attachment store).
const IMAGE_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub id: String,
    pub attachment: Attachment,
    pub caption: String,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPhoto {
    pub id: String,
    pub attachment_id: String,
    #[serde(default)]
    pub caption: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhotoEdit {
    pub id: String,
    pub expected_revision: i64,
    pub caption: String,
}

struct Stored {
    id: String,
    attachment_id: String,
    caption: String,
    sort_order: i64,
    created_at: i64,
    updated_at: i64,
    revision: i64,
}

const COLUMNS: &str = "id, attachment_id, caption, sort_order, created_at, updated_at, revision";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Stored> {
    Ok(Stored {
        id: row.get(0)?,
        attachment_id: row.get(1)?,
        caption: row.get(2)?,
        sort_order: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        revision: row.get(6)?,
    })
}

fn resolve(connection: &Connection, stored: Stored) -> Result<Photo> {
    Ok(Photo {
        attachment: attachment_of(connection, &stored.attachment_id)?,
        id: stored.id,
        caption: stored.caption,
        sort_order: stored.sort_order,
        created_at: stored.created_at,
        updated_at: stored.updated_at,
        revision: stored.revision,
    })
}

fn get(connection: &Connection, id: &str) -> Result<Option<Photo>> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM utility_photos WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?
        .map(|stored| resolve(connection, stored))
        .transpose()
}

fn require(connection: &Connection, id: &str) -> Result<Photo> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub(super) fn list(connection: &Connection) -> Result<Vec<Photo>> {
    let stored = {
        let mut statement = connection.prepare(&format!(
            "SELECT {COLUMNS} FROM utility_photos ORDER BY sort_order, created_at, id"
        ))?;
        let rows = statement
            .query_map([], from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    stored
        .into_iter()
        .map(|row| resolve(connection, row))
        .collect()
}

/// Adds an uploaded image at the end. A retried create returns the original
/// (`false`). The attachment must exist, be an image and not already be a
/// photo (field `attachmentId`).
pub fn create_photo(
    connection: &mut Connection,
    new: NewPhoto,
    now_ms: i64,
) -> Result<(Photo, bool)> {
    uuid(&new.id, "id")?;
    uuid(&new.attachment_id, "attachmentId")?;
    let caption = optional_text(&new.caption, MAX_CAPTION_CHARS, "caption")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        return if existing.attachment.id == new.attachment_id && existing.caption == caption {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let attachment = attachment_of(&transaction, &new.attachment_id).map_err(|error| {
        if error.code == ErrorCode::NotFound {
            AppError::validation("attachmentId")
        } else {
            error
        }
    })?;
    if !IMAGE_TYPES.contains(&attachment.mime_type.as_str()) {
        return Err(AppError::validation("attachmentId"));
    }
    let used: i64 = transaction.query_row(
        "SELECT count(*) FROM utility_photos WHERE attachment_id = ?1",
        [&new.attachment_id],
        |row| row.get(0),
    )?;
    if used > 0 {
        return Err(AppError::validation("attachmentId"));
    }
    let count: i64 =
        transaction.query_row("SELECT count(*) FROM utility_photos", [], |row| row.get(0))?;
    if count >= MAX_PHOTOS {
        return Err(AppError::validation("limit"));
    }
    transaction.execute(
        "INSERT INTO utility_photos (id, attachment_id, caption, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, (SELECT coalesce(max(sort_order), 0) + 1 FROM utility_photos), ?4, ?4)",
        params![new.id, new.attachment_id, caption, now_ms],
    )?;
    let created = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_photo(
    connection: &mut Connection,
    edit: PhotoEdit,
    now_ms: i64,
) -> Result<(Photo, bool)> {
    uuid(&edit.id, "id")?;
    let caption = optional_text(&edit.caption, MAX_CAPTION_CHARS, "caption")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = get(&transaction, &edit.id)?;
    check_revision(
        current.as_ref().map(|photo| photo.revision),
        edit.expected_revision,
    )?;
    let current = current.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.caption == caption {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE utility_photos SET caption = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![edit.id, caption, now_ms],
    )?;
    let updated = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((updated, true))
}

/// Removes a photo row (the attachment is left for orphan cleanup). Removing
/// one that no longer exists is a no-op (`false`).
pub fn delete_photo(connection: &mut Connection, request: Revisioned) -> Result<bool> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let revision: Option<i64> = transaction
        .query_row(
            "SELECT revision FROM utility_photos WHERE id = ?1",
            [&request.id],
            |row| row.get(0),
        )
        .optional()?;
    match revision {
        None => return Ok(false),
        Some(revision) if revision != request.expected_revision => {
            return Err(AppError::new(ErrorCode::Conflict))
        }
        Some(_) => {}
    }
    transaction.execute("DELETE FROM utility_photos WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(true)
}

/// Sets the order of all photos. Order is not content: revisions stay.
pub fn reorder_photos(connection: &mut Connection, order: Reorder) -> Result<bool> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let ids: Vec<String> = {
        let mut statement = transaction
            .prepare("SELECT id FROM utility_photos ORDER BY sort_order, created_at, id")?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    if order.expected_ids != ids {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    same_set(&order.ids, &ids)?;
    if order.ids == ids {
        return Ok(false);
    }
    for (index, id) in order.ids.iter().enumerate() {
        transaction.execute(
            "UPDATE utility_photos SET sort_order = ?2 WHERE id = ?1",
            params![id, index as i64 + 1],
        )?;
    }
    transaction.commit()?;
    Ok(true)
}

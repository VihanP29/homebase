//! Utility widget data (M6 Agent V, PROJECT_BRIEF §21 "Additional utility
//! widgets"). `031_utilities.sql` adds countdowns (events, travel and yearly
//! birthdays), personal photos backed by managed attachments, and quick links.
//!
//! The widgets themselves (world clocks, countdowns, birthdays, photos, quick
//! links, note, custom task list and board shortcuts) live in the UI and keep
//! only ids in their configuration; these rows are the shared records. Every
//! edit checks a revision, every create takes a client id so a retry returns
//! the original row, and nothing here records activity or touches the network.

mod countdowns;
mod links;
mod photos;
#[cfg(test)]
mod tests;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::{capture::attachments::Attachment, AppError, ErrorCode, Result};

pub use countdowns::{
    archive_countdown, create_countdown, delete_countdown, edit_countdown, next_occurrence,
    Countdown, CountdownEdit, CountdownKind, NewCountdown, Next,
};
pub use links::{
    create_link, delete_link, edit_link, import_links, reorder_links, LinkEdit, LinkImport,
    NewLink, QuickLink,
};
pub use photos::{
    create_photo, delete_photo, edit_photo, reorder_photos, NewPhoto, Photo, PhotoEdit,
};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_NOTES_CHARS: usize = 2000;
pub const MAX_CAPTION_CHARS: usize = 200;
pub const MAX_LINK_TITLE_CHARS: usize = 60;
/// Active (not archived) countdowns, all kinds together.
pub const MAX_COUNTDOWNS: i64 = 500;
pub const MAX_PHOTOS: i64 = 60;
pub const MAX_LINKS: i64 = 100;

/// Everything the utility widgets read, in one cached query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Active countdowns by next occurrence (passed ones last), then
    /// archived ones, most recently changed first.
    pub countdowns: Vec<Countdown>,
    /// In the user's order.
    pub photos: Vec<Photo>,
    /// In the user's order.
    pub links: Vec<QuickLink>,
}

pub fn overview(connection: &Connection, now_ms: i64) -> Result<Overview> {
    Ok(Overview {
        countdowns: countdowns::list(connection, now_ms)?,
        photos: photos::list(connection)?,
        links: links::list(connection)?,
    })
}

/// An item plus the revision the caller last saw.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revisioned {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveChange {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// The complete set of photo or link ids in their new order.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reorder {
    pub ids: Vec<String>,
}

/// Trimmed, non-empty text of at most `max` characters.
pub(crate) fn required_text(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

/// Trimmed text of at most `max` characters (may be empty).
pub(crate) fn optional_text(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

/// Checks the caller's revision; a missing row is `NotFound`.
pub(crate) fn check_revision(current: Option<i64>, expected: i64) -> Result<i64> {
    match current {
        None => Err(AppError::new(ErrorCode::NotFound)),
        Some(revision) if revision != expected => Err(AppError::new(ErrorCode::Conflict)),
        Some(revision) => {
            crate::capture::bump_guard(revision)?;
            Ok(revision)
        }
    }
}

/// `ids` must be exactly `existing` (no duplicates, nothing missing).
pub(crate) fn same_set(ids: &[String], existing: &[String]) -> Result<()> {
    let mut wanted: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut have: Vec<&str> = existing.iter().map(String::as_str).collect();
    wanted.sort_unstable();
    have.sort_unstable();
    let unique = wanted.windows(2).all(|pair| pair[0] != pair[1]);
    if !unique || wanted != have {
        return Err(AppError::validation("ids"));
    }
    Ok(())
}

/// Checks the tables, checks and indexes `031_utilities.sql` introduced.
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, title, kind, target_date, target_time, timezone, repeats_yearly, notes,
                created_at, updated_at, archived_at, revision FROM countdowns LIMIT 0",
        "SELECT id, attachment_id, caption, sort_order, created_at, updated_at, revision
         FROM utility_photos LIMIT 0",
        "SELECT id, title, url, sort_order, created_at, updated_at, revision FROM quick_links LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let indexes: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type = 'index' AND name IN
             ('countdowns_active_by_kind', 'utility_photos_by_order', 'quick_links_by_order')",
        [],
        |row| row.get(0),
    )?;
    // The photo foreign key must keep attachments (RESTRICT), never cascade.
    let restrict: i64 = connection.query_row(
        "SELECT count(*) FROM pragma_foreign_key_list('utility_photos')
         WHERE \"table\" = 'attachments' AND \"from\" = 'attachment_id' AND on_delete = 'RESTRICT'",
        [],
        |row| row.get(0),
    )?;
    if indexes != 3 || restrict != 1 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

/// The attachment of a photo, resolved at read time.
pub(crate) fn attachment_of(connection: &Connection, id: &str) -> Result<Attachment> {
    connection
        .query_row(
            "SELECT id, original_name, mime_type, byte_size, created_at FROM attachments WHERE id = ?1",
            [id],
            |row| {
                Ok(Attachment {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    mime_type: row.get(2)?,
                    byte_size: row.get(3)?,
                    created_at: row.get(4)?,
                })
            },
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => AppError::new(ErrorCode::NotFound),
            other => other.into(),
        })
}

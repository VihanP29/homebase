//! Manual timeline entries: client ids for creates, revision checks for
//! edits and deletes, and an explicit confirmation before a delete.

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{Entry, Privacy, MAX_NOTE_CHARS, MAX_TITLE_CHARS};
use crate::{tasks::uuid, time, AppError, ErrorCode, Result};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEntry {
    /// Client-generated so a retried create returns the same entry.
    pub id: String,
    pub local_date: String,
    #[serde(default)]
    pub local_time: Option<String>,
    pub title: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub area_id: Option<String>,
    /// Private unless the user chooses otherwise.
    #[serde(default = "private")]
    pub privacy: Privacy,
}

const fn private() -> Privacy {
    Privacy::Private
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntryEdit {
    pub id: String,
    pub expected_revision: i64,
    pub local_date: String,
    #[serde(default)]
    pub local_time: Option<String>,
    pub title: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub area_id: Option<String>,
    pub privacy: Privacy,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntryDelete {
    pub id: String,
    pub expected_revision: i64,
    /// Must be true: deleting is permanent.
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryResult {
    pub entry: Entry,
    /// False when a retried create found the entry already saved.
    pub created: bool,
}

pub(crate) fn from_row(row: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?,
        local_date: row.get(1)?,
        local_time: row.get(2)?,
        title: row.get(3)?,
        note: row.get(4)?,
        area_id: row.get(5)?,
        privacy: Privacy::parse(&row.get::<_, String>(6)?)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        revision: row.get(9)?,
    })
}

pub fn get_entry(connection: &Connection, id: &str) -> Result<Option<Entry>> {
    uuid(id, "id")?;
    Ok(connection
        .query_row(
            "SELECT id, local_date, local_time, title, note, area_id, privacy, created_at, updated_at,
                    revision FROM timeline_entries WHERE id = ?1",
            [id],
            from_row,
        )
        .optional()?)
}

struct Valid {
    local_date: String,
    local_time: Option<String>,
    title: String,
    note: String,
    area_id: Option<String>,
}

fn validate(
    connection: &Connection,
    local_date: &str,
    local_time: Option<&str>,
    title: &str,
    note: &str,
    area_id: Option<&str>,
) -> Result<Valid> {
    time::date(local_date, "localDate")?;
    let local_time = match local_time.map(str::trim) {
        None | Some("") => None,
        Some(wall) => Some(time::format_time(time::wall_time(wall, "localTime")?)),
    };
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation("title"));
    }
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(AppError::validation("note"));
    }
    if let Some(area) = area_id {
        uuid(area, "areaId")?;
        let active: bool = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM areas WHERE id = ?1 AND archived_at IS NULL)",
            [area],
            |row| row.get(0),
        )?;
        if !active {
            return Err(AppError::validation("areaId"));
        }
    }
    Ok(Valid {
        local_date: local_date.to_owned(),
        local_time,
        title: title.to_owned(),
        note: note.to_owned(),
        area_id: area_id.map(str::to_owned),
    })
}

pub fn create_entry(
    connection: &mut Connection,
    new: NewEntry,
    now_ms: i64,
) -> Result<EntryResult> {
    uuid(&new.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get_entry(&transaction, &new.id)? {
        // A retry of the same create returns the saved entry.
        transaction.commit()?;
        return Ok(EntryResult {
            entry: existing,
            created: false,
        });
    }
    let valid = validate(
        &transaction,
        &new.local_date,
        new.local_time.as_deref(),
        &new.title,
        &new.note,
        new.area_id.as_deref(),
    )?;
    transaction.execute(
        "INSERT INTO timeline_entries (id, local_date, local_time, title, note, area_id, privacy,
             created_at, updated_at, revision)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, 0)",
        params![
            new.id,
            valid.local_date,
            valid.local_time,
            valid.title,
            valid.note,
            valid.area_id,
            new.privacy.as_str(),
            now_ms
        ],
    )?;
    let entry = get_entry(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(EntryResult {
        entry,
        created: true,
    })
}

pub fn edit_entry(
    connection: &mut Connection,
    edit: EntryEdit,
    now_ms: i64,
) -> Result<(Entry, bool)> {
    uuid(&edit.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = get_entry(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let valid = validate(
        &transaction,
        &edit.local_date,
        edit.local_time.as_deref(),
        &edit.title,
        &edit.note,
        edit.area_id.as_deref(),
    )?;
    let unchanged = current.local_date == valid.local_date
        && current.local_time == valid.local_time
        && current.title == valid.title
        && current.note == valid.note
        && current.area_id == valid.area_id
        && current.privacy == edit.privacy;
    if unchanged {
        transaction.commit()?;
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE timeline_entries SET local_date = ?2, local_time = ?3, title = ?4, note = ?5,
             area_id = ?6, privacy = ?7, updated_at = ?8, revision = revision + 1
         WHERE id = ?1 AND revision = ?9",
        params![
            edit.id,
            valid.local_date,
            valid.local_time,
            valid.title,
            valid.note,
            valid.area_id,
            edit.privacy.as_str(),
            now_ms,
            current.revision
        ],
    )?;
    let entry = get_entry(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((entry, true))
}

pub fn delete_entry(connection: &mut Connection, request: EntryDelete) -> Result<()> {
    uuid(&request.id, "id")?;
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current =
        get_entry(&transaction, &request.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.revision != request.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    transaction.execute(
        "DELETE FROM timeline_entries WHERE id = ?1 AND revision = ?2",
        params![request.id, current.revision],
    )?;
    transaction.commit()?;
    Ok(())
}

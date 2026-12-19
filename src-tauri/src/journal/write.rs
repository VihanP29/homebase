//! Journal entry writes. Creates take a client id so a retry returns the
//! original entry; every edit, archive and delete checks a revision. Related
//! rows (tags, attachments, links) change in the same transaction.

use std::collections::HashSet;

use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::Serialize;

use super::{
    attachment_list, body, links, local_date, require, scale, title, ArchiveChange, DeleteRequest,
    Entry, EntryEdit, NewEntry,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{bump_guard, Attachment},
    tags,
    tasks::uuid,
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub entry: Entry,
    /// Whether this call inserted the entry (false for a retried create).
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub id: String,
    pub deleted: bool,
}

fn write_tags(
    transaction: &Transaction<'_>,
    entry_id: &str,
    names: &[String],
    now_ms: i64,
) -> Result<bool> {
    let names: Vec<String> = tags::normalize_set(names)?
        .into_iter()
        .map(|(display, _)| display)
        .collect();
    let mut ids = HashSet::new();
    for name in &names {
        ids.insert(tags::ensure(transaction, name, now_ms)?.id);
    }
    let current: HashSet<String> = {
        let mut statement =
            transaction.prepare("SELECT tag_id FROM journal_entry_tags WHERE entry_id = ?1")?;
        let rows = statement
            .query_map([entry_id], |row| row.get(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        rows
    };
    if current == ids {
        return Ok(false);
    }
    for removed in current.difference(&ids) {
        transaction.execute(
            "DELETE FROM journal_entry_tags WHERE entry_id = ?1 AND tag_id = ?2",
            params![entry_id, removed],
        )?;
    }
    for added in ids.difference(&current) {
        transaction.execute(
            "INSERT INTO journal_entry_tags (entry_id, tag_id, created_at) VALUES (?1, ?2, ?3)",
            params![entry_id, added, now_ms],
        )?;
    }
    Ok(true)
}

fn write_attachments(
    transaction: &Transaction<'_>,
    entry_id: &str,
    wanted: &[Attachment],
    now_ms: i64,
) -> Result<bool> {
    let current: Vec<String> = {
        let mut statement = transaction.prepare(
            "SELECT attachment_id FROM journal_entry_attachments WHERE entry_id = ?1
             ORDER BY position, attachment_id",
        )?;
        let rows = statement
            .query_map([entry_id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let wanted_ids: Vec<&str> = wanted.iter().map(|a| a.id.as_str()).collect();
    if current
        .iter()
        .map(String::as_str)
        .eq(wanted_ids.iter().copied())
    {
        return Ok(false);
    }
    let keep: HashSet<&str> = wanted_ids.iter().copied().collect();
    for removed in current.iter().filter(|id| !keep.contains(id.as_str())) {
        transaction.execute(
            "DELETE FROM journal_entry_attachments WHERE entry_id = ?1 AND attachment_id = ?2",
            params![entry_id, removed],
        )?;
    }
    for (position, id) in wanted_ids.iter().enumerate() {
        transaction.execute(
            "INSERT INTO journal_entry_attachments (entry_id, attachment_id, position, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (entry_id, attachment_id) DO UPDATE SET position = excluded.position",
            params![entry_id, id, position as i64, now_ms],
        )?;
    }
    Ok(true)
}

pub fn create(connection: &mut Connection, new: NewEntry, now_ms: i64) -> Result<CreateResult> {
    let entry_uuid = uuid(&new.id, "id")?;
    let date = local_date(&new.local_date, "localDate")?;
    let title = title(new.title.as_deref())?;
    body(&new.body)?;
    let mood = scale(new.mood, "mood")?;
    let energy = scale(new.energy, "energy")?;
    tags::normalize_set(&new.tags)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = super::get(&transaction, &new.id)? {
        // A retried create after a lost reply; other content is a conflict.
        return if existing.local_date == date && existing.entry_type == new.entry_type {
            Ok(CreateResult {
                entry: existing,
                created: false,
            })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let attachments = attachment_list(&transaction, &new.attachment_ids)?;
    transaction.execute(
        "INSERT INTO journal_entries (id, local_date, entry_type, title, body, mood, energy, privacy,
             allow_rediscovery, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            new.id,
            date,
            new.entry_type.as_str(),
            title,
            new.body,
            mood,
            energy,
            new.privacy.as_str(),
            new.allow_rediscovery as i64,
            now_ms
        ],
    )?;
    write_tags(&transaction, &new.id, &new.tags, now_ms)?;
    write_attachments(&transaction, &new.id, &attachments, now_ms)?;
    links::write(&transaction, &new.id, &new.links, now_ms)?;
    // No text and no metadata: the timeline resolves a generic title.
    activity::record(
        &transaction,
        Activity {
            kind: ActivityKind::JournalEntryCreated,
            entity_id: entry_uuid,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(entry_uuid),
        },
    )?;
    let entry = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok(CreateResult {
        entry,
        created: true,
    })
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Entry> {
    uuid(id, "id")?;
    let entry = require(transaction, id)?;
    if entry.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(entry.revision)?;
    Ok(entry)
}

fn bump(transaction: &Transaction<'_>, id: &str, now_ms: i64) -> Result<()> {
    transaction.execute(
        "UPDATE journal_entries SET revision = revision + 1, updated_at = ?2 WHERE id = ?1",
        params![id, now_ms],
    )?;
    Ok(())
}

/// Full replacement of the editable fields. An archived entry is read-only
/// until restored. Returns the entry and whether anything changed.
pub fn edit(connection: &mut Connection, edit: EntryEdit, now_ms: i64) -> Result<(Entry, bool)> {
    uuid(&edit.id, "id")?;
    let date = local_date(&edit.local_date, "localDate")?;
    let title = title(edit.title.as_deref())?;
    body(&edit.body)?;
    let mood = scale(edit.mood, "mood")?;
    let energy = scale(edit.energy, "energy")?;
    tags::normalize_set(&edit.tags)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let entry = current(&transaction, &edit.id, edit.expected_revision)?;
    if entry.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let attachments = attachment_list(&transaction, &edit.attachment_ids)?;
    let fields_changed = entry.local_date != date
        || entry.entry_type != edit.entry_type
        || entry.title != title
        || entry.body != edit.body
        || entry.mood != mood
        || entry.energy != energy
        || entry.privacy != edit.privacy
        || entry.allow_rediscovery != edit.allow_rediscovery;
    let tags_changed = write_tags(&transaction, &edit.id, &edit.tags, now_ms)?;
    let attachments_changed = write_attachments(&transaction, &edit.id, &attachments, now_ms)?;
    let links_changed = links::write(&transaction, &edit.id, &edit.links, now_ms)?;
    if !(fields_changed || tags_changed || attachments_changed || links_changed) {
        return Ok((entry, false));
    }
    transaction.execute(
        "UPDATE journal_entries SET local_date = ?2, entry_type = ?3, title = ?4, body = ?5,
             mood = ?6, energy = ?7, privacy = ?8, allow_rediscovery = ?9
         WHERE id = ?1",
        params![
            edit.id,
            date,
            edit.entry_type.as_str(),
            title,
            edit.body,
            mood,
            energy,
            edit.privacy.as_str(),
            edit.allow_rediscovery as i64
        ],
    )?;
    bump(&transaction, &edit.id, now_ms)?;
    let entry = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((entry, true))
}

/// Archives or restores an entry. Archiving keeps everything.
pub fn set_archived(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Entry, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let entry = current(&transaction, &change.id, change.expected_revision)?;
    if entry.archived_at.is_some() == change.archived {
        return Ok((entry, false));
    }
    transaction.execute(
        "UPDATE journal_entries SET archived_at = ?2 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms)],
    )?;
    bump(&transaction, &change.id, now_ms)?;
    let entry = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((entry, true))
}

/// Permanently deletes an entry with its tags, links and attachment
/// references (the files become orphans that cleanup removes later). A weekly
/// review that saved its reflection here keeps the review (022's SET NULL).
/// The activity event stays, textless; the timeline shows it as deleted.
pub fn delete(connection: &mut Connection, request: DeleteRequest) -> Result<DeleteResult> {
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    current(&transaction, &request.id, request.expected_revision)?;
    let deleted =
        transaction.execute("DELETE FROM journal_entries WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(DeleteResult {
        id: request.id,
        deleted: deleted == 1,
    })
}

//! Standalone notes: plain Markdown text with privacy, archive and
//! attachments. Shared by the Notes workspace, note widgets and conversion.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{attachments, bump_guard, uuid, Attachment, Privacy};
use crate::{AppError, ErrorCode, Result};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_BODY_CHARS: usize = 100_000;
pub const MAX_ATTACHMENTS_PER_NOTE: i64 = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: Option<String>,
    pub body: String,
    pub privacy: Privacy,
    pub attachments: Vec<Attachment>,
    /// The Inbox capture this note was converted from, if any.
    pub source_item_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewNote {
    /// Client-generated so a retried create returns the same note.
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub privacy: Privacy,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: Option<String>,
    pub body: String,
    pub privacy: Privacy,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteAttach {
    pub id: String,
    pub expected_revision: i64,
    pub attachment_id: String,
}

fn title(value: Option<String>) -> Result<Option<String>> {
    let Some(value) = value else { return Ok(None) };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation("title"));
    }
    Ok(Some(trimmed.to_owned()))
}

fn body(value: String) -> Result<String> {
    if value.chars().count() > MAX_BODY_CHARS {
        return Err(AppError::validation("body"));
    }
    Ok(value)
}

const SELECT: &str =
    "SELECT n.id, n.title, n.body, n.privacy, n.created_at, n.updated_at, n.archived_at,
        n.revision, c.inbox_item_id
    FROM notes n LEFT JOIN inbox_conversions c ON c.note_id = n.id";

fn load(connection: &Connection, filter: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Note>> {
    let mut statement = connection.prepare(&format!(
        "{SELECT} {filter} ORDER BY n.updated_at DESC, n.id"
    ))?;
    let mut notes = statement
        .query_map(args, |row| {
            Ok(Note {
                id: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
                privacy: Privacy::parse(&row.get::<_, String>(3)?)?,
                attachments: Vec::new(),
                source_item_id: row.get(8)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
                archived_at: row.get(6)?,
                revision: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if notes.is_empty() {
        return Ok(notes);
    }
    let mut by_note: HashMap<String, Vec<Attachment>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT na.note_id, a.id, a.original_name, a.mime_type, a.byte_size, a.created_at
         FROM note_attachments na JOIN attachments a ON a.id = na.attachment_id
         ORDER BY na.created_at, a.id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, attachments::from_row(row, 1)?))
    })?;
    for row in rows {
        let (note, attachment) = row?;
        if let Some(attachment) = attachment {
            by_note.entry(note).or_default().push(attachment);
        }
    }
    for note in &mut notes {
        note.attachments = by_note.remove(&note.id).unwrap_or_default();
    }
    Ok(notes)
}

/// All notes, archived included, most recently updated first. Views filter on
/// the client (personal scale, like the task overview).
pub fn list(connection: &Connection) -> Result<Vec<Note>> {
    load(connection, "", &[])
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<Note>> {
    Ok(load(connection, "WHERE n.id = ?1", &[&id])?.pop())
}

fn require(connection: &Connection, id: &str) -> Result<Note> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Inserts a note inside the caller's transaction (also used by conversion).
pub(crate) fn insert(
    transaction: &Transaction<'_>,
    new: NewNote,
    now_ms: i64,
) -> Result<(Note, bool)> {
    uuid(&new.id, "id")?;
    let title = title(new.title)?;
    let body = body(new.body)?;
    if let Some(existing) = get(transaction, &new.id)? {
        return if existing.title == title && existing.body == body {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    transaction.execute(
        "INSERT INTO notes (id, title, body, privacy, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![new.id, title, body, new.privacy.as_str(), now_ms],
    )?;
    Ok((require(transaction, &new.id)?, true))
}

pub(crate) fn link_attachment(
    transaction: &Transaction<'_>,
    note_id: &str,
    attachment_id: &str,
    now_ms: i64,
) -> Result<bool> {
    let count: i64 = transaction.query_row(
        "SELECT count(*) FROM note_attachments WHERE note_id = ?1",
        [note_id],
        |row| row.get(0),
    )?;
    if count >= MAX_ATTACHMENTS_PER_NOTE {
        return Err(AppError::validation("attachmentId"));
    }
    Ok(transaction.execute(
        "INSERT INTO note_attachments (note_id, attachment_id, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT DO NOTHING",
        params![note_id, attachment_id, now_ms],
    )? == 1)
}

pub fn create(connection: &mut Connection, new: NewNote, now_ms: i64) -> Result<(Note, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = insert(&transaction, new, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Note> {
    uuid(id, "id")?;
    let note = require(transaction, id)?;
    if note.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(note.revision)?;
    Ok(note)
}

pub fn edit(connection: &mut Connection, edit: NoteEdit, now_ms: i64) -> Result<(Note, bool)> {
    uuid(&edit.id, "id")?;
    let title = title(edit.title)?;
    let body = body(edit.body)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let note = current(&transaction, &edit.id, edit.expected_revision)?;
    if note.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if note.title == title && note.body == body && note.privacy == edit.privacy {
        return Ok((note, false));
    }
    transaction.execute(
        "UPDATE notes SET title = ?2, body = ?3, privacy = ?4, updated_at = ?5, revision = revision + 1
         WHERE id = ?1",
        params![edit.id, title, body, edit.privacy.as_str(), now_ms],
    )?;
    let note = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((note, true))
}

/// Archives or restores a note. Archived notes keep their content and links.
pub fn set_archived(
    connection: &mut Connection,
    change: NoteArchive,
    now_ms: i64,
) -> Result<(Note, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let note = current(&transaction, &change.id, change.expected_revision)?;
    if note.archived_at.is_some() == change.archived {
        return Ok((note, false));
    }
    transaction.execute(
        "UPDATE notes SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let note = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((note, true))
}

pub fn attach(
    connection: &mut Connection,
    attach: NoteAttach,
    now_ms: i64,
) -> Result<(Note, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    attachments::require(&transaction, &attach.attachment_id, "attachmentId")?;
    let note = current(&transaction, &attach.id, attach.expected_revision)?;
    if note.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if !link_attachment(&transaction, &attach.id, &attach.attachment_id, now_ms)? {
        return Ok((note, false));
    }
    transaction.execute(
        "UPDATE notes SET updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![attach.id, now_ms],
    )?;
    let note = require(&transaction, &attach.id)?;
    transaction.commit()?;
    Ok((note, true))
}

/// Whether a note exists (used to validate widget references cheaply).
pub fn exists(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection
        .query_row("SELECT 1 FROM notes WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    fn new(body: &str) -> NewNote {
        NewNote {
            id: id(),
            title: Some("  Ideas ".into()),
            body: body.into(),
            privacy: Privacy::Standard,
        }
    }

    #[test]
    fn notes_are_validated_idempotent_and_revision_checked() {
        let (_temp, _profile, mut db) = open();
        assert_eq!(
            create(
                &mut db,
                NewNote {
                    id: "x".into(),
                    ..new("")
                },
                NOW
            )
            .unwrap_err()
            .field,
            Some("id")
        );
        assert_eq!(
            create(
                &mut db,
                NewNote {
                    title: Some("t".repeat(201)),
                    ..new("")
                },
                NOW
            )
            .unwrap_err()
            .field,
            Some("title")
        );
        assert_eq!(
            create(&mut db, new(&"b".repeat(MAX_BODY_CHARS + 1)), NOW)
                .unwrap_err()
                .field,
            Some("body")
        );
        let request = new("# Heading\n<script>alert(1)</script>");
        let note_id = request.id.clone();
        let (note, created) = create(&mut db, request, NOW).unwrap();
        assert!(created);
        assert_eq!(note.title.as_deref(), Some("Ideas"));
        assert_eq!(
            note.body, "# Heading\n<script>alert(1)</script>",
            "stored as text"
        );
        let retry = NewNote {
            id: note_id.clone(),
            ..new("# Heading\n<script>alert(1)</script>")
        };
        assert!(!create(&mut db, retry, NOW).unwrap().1);
        let clash = NewNote {
            id: note_id.clone(),
            ..new("other")
        };
        assert_eq!(
            create(&mut db, clash, NOW).unwrap_err().code,
            ErrorCode::Conflict
        );

        let edit_to = |revision, body: &str, privacy| NoteEdit {
            id: note_id.clone(),
            expected_revision: revision,
            title: Some(" ".into()),
            body: body.into(),
            privacy,
        };
        let (edited, changed) =
            edit(&mut db, edit_to(0, "Body", Privacy::Private), NOW + 1).unwrap();
        assert!(changed);
        assert_eq!(
            (edited.title, edited.privacy, edited.revision),
            (None, Privacy::Private, 1)
        );
        assert_eq!(
            edit(&mut db, edit_to(0, "Stale", Privacy::Private), NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );
        assert!(
            !edit(&mut db, edit_to(1, "Body", Privacy::Private), NOW)
                .unwrap()
                .1
        );

        let (archived, _) = set_archived(
            &mut db,
            NoteArchive {
                id: note_id.clone(),
                expected_revision: 1,
                archived: true,
            },
            NOW + 2,
        )
        .unwrap();
        assert_eq!(archived.archived_at, Some(NOW + 2));
        assert_eq!(
            edit(&mut db, edit_to(2, "x", Privacy::Standard), NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict,
            "archived notes are read-only until restored"
        );
        let (restored, _) = set_archived(
            &mut db,
            NoteArchive {
                id: note_id.clone(),
                expected_revision: 2,
                archived: false,
            },
            NOW + 3,
        )
        .unwrap();
        assert_eq!(
            (restored.archived_at, restored.body.as_str()),
            (None, "Body")
        );
        assert_eq!(list(&db).unwrap().len(), 1);
    }

    #[test]
    fn notes_keep_attachments() {
        let (_temp, _profile, mut db) = open();
        let (note, _) = create(&mut db, new(""), NOW).unwrap();
        let file = id();
        attachments::store(&mut db, &file, "plan.txt", b"plan", NOW).unwrap();
        let request = |revision| NoteAttach {
            id: note.id.clone(),
            expected_revision: revision,
            attachment_id: file.clone(),
        };
        assert_eq!(
            attach(
                &mut db,
                NoteAttach {
                    attachment_id: id(),
                    ..request(0)
                },
                NOW
            )
            .unwrap_err()
            .field,
            Some("attachmentId")
        );
        let (attached, changed) = attach(&mut db, request(0), NOW + 1).unwrap();
        assert!(changed);
        assert_eq!(attached.attachments[0].name, "plan.txt");
        assert!(!attach(&mut db, request(1), NOW + 2).unwrap().1);
        assert!(exists(&db, &note.id).unwrap());
    }
}

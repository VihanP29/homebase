//! Single-use, transactional conversion of Inbox captures into tasks or
//! standalone notes (DATA_MODEL §8 scenario 2). The original capture is kept
//! and linked through `inbox_conversions` as provenance.

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{inbox, notes, truncate, uuid, MAX_BULK_ITEMS};
use crate::{
    activity::{self, Activity, ActivityKind},
    tasks, AppError, ErrorCode, Result,
};

const MAX_TASK_TITLE: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Task,
    Note,
}

impl Target {
    fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Note => "note",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversion {
    pub item_id: String,
    pub operation_id: String,
    pub target_type: Target,
    /// Null once the task is permanently deleted; the conversion remains.
    pub task_id: Option<String>,
    pub note_id: Option<String>,
    pub converted_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConvertItem {
    pub item_id: String,
    /// Client-generated per item: a retry returns the same target.
    pub operation_id: String,
    /// Optional title override; otherwise derived from the capture.
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConvertRequest {
    pub target: Target,
    /// Task list for task targets; the default list when omitted.
    #[serde(default)]
    pub list_id: Option<String>,
    pub items: Vec<ConvertItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertResult {
    pub conversions: Vec<Conversion>,
    /// Whether this call created anything (false for a pure retry).
    pub created: bool,
}

pub(crate) fn from_row(row: &Row<'_>, offset: usize) -> rusqlite::Result<Option<Conversion>> {
    let item: Option<String> = row.get(offset)?;
    item.map(|item_id| {
        let target: String = row.get(offset + 2)?;
        Ok(Conversion {
            item_id,
            operation_id: row.get(offset + 1)?,
            target_type: match target.as_str() {
                "task" => Target::Task,
                "note" => Target::Note,
                _ => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        offset + 2,
                        "target_type".into(),
                        rusqlite::types::Type::Text,
                    ))
                }
            },
            task_id: row.get(offset + 3)?,
            note_id: row.get(offset + 4)?,
            converted_at: row.get(offset + 5)?,
        })
    })
    .transpose()
}

const SELECT: &str =
    "SELECT inbox_item_id, operation_id, target_type, task_id, note_id, converted_at FROM inbox_conversions";

fn by_operation(connection: &Connection, operation: &str) -> Result<Option<Conversion>> {
    Ok(connection
        .query_row(
            &format!("{SELECT} WHERE operation_id = ?1"),
            [operation],
            |row| from_row(row, 0),
        )
        .optional()?
        .flatten())
}

/// The first non-empty line of text, then the URL, then the file name.
fn derived_title(item: &inbox::InboxItem, max: usize) -> String {
    let line = item
        .text
        .as_deref()
        .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()));
    let title = line
        .map(str::to_owned)
        .or_else(|| item.url.clone())
        .or_else(|| item.attachment.as_ref().map(|a| a.name.clone()))
        .unwrap_or_else(|| "Inbox capture".into());
    truncate(&title, max)
}

fn note_body(item: &inbox::InboxItem) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(text) = &item.text {
        parts.push(text);
    }
    if let Some(url) = &item.url {
        parts.push(url);
    }
    truncate(&parts.join("\n\n"), notes::MAX_BODY_CHARS)
}

fn validate(items: &[ConvertItem]) -> Result<()> {
    if items.is_empty() || items.len() > MAX_BULK_ITEMS {
        return Err(AppError::validation("items"));
    }
    let mut item_ids = std::collections::HashSet::new();
    let mut operations = std::collections::HashSet::new();
    for item in items {
        uuid(&item.item_id, "items")?;
        uuid(&item.operation_id, "operationId")?;
        if !item_ids.insert(&item.item_id) || !operations.insert(&item.operation_id) {
            return Err(AppError::validation("items"));
        }
    }
    Ok(())
}

/// Converts captures inside the caller's transaction (also used by Quick
/// Capture's immediate classification). All items convert or none do.
pub(crate) fn convert_in(
    transaction: &Transaction<'_>,
    target: Target,
    list_id: Option<String>,
    items: Vec<ConvertItem>,
    now_ms: i64,
) -> Result<ConvertResult> {
    validate(&items)?;
    if let Some(list) = &list_id {
        uuid(list, "listId")?;
        if target == Target::Note {
            return Err(AppError::validation("listId"));
        }
    }
    let mut conversions = Vec::with_capacity(items.len());
    let mut created = false;
    for request in items {
        if let Some(previous) = by_operation(transaction, &request.operation_id)? {
            // A retry after a lost reply returns the same target.
            if previous.item_id != request.item_id || previous.target_type != target {
                return Err(AppError::validation("operationId"));
            }
            conversions.push(previous);
            continue;
        }
        let item = inbox::require(transaction, &request.item_id)?;
        if item.conversion.is_some() || item.state != inbox::State::Inbox {
            // Already converted by another operation, or archived.
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let (task_id, note_id, area_id) = match target {
            Target::Task => {
                let title = request
                    .title
                    .map(|title| title.trim().to_owned())
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| derived_title(&item, MAX_TASK_TITLE));
                let task_id = Uuid::new_v4().to_string();
                // Built from JSON so later optional NewTask fields keep defaults.
                let new: tasks::NewTask = serde_json::from_value(serde_json::json!({
                    "id": task_id,
                    "title": title,
                    "listId": list_id,
                }))
                .map_err(|_| AppError::new(ErrorCode::Unexpected))?;
                let (task, _) = tasks::insert(transaction, new, now_ms)?;
                if let Some(attachment) = &item.attachment {
                    transaction.execute(
                        "INSERT INTO task_attachments (task_id, attachment_id, created_at) VALUES (?1, ?2, ?3)",
                        params![task.id, attachment.id, now_ms],
                    )?;
                }
                let area: String = transaction.query_row(
                    "SELECT area_id FROM task_lists WHERE id = ?1",
                    [&task.list_id],
                    |row| row.get(0),
                )?;
                (Some(task.id), None, Uuid::parse_str(&area).ok())
            }
            Target::Note => {
                let title = request
                    .title
                    .map(|title| title.trim().to_owned())
                    .filter(|title| !title.is_empty())
                    .or_else(|| {
                        // Long or multi-line captures get a title from their first line.
                        let body = note_body(&item);
                        (item.text.is_none() || body.contains('\n') || body.chars().count() > 80)
                            .then(|| derived_title(&item, notes::MAX_TITLE_CHARS))
                    });
                let (note, _) = notes::insert(
                    transaction,
                    notes::NewNote {
                        id: Uuid::new_v4().to_string(),
                        title,
                        body: note_body(&item),
                        privacy: item.privacy,
                    },
                    now_ms,
                )?;
                if let Some(attachment) = &item.attachment {
                    notes::link_attachment(transaction, &note.id, &attachment.id, now_ms)?;
                }
                (None, Some(note.id), None)
            }
        };
        transaction.execute(
            "INSERT INTO inbox_conversions (id, inbox_item_id, target_type, task_id, note_id, converted_at, operation_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                Uuid::new_v4().to_string(),
                item.id,
                target.as_str(),
                task_id,
                note_id,
                now_ms,
                request.operation_id
            ],
        )?;
        transaction.execute(
            "UPDATE inbox_items SET state = 'converted', updated_at = ?2, revision = revision + 1 WHERE id = ?1",
            params![item.id, now_ms],
        )?;
        // The capture's tags become the task's tags in the same transaction.
        if let Some(task_id) = &task_id {
            transaction.execute(
                "INSERT OR IGNORE INTO task_tags (task_id, tag_id, created_at)
                 SELECT ?1, tag_id, ?2 FROM inbox_item_tags WHERE inbox_item_id = ?3",
                params![task_id, now_ms, item.id],
            )?;
        }
        activity::record(
            transaction,
            Activity {
                kind: ActivityKind::InboxConverted,
                entity_id: uuid(&item.id, "items")?,
                area_id,
                occurred_at_ms: now_ms,
                operation_id: Some(uuid(&request.operation_id, "operationId")?),
            },
        )?;
        conversions.push(
            by_operation(transaction, &request.operation_id)?
                .ok_or(AppError::new(ErrorCode::Unexpected))?,
        );
        created = true;
    }
    Ok(ConvertResult {
        conversions,
        created,
    })
}

pub fn convert(
    connection: &mut Connection,
    request: ConvertRequest,
    now_ms: i64,
) -> Result<ConvertResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = convert_in(
        &transaction,
        request.target,
        request.list_id,
        request.items,
        now_ms,
    )?;
    transaction.commit()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::{attachments, inbox::*, Privacy};
    use super::*;

    fn text(value: &str) -> NewCapture {
        NewCapture {
            id: id(),
            text: Some(value.into()),
            url: None,
            attachment_id: None,
            source: Source::QuickCapture,
            privacy: Privacy::Standard,
            tags: Vec::new(),
            convert: None,
        }
    }

    fn one(item: &str, operation: &str, target: Target) -> ConvertRequest {
        ConvertRequest {
            target,
            list_id: None,
            items: vec![ConvertItem {
                item_id: item.into(),
                operation_id: operation.into(),
                title: None,
            }],
        }
    }

    #[test]
    fn converted_tasks_keep_the_capture_tags() {
        let (_temp, _profile, mut db) = open();
        let request = NewCapture {
            tags: vec!["Errands".into(), "Weekend".into()],
            ..text("Buy stamps")
        };
        let item = capture(&mut db, request, NOW).unwrap().item;
        let done = convert(&mut db, one(&item.id, &id(), Target::Task), NOW + 1).unwrap();
        let task_id = done.conversions[0].task_id.clone().unwrap();
        let mut names = db
            .prepare(
                "SELECT t.name FROM task_tags j JOIN tags t ON t.id = j.tag_id
                 WHERE j.task_id = ?1 ORDER BY t.normalized_name",
            )
            .unwrap();
        let names: Vec<String> = names
            .query_map([&task_id], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(names, ["Errands", "Weekend"]);
    }

    #[test]
    fn converts_to_a_task_once_and_retries_return_the_same_target() {
        let (_temp, _profile, mut db) = open();
        record_activity(&mut db);
        let item = capture(&mut db, text("Renew passport\nBring two photos"), NOW)
            .unwrap()
            .item;
        let operation = id();
        let first = convert(&mut db, one(&item.id, &operation, Target::Task), NOW + 1).unwrap();
        assert!(first.created);
        let task_id = first.conversions[0].task_id.clone().unwrap();
        let title: String = db
            .query_row("SELECT title FROM tasks WHERE id = ?1", [&task_id], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "Renew passport");

        let retry = convert(&mut db, one(&item.id, &operation, Target::Task), NOW + 2).unwrap();
        assert!(!retry.created);
        assert_eq!(retry.conversions, first.conversions);
        assert_eq!(
            convert(&mut db, one(&item.id, &id(), Target::Task), NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict,
            "already converted"
        );
        assert_eq!(
            convert(&mut db, one(&item.id, &operation, Target::Note), NOW)
                .unwrap_err()
                .field,
            Some("operationId")
        );
        assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM activity_events WHERE event_type = 'inbox.converted'"
            ),
            1
        );
        let kept = get(&db, &item.id).unwrap().unwrap();
        assert_eq!(kept.state, State::Converted);
        assert_eq!(
            kept.text.as_deref(),
            Some("Renew passport\nBring two photos"),
            "original kept"
        );
        assert_eq!(kept.conversion.unwrap().task_id, Some(task_id));
    }

    #[test]
    fn provenance_survives_a_permanent_task_delete() {
        let (_temp, _profile, mut db) = open();
        let item = capture(&mut db, text("Call the dentist"), NOW)
            .unwrap()
            .item;
        let operation = id();
        let result = convert(&mut db, one(&item.id, &operation, Target::Task), NOW).unwrap();
        let task_id = result.conversions[0].task_id.clone().unwrap();
        db.execute("DELETE FROM tasks WHERE id = ?1", [&task_id])
            .unwrap();
        let kept = get(&db, &item.id).unwrap().unwrap();
        let conversion = kept.conversion.unwrap();
        assert_eq!(
            (conversion.target_type, conversion.task_id),
            (Target::Task, None)
        );
        assert_eq!(kept.state, State::Converted);
        crate::db::validate_integrity(&db).unwrap();
        // The capture stays single-use; the retry identity still resolves.
        assert_eq!(
            convert(&mut db, one(&item.id, &id(), Target::Task), NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );
        assert!(
            !convert(&mut db, one(&item.id, &operation, Target::Task), NOW)
                .unwrap()
                .created
        );
    }

    #[test]
    fn converts_to_a_note_with_attachment_and_privacy() {
        let (_temp, _profile, mut db) = open();
        let file = id();
        attachments::store(
            &mut db,
            &file,
            "whiteboard.png",
            b"\x89PNG\r\n\x1a\nxx",
            NOW,
        )
        .unwrap();
        let item = capture(
            &mut db,
            NewCapture {
                url: Some("https://example.com/talk".into()),
                attachment_id: Some(file.clone()),
                privacy: Privacy::Private,
                ..text("Architecture sketch")
            },
            NOW,
        )
        .unwrap()
        .item;
        let result = convert(&mut db, one(&item.id, &id(), Target::Note), NOW).unwrap();
        let note_id = result.conversions[0].note_id.clone().unwrap();
        let note = notes::get(&db, &note_id).unwrap().unwrap();
        assert_eq!(note.body, "Architecture sketch\n\nhttps://example.com/talk");
        assert_eq!(note.privacy, Privacy::Private);
        assert_eq!(note.attachments[0].id, file);
        assert_eq!(note.source_item_id.as_deref(), Some(item.id.as_str()));
        assert_eq!(note.title.as_deref(), Some("Architecture sketch"));
        // The file is now referenced twice and survives cleanup.
        assert_eq!(
            attachments::cleanup_orphans(&mut db, i64::MAX, 0)
                .unwrap()
                .removed_rows,
            0
        );

        let file_item = id();
        attachments::store(&mut db, &file_item, "receipt.pdf", b"%PDF-1.4", NOW).unwrap();
        let receipt = capture(
            &mut db,
            NewCapture {
                text: None,
                attachment_id: Some(file_item.clone()),
                ..text("")
            },
            NOW,
        )
        .unwrap()
        .item;
        let task = convert(&mut db, one(&receipt.id, &id(), Target::Task), NOW).unwrap();
        let task_id = task.conversions[0].task_id.clone().unwrap();
        assert_eq!(
            count(
                &db,
                &format!("SELECT count(*) FROM task_attachments WHERE task_id = '{task_id}'")
            ),
            1
        );
        let title: String = db
            .query_row("SELECT title FROM tasks WHERE id = ?1", [&task_id], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "receipt.pdf");
    }

    #[test]
    fn bulk_conversion_is_all_or_nothing() {
        let (_temp, _profile, mut db) = open();
        let a = capture(&mut db, text("a"), NOW).unwrap().item;
        let b = capture(&mut db, text("b"), NOW).unwrap().item;
        let c = capture(&mut db, text("c"), NOW).unwrap().item;
        convert(&mut db, one(&c.id, &id(), Target::Note), NOW).unwrap();
        let request = |items: Vec<&str>, list: Option<String>| ConvertRequest {
            target: Target::Task,
            list_id: list,
            items: items
                .into_iter()
                .map(|item| ConvertItem {
                    item_id: item.into(),
                    operation_id: id(),
                    title: None,
                })
                .collect(),
        };
        assert_eq!(
            convert(&mut db, request(vec![&a.id, &b.id, &c.id], None), NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );
        assert_eq!(
            convert(&mut db, request(vec![&a.id, &b.id], Some(id())), NOW)
                .unwrap_err()
                .field,
            Some("listId")
        );
        assert_eq!(
            convert(&mut db, request(vec![&a.id, &a.id], None), NOW)
                .unwrap_err()
                .field,
            Some("items")
        );
        assert_eq!(
            count(&db, "SELECT count(*) FROM tasks"),
            0,
            "nothing partial"
        );
        assert_eq!(count(&db, "SELECT count(*) FROM inbox_conversions"), 1);
        let done = convert(
            &mut db,
            request(vec![&a.id, &b.id], Some(tasks::DEFAULT_LIST_ID.into())),
            NOW,
        )
        .unwrap();
        assert_eq!(done.conversions.len(), 2);
        assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 2);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM inbox_items WHERE state = 'converted'"
            ),
            3
        );
    }

    #[test]
    fn quick_capture_can_classify_immediately() {
        let (_temp, _profile, mut db) = open();
        let operation = id();
        let saved = capture(
            &mut db,
            NewCapture {
                convert: Some(ConvertNow {
                    target: Target::Task,
                    operation_id: operation.clone(),
                    list_id: Some(tasks::DEFAULT_LIST_ID.into()),
                }),
                ..text("Read the new storage architecture blog")
            },
            NOW,
        )
        .unwrap();
        assert_eq!(saved.item.state, State::Converted);
        let conversion = saved.item.conversion.unwrap();
        assert_eq!(conversion.operation_id, operation);
        assert!(conversion.task_id.is_some());
        let failed = capture(
            &mut db,
            NewCapture {
                convert: Some(ConvertNow {
                    target: Target::Task,
                    operation_id: id(),
                    list_id: Some(id()),
                }),
                ..text("Bad list")
            },
            NOW,
        );
        assert_eq!(failed.unwrap_err().field, Some("listId"));
        assert_eq!(
            count(&db, "SELECT count(*) FROM inbox_items"),
            1,
            "a failed classification does not leave a half capture"
        );
    }
}

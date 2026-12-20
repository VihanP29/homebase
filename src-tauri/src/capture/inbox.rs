//! Inbox captures: save the raw content first, suggest duplicates, tag,
//! archive. Capture never performs network work, so it succeeds offline.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{
    attachments, bulk, bump_guard,
    convert::{self, Conversion, Target},
    url, uuid, Attachment, Privacy, Revisioned,
};
use crate::{
    tags::{self, Tag},
    AppError, ErrorCode, Result,
};

pub const MAX_TEXT_CHARS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    QuickCapture,
    Inbox,
    Widget,
    Paste,
    Drop,
    FileImport,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Self::QuickCapture => "quick_capture",
            Self::Inbox => "inbox",
            Self::Widget => "widget",
            Self::Paste => "paste",
            Self::Drop => "drop",
            Self::FileImport => "file_import",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "quick_capture" => Self::QuickCapture,
            "inbox" => Self::Inbox,
            "widget" => Self::Widget,
            "paste" => Self::Paste,
            "drop" => Self::Drop,
            "file_import" => Self::FileImport,
            _ => return Err(invalid("source")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Inbox,
    Converted,
    Archived,
}

impl State {
    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "inbox" => Self::Inbox,
            "converted" => Self::Converted,
            "archived" => Self::Archived,
            _ => return Err(invalid("state")),
        })
    }
}

fn invalid(column: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(0, column.into(), rusqlite::types::Type::Text)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: String,
    pub text: Option<String>,
    pub url: Option<String>,
    pub attachment: Option<Attachment>,
    pub source: Source,
    pub captured_at: i64,
    pub state: State,
    pub privacy: Privacy,
    pub tags: Vec<Tag>,
    pub conversion: Option<Conversion>,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxOverview {
    pub items: Vec<InboxItem>,
    pub tags: Vec<Tag>,
}

/// Immediate classification from Quick Capture: capture and convert commit
/// together, and the raw capture is kept as provenance.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConvertNow {
    pub target: Target,
    pub operation_id: String,
    #[serde(default)]
    pub list_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCapture {
    /// Client-generated so a retried capture returns the same item.
    pub id: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
    pub source: Source,
    #[serde(default)]
    pub privacy: Privacy,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub convert: Option<ConvertNow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    pub item: InboxItem,
    /// An open Inbox item with the same normalized text or URL. A suggestion
    /// only: the new capture is already saved and the user decides.
    pub duplicate: Option<InboxItem>,
    pub created: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveRequest {
    pub items: Vec<Revisioned>,
    pub archived: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagRequest {
    pub items: Vec<Revisioned>,
    /// Tag names to add (normalized and created as needed).
    #[serde(default)]
    pub add: Vec<String>,
    /// Tag ids to remove.
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrivacyChange {
    pub id: String,
    pub expected_revision: i64,
    pub privacy: Privacy,
}

/// Raw payload after validation: what is stored.
struct Payload {
    text: Option<String>,
    url: Option<url::WebUrl>,
    attachment: Option<Attachment>,
}

fn payload(
    connection: &Connection,
    text: Option<String>,
    url_input: Option<String>,
    attachment_id: Option<String>,
) -> Result<Payload> {
    let mut text = text
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if text
        .as_ref()
        .is_some_and(|value| value.chars().count() > MAX_TEXT_CHARS)
    {
        return Err(AppError::validation("text"));
    }
    let mut url = match url_input.map(|value| value.trim().to_owned()) {
        Some(value) if value.is_empty() => None,
        Some(value) => Some(url::parse(&value).ok_or(AppError::validation("url"))?),
        None => None,
    };
    // A capture that is only a web address is stored as a URL capture.
    if url.is_none() {
        if let Some(parsed) = text.as_deref().and_then(url::parse) {
            url = Some(parsed);
            text = None;
        }
    }
    let attachment = attachment_id
        .map(|id| attachments::require(connection, &id, "attachmentId"))
        .transpose()?;
    if text.is_none() && url.is_none() && attachment.is_none() {
        return Err(AppError::validation("text"));
    }
    Ok(Payload {
        text,
        url,
        attachment,
    })
}

/// Conservative duplicate key: normalized URL first, then case- and
/// whitespace-insensitive text, then identical file content.
fn duplicate_key(connection: &Connection, payload: &Payload) -> Result<Option<String>> {
    if let Some(url) = &payload.url {
        return Ok(Some(format!("url:{}", url.normalized)));
    }
    if let Some(text) = &payload.text {
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        return Ok(Some(format!("text:{}", collapsed.to_lowercase())));
    }
    if let Some(attachment) = &payload.attachment {
        let sha: String = connection.query_row(
            "SELECT sha256 FROM attachments WHERE id = ?1",
            [&attachment.id],
            |row| row.get(0),
        )?;
        return Ok(Some(format!("file:{sha}")));
    }
    Ok(None)
}

const SELECT: &str = "SELECT i.id, i.raw_text, i.original_url, i.source, i.captured_at, i.state,
        i.privacy, i.updated_at, i.revision,
        a.id, a.original_name, a.mime_type, a.byte_size, a.created_at,
        c.inbox_item_id, c.operation_id, c.target_type, c.task_id, c.note_id, c.converted_at
    FROM inbox_items i
    LEFT JOIN attachments a ON a.id = i.attachment_id
    LEFT JOIN inbox_conversions c ON c.inbox_item_id = i.id";

fn item_from_row(row: &Row<'_>) -> rusqlite::Result<InboxItem> {
    Ok(InboxItem {
        id: row.get(0)?,
        text: row.get(1)?,
        url: row.get(2)?,
        source: Source::parse(&row.get::<_, String>(3)?)?,
        captured_at: row.get(4)?,
        state: State::parse(&row.get::<_, String>(5)?)?,
        privacy: Privacy::parse(&row.get::<_, String>(6)?)?,
        updated_at: row.get(7)?,
        revision: row.get(8)?,
        attachment: attachments::from_row(row, 9)?,
        conversion: convert::from_row(row, 14)?,
        tags: Vec::new(),
    })
}

fn load(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<InboxItem>> {
    let mut statement = connection.prepare(&format!(
        "{SELECT} {filter} ORDER BY i.captured_at DESC, i.id"
    ))?;
    let mut items = statement
        .query_map(args, item_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if items.is_empty() {
        return Ok(items);
    }
    let mut by_item: HashMap<String, Vec<Tag>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT it.inbox_item_id, t.id, t.name FROM inbox_item_tags it JOIN tags t ON t.id = it.tag_id
         ORDER BY t.normalized_name",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Tag {
                id: row.get(1)?,
                name: row.get(2)?,
            },
        ))
    })?;
    for row in rows {
        let (item, tag) = row?;
        by_item.entry(item).or_default().push(tag);
    }
    for item in &mut items {
        item.tags = by_item.remove(&item.id).unwrap_or_default();
    }
    Ok(items)
}

/// Every capture (open, converted and archived) and all tags. The Inbox
/// workspace filters by state, source, date and tag on the client.
pub fn overview(connection: &Connection) -> Result<InboxOverview> {
    Ok(InboxOverview {
        items: load(connection, "", &[])?,
        tags: tags::list(connection)?,
    })
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<InboxItem>> {
    Ok(load(connection, "WHERE i.id = ?1", &[&id])?.pop())
}

pub(crate) fn require(connection: &Connection, id: &str) -> Result<InboxItem> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Ids of the tags on a capture (conversion tag carry-over hook).
pub fn tag_ids(connection: &Connection, item_id: &str) -> Result<Vec<String>> {
    let mut statement =
        connection.prepare("SELECT tag_id FROM inbox_item_tags WHERE inbox_item_id = ?1")?;
    let ids = statement
        .query_map([item_id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

fn add_tags(
    transaction: &Transaction<'_>,
    item_id: &str,
    names: &[(String, String)],
    now_ms: i64,
) -> Result<bool> {
    let mut changed = false;
    for (display, _) in names {
        let tag = tags::ensure(transaction, display, now_ms)?;
        changed |= transaction.execute(
            "INSERT INTO inbox_item_tags (inbox_item_id, tag_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![item_id, tag.id],
        )? == 1;
    }
    let count: i64 = transaction.query_row(
        "SELECT count(*) FROM inbox_item_tags WHERE inbox_item_id = ?1",
        [item_id],
        |row| row.get(0),
    )?;
    if count as usize > tags::MAX_TAGS_PER_ITEM {
        return Err(AppError::validation("tags"));
    }
    Ok(changed)
}

/// Saves a capture. Always local; a URL is stored as entered and no metadata
/// is fetched here. Returns a duplicate suggestion for open Inbox items.
pub fn capture(connection: &mut Connection, new: NewCapture, now_ms: i64) -> Result<CaptureResult> {
    uuid(&new.id, "id")?;
    let tag_names = tags::normalize_set(&new.tags)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let payload = payload(&transaction, new.text, new.url, new.attachment_id)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        // A retried capture after a lost reply. Other content is a conflict.
        let same = existing.text == payload.text
            && existing.url == payload.url.as_ref().map(|url| url.original.clone())
            && existing.attachment.as_ref().map(|a| &a.id)
                == payload.attachment.as_ref().map(|a| &a.id);
        return if same {
            Ok(CaptureResult {
                item: existing,
                duplicate: None,
                created: false,
            })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let key = duplicate_key(&transaction, &payload)?;
    transaction.execute(
        "INSERT INTO inbox_items (id, raw_text, original_url, attachment_id, source, captured_at,
             privacy, duplicate_key, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?6)",
        params![
            new.id,
            payload.text,
            payload.url.as_ref().map(|url| &url.original),
            payload.attachment.as_ref().map(|a| &a.id),
            new.source.as_str(),
            now_ms,
            new.privacy.as_str(),
            key
        ],
    )?;
    add_tags(&transaction, &new.id, &tag_names, now_ms)?;
    let duplicate_id = match (&new.convert, &key) {
        (None, Some(key)) => transaction
            .query_row(
                "SELECT id FROM inbox_items WHERE duplicate_key = ?1 AND state = 'inbox' AND id <> ?2
                 ORDER BY captured_at, id LIMIT 1",
                params![key, new.id],
                |row| row.get::<_, String>(0),
            )
            .optional()?,
        _ => None,
    };
    if let Some(now) = new.convert {
        convert::convert_in(
            &transaction,
            now.target,
            now.list_id,
            vec![convert::ConvertItem {
                item_id: new.id.clone(),
                operation_id: now.operation_id,
                title: None,
            }],
            now_ms,
        )?;
    }
    let item = require(&transaction, &new.id)?;
    let duplicate = duplicate_id
        .map(|id| require(&transaction, &id))
        .transpose()?;
    transaction.commit()?;
    Ok(CaptureResult {
        item,
        duplicate,
        created: true,
    })
}

fn checked(transaction: &Transaction<'_>, item: &Revisioned) -> Result<InboxItem> {
    let current = require(transaction, &item.id)?;
    if current.revision != item.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(current.revision)?;
    Ok(current)
}

fn touch(transaction: &Transaction<'_>, id: &str, now_ms: i64) -> Result<()> {
    transaction.execute(
        "UPDATE inbox_items SET updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, now_ms],
    )?;
    Ok(())
}

fn reload(connection: &Connection, items: &[Revisioned]) -> Result<Vec<InboxItem>> {
    items
        .iter()
        .map(|item| require(connection, &item.id))
        .collect()
}

/// Archives or restores captures atomically. Restoring returns an item to
/// the Inbox, or to Converted if it was converted before archiving.
pub fn set_archived(
    connection: &mut Connection,
    request: ArchiveRequest,
    now_ms: i64,
) -> Result<(Vec<InboxItem>, bool)> {
    bulk(&request.items)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut changed = false;
    for item in &request.items {
        let current = checked(&transaction, item)?;
        let archived = current.state == State::Archived;
        if archived == request.archived {
            continue;
        }
        let state = match (request.archived, &current.conversion) {
            (true, _) => "archived",
            (false, Some(_)) => "converted",
            // Shopping provenance lives outside the task/note conversion row.
            (false, None) if transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM shopping_inbox_conversions WHERE inbox_item_id=?1)",
                [&item.id], |row| row.get::<_, bool>(0),
            )? => "converted",
            (false, None) => "inbox",
        };
        transaction.execute(
            "UPDATE inbox_items SET state = ?2, archived_at = ?3, updated_at = ?4, revision = revision + 1
             WHERE id = ?1",
            params![item.id, state, request.archived.then_some(now_ms), now_ms],
        )?;
        changed = true;
    }
    let items = reload(&transaction, &request.items)?;
    transaction.commit()?;
    Ok((items, changed))
}

/// Adds and removes tags on one or more captures atomically.
pub fn tag(
    connection: &mut Connection,
    request: TagRequest,
    now_ms: i64,
) -> Result<(Vec<InboxItem>, bool)> {
    bulk(&request.items)?;
    let add = tags::normalize_set(&request.add)?;
    if request.remove.len() > tags::MAX_TAGS_PER_ITEM {
        return Err(AppError::validation("remove"));
    }
    for id in &request.remove {
        uuid(id, "remove")?;
    }
    if add.is_empty() && request.remove.is_empty() {
        return Err(AppError::validation("add"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut changed = false;
    for item in &request.items {
        checked(&transaction, item)?;
        let mut item_changed = false;
        for tag in &request.remove {
            item_changed |= transaction.execute(
                "DELETE FROM inbox_item_tags WHERE inbox_item_id = ?1 AND tag_id = ?2",
                params![item.id, tag],
            )? == 1;
        }
        item_changed |= add_tags(&transaction, &item.id, &add, now_ms)?;
        if item_changed {
            touch(&transaction, &item.id, now_ms)?;
            changed = true;
        }
    }
    let items = reload(&transaction, &request.items)?;
    transaction.commit()?;
    Ok((items, changed))
}

/// Changes a capture's privacy. The raw content itself is never edited.
pub fn set_privacy(
    connection: &mut Connection,
    change: PrivacyChange,
    now_ms: i64,
) -> Result<(InboxItem, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = checked(
        &transaction,
        &Revisioned {
            id: change.id.clone(),
            expected_revision: change.expected_revision,
        },
    )?;
    if current.privacy == change.privacy {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE inbox_items SET privacy = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.privacy.as_str(), now_ms],
    )?;
    let item = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((item, true))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    pub(crate) fn text(value: &str) -> NewCapture {
        NewCapture {
            id: id(),
            text: Some(value.into()),
            url: None,
            attachment_id: None,
            source: Source::Inbox,
            privacy: Privacy::Standard,
            tags: Vec::new(),
            convert: None,
        }
    }

    fn revisioned(item: &InboxItem) -> Revisioned {
        Revisioned {
            id: item.id.clone(),
            expected_revision: item.revision,
        }
    }

    #[test]
    fn capture_validates_payload_and_is_idempotent() {
        let (_temp, _profile, mut db) = open();
        for (bad, field) in [
            (
                NewCapture {
                    text: Some("   ".into()),
                    ..text("")
                },
                "text",
            ),
            (
                NewCapture {
                    text: None,
                    ..text("")
                },
                "text",
            ),
            (text(&"x".repeat(MAX_TEXT_CHARS + 1)), "text"),
            (
                NewCapture {
                    url: Some("javascript:alert(1)".into()),
                    ..text("x")
                },
                "url",
            ),
            (
                NewCapture {
                    attachment_id: Some(id()),
                    ..text("x")
                },
                "attachmentId",
            ),
            (
                NewCapture {
                    id: "1".into(),
                    ..text("x")
                },
                "id",
            ),
            (
                NewCapture {
                    tags: vec!["a,b".into()],
                    ..text("x")
                },
                "tags",
            ),
        ] {
            assert_eq!(capture(&mut db, bad, NOW).unwrap_err().field, Some(field));
        }
        assert_eq!(count(&db, "SELECT count(*) FROM inbox_items"), 0);

        let request = NewCapture {
            tags: vec!["Reading".into(), " reading ".into()],
            ..text("  Read the storage engine post  ")
        };
        let item_id = request.id.clone();
        let saved = capture(&mut db, request, NOW).unwrap();
        assert!(saved.created && saved.duplicate.is_none());
        assert_eq!(
            saved.item.text.as_deref(),
            Some("Read the storage engine post")
        );
        assert_eq!(saved.item.state, State::Inbox);
        assert_eq!(saved.item.tags.len(), 1);
        let retry = NewCapture {
            id: item_id.clone(),
            ..text("Read the storage engine post")
        };
        let again = capture(&mut db, retry, NOW + 5).unwrap();
        assert!(!again.created);
        assert_eq!(again.item, saved.item);
        let clash = NewCapture {
            id: item_id,
            ..text("Something else")
        };
        assert_eq!(
            capture(&mut db, clash, NOW).unwrap_err().code,
            ErrorCode::Conflict
        );

        // A bare URL is stored as a URL capture, as entered.
        let link = capture(&mut db, text(" https://Example.com/a?b=1#c "), NOW).unwrap();
        assert_eq!(
            (link.item.text, link.item.url.as_deref()),
            (None, Some("https://Example.com/a?b=1#c"))
        );
        // Text plus a link keeps both.
        let both = capture(
            &mut db,
            NewCapture {
                url: Some("https://example.com/x".into()),
                ..text("Look at this")
            },
            NOW,
        )
        .unwrap();
        assert_eq!(both.item.text.as_deref(), Some("Look at this"));

        // File-only capture.
        let file = id();
        attachments::store(&mut db, &file, "scan.pdf", b"%PDF-1.7 data", NOW).unwrap();
        let scan = capture(
            &mut db,
            NewCapture {
                text: None,
                attachment_id: Some(file.clone()),
                source: Source::Drop,
                ..text("")
            },
            NOW,
        )
        .unwrap();
        let attachment = scan.item.attachment.unwrap();
        assert_eq!(
            (attachment.id, attachment.mime_type.as_str()),
            (file, "application/pdf")
        );
        assert_eq!(scan.item.source, Source::Drop);
    }

    #[test]
    fn duplicates_are_suggested_conservatively() {
        let (_temp, _profile, mut db) = open();
        let first = capture(&mut db, text("Buy  new running SHOES"), NOW).unwrap();
        let second = capture(&mut db, text("buy new running shoes"), NOW + 1).unwrap();
        assert_eq!(
            second.duplicate.as_ref().map(|d| &d.id),
            Some(&first.item.id)
        );
        assert!(capture(&mut db, text("buy new running shoe"), NOW)
            .unwrap()
            .duplicate
            .is_none());

        let url = capture(&mut db, text("https://example.com/watch?v=1"), NOW).unwrap();
        let same = capture(&mut db, text("HTTPS://EXAMPLE.com:443/watch?v=1#t=5"), NOW).unwrap();
        assert_eq!(same.duplicate.map(|d| d.id), Some(url.item.id.clone()));
        let other = capture(&mut db, text("https://example.com/watch?v=2"), NOW).unwrap();
        assert!(
            other.duplicate.is_none(),
            "meaningful query parameters differ"
        );

        // The user archives the new copy; archived items no longer match.
        set_archived(
            &mut db,
            ArchiveRequest {
                items: vec![revisioned(&second.item)],
                archived: true,
            },
            NOW,
        )
        .unwrap();
        set_archived(
            &mut db,
            ArchiveRequest {
                items: vec![revisioned(&first.item)],
                archived: true,
            },
            NOW,
        )
        .unwrap();
        assert!(capture(&mut db, text("Buy new running shoes"), NOW)
            .unwrap()
            .duplicate
            .is_none());
    }

    #[test]
    fn archive_and_tags_are_atomic_and_revision_checked() {
        let (_temp, _profile, mut db) = open();
        let a = capture(&mut db, text("a"), NOW).unwrap().item;
        let b = capture(&mut db, text("b"), NOW).unwrap().item;
        let stale = Revisioned {
            id: b.id.clone(),
            expected_revision: 7,
        };
        let failed = set_archived(
            &mut db,
            ArchiveRequest {
                items: vec![revisioned(&a), stale],
                archived: true,
            },
            NOW,
        );
        assert_eq!(failed.unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM inbox_items WHERE state = 'archived'"
            ),
            0,
            "bulk archive is all or nothing"
        );
        let duplicate_selection = ArchiveRequest {
            items: vec![revisioned(&a), revisioned(&a)],
            archived: true,
        };
        assert_eq!(
            set_archived(&mut db, duplicate_selection, NOW)
                .unwrap_err()
                .field,
            Some("items")
        );

        let (tagged, changed) = tag(
            &mut db,
            TagRequest {
                items: vec![revisioned(&a), revisioned(&b)],
                add: vec!["Errands".into()],
                remove: vec![],
            },
            NOW + 1,
        )
        .unwrap();
        assert!(changed);
        assert!(tagged
            .iter()
            .all(|item| item.tags[0].name == "Errands" && item.revision == 1));
        let errands = tagged[0].tags[0].id.clone();
        assert_eq!(tag_ids(&db, &a.id).unwrap(), vec![errands.clone()]);
        let too_many = TagRequest {
            items: vec![revisioned(&tagged[0])],
            add: (0..20).map(|n| format!("t{n}")).collect(),
            remove: vec![],
        };
        assert_eq!(tag(&mut db, too_many, NOW).unwrap_err().field, Some("tags"));
        let (untagged, _) = tag(
            &mut db,
            TagRequest {
                items: vec![revisioned(&tagged[0])],
                add: vec![],
                remove: vec![errands],
            },
            NOW + 2,
        )
        .unwrap();
        assert!(untagged[0].tags.is_empty());

        let (archived, _) = set_archived(
            &mut db,
            ArchiveRequest {
                items: vec![revisioned(&untagged[0])],
                archived: true,
            },
            NOW + 3,
        )
        .unwrap();
        assert_eq!(archived[0].state, State::Archived);
        let (restored, _) = set_archived(
            &mut db,
            ArchiveRequest {
                items: vec![revisioned(&archived[0])],
                archived: false,
            },
            NOW + 4,
        )
        .unwrap();
        assert_eq!(restored[0].state, State::Inbox);

        let (private, changed) = set_privacy(
            &mut db,
            PrivacyChange {
                id: restored[0].id.clone(),
                expected_revision: restored[0].revision,
                privacy: Privacy::Private,
            },
            NOW + 5,
        )
        .unwrap();
        assert!(changed);
        assert_eq!(
            (private.privacy, private.text.as_deref()),
            (Privacy::Private, Some("a"))
        );
        assert_eq!(overview(&db).unwrap().items.len(), 2);
    }
}

//! Converting an Inbox capture into an Explore item (PROJECT_BRIEF §24
//! "Inbox and organization"). Single use and transactional like the resource
//! conversion: the capture is kept as provenance, marked converted, and
//! linked through `explore_inbox_conversions`. The lead wires
//! `convert_inbox_item` into the Inbox conversion menu.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    require, title, validate, write, Category, ExploreItem, Properties, MAX_DESCRIPTION_CHARS,
    MAX_TITLE_CHARS,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{self, truncate, Privacy},
    tasks::uuid,
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxToExplore {
    pub item_id: String,
    /// Client-generated: a retry returns the same Explore item.
    pub operation_id: String,
    pub category: Category,
    /// Optional title; otherwise the capture's first text line, the link or
    /// the file name.
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreInboxConversion {
    pub item_id: String,
    pub operation_id: String,
    /// Null once the Explore item is permanently deleted; the record remains.
    pub explore_item_id: Option<String>,
    pub converted_at: i64,
    pub explore_item: Option<ExploreItem>,
    /// Whether this call converted anything (false for a pure retry).
    pub created: bool,
}

type Stored = (String, Option<String>, i64);

fn by_operation(connection: &Connection, operation: &str) -> Result<Option<Stored>> {
    Ok(connection
        .query_row(
            "SELECT inbox_item_id, explore_item_id, converted_at
             FROM explore_inbox_conversions WHERE operation_id = ?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

fn conversion(
    connection: &Connection,
    operation: &str,
    created: bool,
) -> Result<ExploreInboxConversion> {
    let (item_id, explore_item_id, converted_at) =
        by_operation(connection, operation)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    let explore_item = explore_item_id
        .as_deref()
        .map(|id| require(connection, id))
        .transpose()?;
    Ok(ExploreInboxConversion {
        item_id,
        operation_id: operation.to_owned(),
        explore_item_id,
        converted_at,
        explore_item,
        created,
    })
}

/// The Explore item an Inbox capture was converted into, if any.
pub fn for_item(connection: &Connection, item_id: &str) -> Result<Option<String>> {
    uuid(item_id, "itemId")?;
    Ok(connection
        .query_row(
            "SELECT explore_item_id FROM explore_inbox_conversions WHERE inbox_item_id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

/// Converts inside the caller's transaction.
pub fn convert_inbox_item_in(
    transaction: &Transaction<'_>,
    request: InboxToExplore,
    now_ms: i64,
) -> Result<ExploreInboxConversion> {
    uuid(&request.item_id, "itemId")?;
    uuid(&request.operation_id, "operationId")?;
    if let Some((item, ..)) = by_operation(transaction, &request.operation_id)? {
        if item != request.item_id {
            return Err(AppError::validation("operationId"));
        }
        return conversion(transaction, &request.operation_id, false);
    }
    let capture = capture::inbox::require(transaction, &request.item_id)?;
    if capture.state != capture::State::Inbox || capture.conversion.is_some() {
        // Already converted (to anything) or archived.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    // Private capture text never leaves the capture: Explore is searchable.
    let text = capture
        .text
        .as_deref()
        .filter(|_| capture.privacy == Privacy::Standard)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let first_line = text.and_then(|text| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| truncate(line, MAX_TITLE_CHARS))
    });
    let fallback = capture
        .url
        .as_deref()
        .and_then(capture::url::parse)
        .map(|link| {
            let rest = link
                .normalized
                .split_once("://")
                .map_or(link.normalized.clone(), |(_, rest)| rest.to_owned());
            truncate(rest.trim_end_matches('/'), MAX_TITLE_CHARS)
        })
        .or_else(|| {
            capture
                .attachment
                .as_ref()
                .map(|file| truncate(&file.name, MAX_TITLE_CHARS))
        });
    let title = title(
        &request
            .title
            .map(|title| title.trim().to_owned())
            .filter(|title| !title.is_empty())
            .or(first_line)
            .or(fallback)
            .unwrap_or_default(),
    )?;
    let image = capture
        .attachment
        .as_ref()
        .filter(|file| file.mime_type.starts_with("image/"))
        .map(|file| file.id.clone());
    let valid = validate(
        transaction,
        Properties {
            description: text
                .map(|text| truncate(text, MAX_DESCRIPTION_CHARS))
                .unwrap_or_default(),
            url: capture.url.clone(),
            image_attachment_id: image,
            ..Properties::default()
        },
    )?;
    let id = Uuid::new_v4().to_string();
    write::insert(
        transaction,
        &id,
        &title,
        request.category,
        &valid,
        None,
        now_ms,
    )?;
    // The capture's tags carry over.
    transaction.execute(
        "INSERT OR IGNORE INTO explore_item_tags (explore_item_id, tag_id, created_at)
         SELECT ?1, tag_id, ?2 FROM inbox_item_tags WHERE inbox_item_id = ?3",
        params![id, now_ms, capture.id],
    )?;
    transaction.execute(
        "INSERT INTO explore_inbox_conversions (inbox_item_id, explore_item_id, operation_id, converted_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![capture.id, id, request.operation_id, now_ms],
    )?;
    transaction.execute(
        "UPDATE inbox_items SET state = 'converted', updated_at = ?2, revision = revision + 1
         WHERE id = ?1",
        params![capture.id, now_ms],
    )?;
    activity::record(
        transaction,
        Activity {
            kind: ActivityKind::InboxConverted,
            entity_id: uuid(&capture.id, "itemId")?,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(uuid(&request.operation_id, "operationId")?),
        },
    )?;
    conversion(transaction, &request.operation_id, true)
}

/// Public entry point the lead wires into the Inbox conversion menu.
pub fn convert_inbox_item(
    connection: &mut Connection,
    request: InboxToExplore,
    now_ms: i64,
) -> Result<ExploreInboxConversion> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = convert_inbox_item_in(&transaction, request, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

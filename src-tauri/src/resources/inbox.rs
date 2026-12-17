//! Converting an Inbox URL or file capture into a Library resource
//! (PROJECT_BRIEF §24 "Inbox and organization"). Single use and transactional
//! like `capture::convert`: the capture is kept as provenance, marked
//! converted, and linked through `resource_inbox_conversions`. A capture whose
//! URL or file is already in the Library converts into that resource.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{create_in, require, NewResource, Resource, MAX_NOTES_CHARS, MAX_TITLE_CHARS};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{self, truncate, Privacy},
    tasks::uuid,
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxToResource {
    pub item_id: String,
    /// Client-generated: a retry returns the same resource.
    pub operation_id: String,
    /// Optional title override; otherwise the capture's first text line, the
    /// URL or the file name.
    #[serde(default)]
    pub title: Option<String>,
    /// Also link the resource to this project.
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxConversion {
    pub item_id: String,
    pub operation_id: String,
    /// Null once the resource is permanently deleted; the record remains.
    pub resource_id: Option<String>,
    /// False when the capture matched a resource already in the Library.
    pub created_resource: bool,
    pub converted_at: i64,
    /// The resource now (absent once deleted).
    pub resource: Option<Resource>,
    /// Whether this call converted anything (false for a pure retry).
    pub created: bool,
}

/// `(item, resource, created_resource, converted_at)` of a stored conversion.
type Stored = (String, Option<String>, bool, i64);

fn by_operation(connection: &Connection, operation: &str) -> Result<Option<Stored>> {
    Ok(connection
        .query_row(
            "SELECT inbox_item_id, resource_id, created_resource, converted_at
             FROM resource_inbox_conversions WHERE operation_id = ?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?)
}

fn conversion(connection: &Connection, operation: &str, created: bool) -> Result<InboxConversion> {
    let (item_id, resource_id, created_resource, converted_at) =
        by_operation(connection, operation)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    let resource = resource_id
        .as_deref()
        .map(|id| require(connection, id))
        .transpose()?;
    Ok(InboxConversion {
        item_id,
        operation_id: operation.to_owned(),
        resource_id,
        created_resource,
        converted_at,
        resource,
        created,
    })
}

/// The resource an Inbox capture was converted into, if any.
pub fn for_item(connection: &Connection, item_id: &str) -> Result<Option<String>> {
    uuid(item_id, "itemId")?;
    Ok(connection
        .query_row(
            "SELECT resource_id FROM resource_inbox_conversions WHERE inbox_item_id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

/// Converts inside the caller's transaction (for `capture::convert` wiring).
pub fn convert_inbox_item_in(
    transaction: &Transaction<'_>,
    request: InboxToResource,
    now_ms: i64,
) -> Result<InboxConversion> {
    uuid(&request.item_id, "itemId")?;
    uuid(&request.operation_id, "operationId")?;
    if let Some((item, ..)) = by_operation(transaction, &request.operation_id)? {
        // A retry after a lost reply returns the same resource.
        if item != request.item_id {
            return Err(AppError::validation("operationId"));
        }
        return conversion(transaction, &request.operation_id, false);
    }
    let item = capture::inbox::require(transaction, &request.item_id)?;
    if item.state != capture::State::Inbox || item.conversion.is_some() {
        // Already converted (to anything) or archived.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if item.url.is_none() && item.attachment.is_none() {
        // Plain text has no URL or file to keep in the Library.
        return Err(AppError::validation("itemId"));
    }
    // Private capture text never leaves the capture: resources are searchable.
    let text = item
        .text
        .as_deref()
        .filter(|_| item.privacy == Privacy::Standard)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let first_line = text.and_then(|text| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| truncate(line, MAX_TITLE_CHARS))
    });
    let title = request
        .title
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty())
        .or(first_line);
    let new = NewResource {
        id: Uuid::new_v4().to_string(),
        // A capture with both keeps its file on the capture; the URL wins.
        url: item.url.clone(),
        attachment_id: if item.url.is_none() {
            item.attachment.as_ref().map(|a| a.id.clone())
        } else {
            None
        },
        title,
        notes: text.map(|text| truncate(text, MAX_NOTES_CHARS)),
        content_type: None,
        tags: Vec::new(),
        project_id: request.project_id,
    };
    let result = create_in(transaction, new, now_ms)?;
    if result.created {
        // The capture's tags carry over (bounded by the capture's own limit).
        transaction.execute(
            "INSERT OR IGNORE INTO resource_tags (resource_id, tag_id, created_at)
             SELECT ?1, tag_id, ?2 FROM inbox_item_tags WHERE inbox_item_id = ?3",
            params![result.resource.id, now_ms, item.id],
        )?;
    }
    transaction.execute(
        "INSERT INTO resource_inbox_conversions
             (inbox_item_id, resource_id, operation_id, created_resource, converted_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            item.id,
            result.resource.id,
            request.operation_id,
            result.created,
            now_ms
        ],
    )?;
    transaction.execute(
        "UPDATE inbox_items SET state = 'converted', updated_at = ?2, revision = revision + 1
         WHERE id = ?1",
        params![item.id, now_ms],
    )?;
    activity::record(
        transaction,
        Activity {
            kind: ActivityKind::InboxConverted,
            entity_id: uuid(&item.id, "itemId")?,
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
    request: InboxToResource,
    now_ms: i64,
) -> Result<InboxConversion> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = convert_inbox_item_in(&transaction, request, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

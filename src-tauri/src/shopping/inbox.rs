//! Converting an Inbox capture into a shopping item (PROJECT_BRIEF §24
//! "Inbox and organization"). Single use and transactional like
//! `resources::inbox`: the capture is kept as provenance, marked converted,
//! and linked through `shopping_inbox_conversions`. A retry with the same
//! operation id returns the same item.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;

use super::{require_item, write, InboxToShopping, Item, MAX_NAME_CHARS, MAX_NOTES_CHARS};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{self, bump_guard, truncate, Privacy},
    tasks::uuid,
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxConversion {
    pub inbox_item_id: String,
    pub operation_id: String,
    /// Null if the shopping item is ever deleted; the record remains.
    pub shopping_item_id: Option<String>,
    pub converted_at: i64,
    pub item: Option<Item>,
    /// Whether this call converted anything (false for a pure retry).
    pub created: bool,
}

type Stored = (String, Option<String>, i64);

fn by_operation(connection: &Connection, operation: &str) -> Result<Option<Stored>> {
    Ok(connection
        .query_row(
            "SELECT inbox_item_id, shopping_item_id, converted_at
             FROM shopping_inbox_conversions WHERE operation_id = ?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

fn conversion(connection: &Connection, operation: &str, created: bool) -> Result<InboxConversion> {
    let (inbox_item_id, shopping_item_id, converted_at) =
        by_operation(connection, operation)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    let item = shopping_item_id
        .as_deref()
        .map(|id| require_item(connection, id))
        .transpose()?;
    Ok(InboxConversion {
        inbox_item_id,
        operation_id: operation.to_owned(),
        shopping_item_id,
        converted_at,
        item,
        created,
    })
}

/// The shopping item an Inbox capture was converted into, if any.
pub fn for_inbox_item(connection: &Connection, inbox_item_id: &str) -> Result<Option<String>> {
    uuid(inbox_item_id, "itemId")?;
    Ok(connection
        .query_row(
            "SELECT shopping_item_id FROM shopping_inbox_conversions WHERE inbox_item_id = ?1",
            [inbox_item_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

/// `host/path` of a link, for a capture with only a URL.
fn link_name(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    truncate(rest.trim_end_matches('/'), MAX_NAME_CHARS)
}

/// Converts inside the caller's transaction (for the lead's Inbox wiring).
pub fn convert_inbox_item_in(
    transaction: &Transaction<'_>,
    request: InboxToShopping,
    now_ms: i64,
) -> Result<InboxConversion> {
    uuid(&request.item_id, "itemId")?;
    let operation = uuid(&request.operation_id, "operationId")?;
    uuid(&request.shopping_item_id, "shoppingItemId")?;
    if let Some((item, ..)) = by_operation(transaction, &request.operation_id)? {
        if item != request.item_id {
            return Err(AppError::validation("operationId"));
        }
        return conversion(transaction, &request.operation_id, false);
    }
    let capture = capture::inbox::require(transaction, &request.item_id)?;
    if capture.revision != request.expected_revision
        || capture.state != capture::inbox::State::Inbox
        || capture.conversion.is_some()
    {
        // Already converted (to anything) or archived.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(capture.revision)?;
    // Private capture text never leaves the capture: items are searchable.
    let text = capture
        .text
        .as_deref()
        .filter(|_| capture.privacy == Privacy::Standard)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let first_line = text
        .and_then(|text| text.lines().next())
        .map(|line| truncate(line.trim(), MAX_NAME_CHARS));
    let url = capture.url.clone();
    let chosen = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or(first_line)
        .or_else(|| {
            url.as_deref()
                .filter(|_| capture.privacy == Privacy::Standard)
                .map(link_name)
        })
        .ok_or(AppError::validation("name"))?;
    // The rest of the capture's text becomes the notes.
    let notes = text
        .and_then(|text| text.split_once('\n'))
        .map(|(_, rest)| rest.trim())
        .filter(|rest| !rest.is_empty())
        .map(|rest| truncate(rest, MAX_NOTES_CHARS))
        .unwrap_or_default();
    let url = url.filter(|_| capture.privacy == Privacy::Standard);
    let valid = write::fields(
        &chosen,
        1,
        "",
        None,
        None,
        url.as_deref(),
        "",
        None,
        "",
        &notes,
    )?;
    let result = write::create_in(
        transaction,
        &request.shopping_item_id,
        request.collection,
        &valid,
        now_ms,
    )?;
    if !result.created {
        // The client id names an item that already exists.
        return Err(AppError::validation("shoppingItemId"));
    }
    transaction.execute(
        "INSERT INTO shopping_inbox_conversions
             (inbox_item_id, shopping_item_id, operation_id, converted_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            capture.id,
            request.shopping_item_id,
            request.operation_id,
            now_ms
        ],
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
            operation_id: Some(operation),
        },
    )?;
    conversion(transaction, &request.operation_id, true)
}

/// Public entry point the lead wires into the Inbox inspector.
pub fn convert_inbox_item(
    connection: &mut Connection,
    request: InboxToShopping,
    now_ms: i64,
) -> Result<InboxConversion> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = convert_inbox_item_in(&transaction, request, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

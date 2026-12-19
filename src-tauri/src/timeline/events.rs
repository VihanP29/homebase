//! Hide, unhide and delete recorded activity events. Events have no
//! revision: hiding is idempotent, and a delete needs explicit confirmation.

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Deserialize;

use crate::{tasks::uuid, AppError, ErrorCode, Result};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventHidden {
    pub id: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventDelete {
    pub id: String,
    /// Must be true: deleting removes the event from history permanently.
    pub confirmed: bool,
}

/// Hides or shows an event. Returns whether anything changed.
pub fn set_event_hidden(
    connection: &mut Connection,
    change: EventHidden,
    now_ms: i64,
) -> Result<bool> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let hidden_at: Option<i64> = transaction
        .query_row(
            "SELECT hidden_at FROM activity_events WHERE id = ?1",
            [&change.id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    if hidden_at.is_some() == change.hidden {
        transaction.commit()?;
        return Ok(false);
    }
    transaction.execute(
        "UPDATE activity_events SET hidden_at = ?2 WHERE id = ?1",
        params![change.id, change.hidden.then_some(now_ms)],
    )?;
    transaction.commit()?;
    Ok(true)
}

pub fn delete_event(connection: &mut Connection, request: EventDelete) -> Result<()> {
    uuid(&request.id, "id")?;
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let deleted =
        transaction.execute("DELETE FROM activity_events WHERE id = ?1", [&request.id])?;
    if deleted != 1 {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    transaction.commit()?;
    Ok(())
}

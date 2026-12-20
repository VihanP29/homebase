//! Wishlist rediscovery: older wishlist and future-purchase items come back
//! to the surface now and then, so a saved idea is reconsidered rather than
//! forgotten. Keep hides an item for [`INTERVAL_DAYS`], snooze for a chosen
//! number of days, and dismiss for good (the item stays in its collection).
//! Changes check and advance the item's revision to guard concurrent actions.

use rusqlite::{params, Connection, TransactionBehavior};
use serde::Serialize;

use super::{require_item, Item, RediscoveryAction, RediscoveryChange, Status};
use crate::{capture::bump_guard, tasks::uuid, AppError, ErrorCode, Result};

const DAY_MS: i64 = 86_400_000;
/// An item must be this old, and unsurfaced for this long, to come back.
pub const INTERVAL_DAYS: i64 = 30;
/// Items resurfaced at a time.
pub const LIMIT: i64 = 5;
pub const MAX_SNOOZE_DAYS: i64 = 365;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RediscoveryEntry {
    pub item_id: String,
    /// Whole days since the item was saved (the "why shown").
    pub saved_days_ago: i64,
    pub last_surfaced_at: Option<i64>,
}

pub fn rediscovery(connection: &Connection, now_ms: i64) -> Result<Vec<RediscoveryEntry>> {
    let cutoff = now_ms - INTERVAL_DAYS * DAY_MS;
    let mut statement = connection.prepare(
        "SELECT i.id, i.created_at, r.last_surfaced_at FROM shopping_items i
         LEFT JOIN shopping_rediscovery r ON r.item_id = i.id
         WHERE i.collection IN ('wishlist', 'future') AND i.status = 'needed'
           AND i.archived_at IS NULL AND i.created_at <= ?1
           AND r.dismissed_at IS NULL
           AND coalesce(r.snoozed_until, r.last_surfaced_at + ?3, 0) <= ?2
         ORDER BY coalesce(r.last_surfaced_at, 0), i.created_at, i.id
         LIMIT ?4",
    )?;
    let rows = statement
        .query_map(
            params![cutoff, now_ms, INTERVAL_DAYS * DAY_MS, LIMIT],
            |row| {
                let created: i64 = row.get(1)?;
                Ok(RediscoveryEntry {
                    item_id: row.get(0)?,
                    saved_days_ago: (now_ms - created).max(0) / DAY_MS,
                    last_surfaced_at: row.get(2)?,
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Keep, snooze, dismiss or reset.
pub fn set_rediscovery(
    connection: &mut Connection,
    change: RediscoveryChange,
    now_ms: i64,
) -> Result<(Item, bool)> {
    uuid(&change.item_id, "itemId")?;
    let snooze_until = match (change.action, change.days) {
        (RediscoveryAction::Snooze, Some(days)) if (1..=MAX_SNOOZE_DAYS).contains(&days) => {
            Some(now_ms + days * DAY_MS)
        }
        (RediscoveryAction::Snooze, _) => return Err(AppError::validation("days")),
        (_, Some(_)) => return Err(AppError::validation("days")),
        _ => None,
    };
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = require_item(&transaction, &change.item_id)?;
    if item.revision != change.expected_revision
        || !item.collection.discretionary()
        || item.status != Status::Needed
        || item.archived_at.is_some()
    {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(item.revision)?;
    let changed = match change.action {
        RediscoveryAction::Reset => transaction.execute(
            "DELETE FROM shopping_rediscovery WHERE item_id = ?1",
            [&change.item_id],
        )?,
        action => {
            let (surfaced, snoozed, dismissed) = match action {
                RediscoveryAction::Keep => (Some(now_ms), None, None),
                RediscoveryAction::Snooze => (Some(now_ms), snooze_until, None),
                _ => (Some(now_ms), None, Some(now_ms)),
            };
            transaction.execute(
                "INSERT INTO shopping_rediscovery
                     (item_id, last_surfaced_at, snoozed_until, dismissed_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?2)
                 ON CONFLICT (item_id) DO UPDATE SET last_surfaced_at = excluded.last_surfaced_at,
                     snoozed_until = excluded.snoozed_until,
                     dismissed_at = coalesce(shopping_rediscovery.dismissed_at, excluded.dismissed_at),
                     updated_at = excluded.updated_at",
                params![change.item_id, surfaced, snoozed, dismissed],
            )?
        }
    };
    if changed == 0 {
        return Ok((item, false));
    }
    transaction.execute(
        "UPDATE shopping_items SET updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![item.id, now_ms],
    )?;
    let item = require_item(&transaction, &item.id)?;
    transaction.commit()?;
    Ok((item, true))
}

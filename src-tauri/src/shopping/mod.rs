//! Shopping and wishlists (M6 Agent T, PROJECT_BRIEF §20). The item row is
//! 027's `shopping_items` (ADR-055); `029_shopping.sql` adds purchase
//! history, wishlist rediscovery state and Inbox conversions.
//!
//! - Items live in one of seven collections, can move between them, be
//!   reordered within one, and be archived and restored. Edits check a
//!   revision; creates take a client id so a retry returns the same item.
//! - Marking an item purchased records a purchase (date, optional actual
//!   price) and `shopping.purchased` (no text, no amounts). It never creates
//!   an expense.
//! - The user may then confirm one expense ([`confirm_expense`]). It goes
//!   through `money::insert_transaction` with source `shopping` and the item
//!   id, so a retried confirmation, with the same or a new client id, never
//!   creates a second expense.
//! - Marking an item needed again keeps its confirmed expense: the expense is
//!   the user's financial record and lives in Finances.

mod inbox;
mod rediscover;
#[cfg(test)]
mod tests;
mod write;

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::{tasks::uuid, AppError, ErrorCode, Result};

pub use inbox::{convert_inbox_item, convert_inbox_item_in, for_inbox_item, InboxConversion};
pub use rediscover::{rediscovery, set_rediscovery, RediscoveryEntry};
pub use write::{
    archive_item, confirm_expense, create_item, edit_item, mark_purchased, move_item,
    reorder_items, set_status, CreateResult, ExpenseResult,
};

pub const MAX_NAME_CHARS: usize = 200;
pub const MAX_UNIT_CHARS: usize = 20;
pub const MAX_CATEGORY_CHARS: usize = 80;
pub const MAX_STORE_CHARS: usize = 120;
pub const MAX_NOTES_CHARS: usize = 2000;
pub const MAX_QUANTITY: i64 = 9999;
/// Purchases returned in the overview's history (newest first).
pub const HISTORY_LIMIT: i64 = 200;
/// Items in one reorder request.
pub const MAX_REORDER: usize = 500;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub(crate) fn parse(value: &str) -> rusqlite::Result<Self> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(rusqlite::Error::InvalidColumnType(
                        0,
                        stringify!($name).into(),
                        rusqlite::types::Type::Text,
                    )),
                }
            }
        }
    };
}

text_enum!(Collection {
    Groceries => "groceries",
    Household => "household",
    Clothing => "clothing",
    Technology => "technology",
    Gifts => "gifts",
    Wishlist => "wishlist",
    Future => "future",
});

text_enum!(Status {
    Needed => "needed",
    Purchased => "purchased",
    Skipped => "skipped",
});

impl Collection {
    /// Discretionary collections that rediscovery resurfaces.
    pub fn discretionary(self) -> bool {
        matches!(self, Self::Wishlist | Self::Future)
    }
}

/// One purchase (history row). Undone purchases are never returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    pub id: String,
    pub item_id: String,
    /// The item's name now (history follows renames).
    pub name: String,
    pub collection: Collection,
    pub purchased_at: i64,
    pub purchased_date: String,
    pub quantity: i64,
    pub actual_price_minor: Option<i64>,
    pub currency: Option<String>,
    /// Set on the purchase whose expense the user confirmed.
    pub expense_transaction_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub collection: Collection,
    pub name: String,
    pub quantity: i64,
    pub unit: String,
    pub estimated_price_minor: Option<i64>,
    pub currency: Option<String>,
    pub url: Option<String>,
    pub category: String,
    pub priority: Option<i64>,
    pub store: String,
    pub status: Status,
    pub notes: String,
    pub purchased_at: Option<i64>,
    pub purchased_date: Option<String>,
    /// Only after the user confirmed an expense; kept when needed again.
    pub expense_transaction_id: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    /// The current purchase while the item is purchased.
    pub purchase: Option<Purchase>,
    /// Purchases of this item, ever (not undone).
    pub purchase_count: i64,
    /// The Inbox capture this item came from, if any.
    pub inbox_item_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionCount {
    pub collection: Collection,
    pub needed: i64,
    pub purchased: i64,
}

/// An expense category the purchase dialog may file the expense under
/// (027's `finance_categories`, read with plain SQL).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Every item, archived ones included, by collection then order.
    pub items: Vec<Item>,
    /// Every collection in brief order, archived items excluded.
    pub counts: Vec<CollectionCount>,
    /// Recent purchases, newest first (at most [`HISTORY_LIMIT`]).
    pub history: Vec<Purchase>,
    /// Older wishlist and future items to resurface now.
    pub rediscovery: Vec<RediscoveryEntry>,
    /// Finance's default currency, for new prices.
    pub default_currency: String,
    pub expense_categories: Vec<CategoryOption>,
}

// ---- Requests ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewItem {
    /// Client-generated so a retried create returns the same item.
    pub id: String,
    pub collection: Collection,
    pub name: String,
    #[serde(default = "one")]
    pub quantity: i64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub estimated_price_minor: Option<i64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub store: String,
    #[serde(default)]
    pub notes: String,
}

fn one() -> i64 {
    1
}

/// Full replacement of an item's editable fields, guarded by its revision.
/// The collection changes through [`MoveChange`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    pub quantity: i64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub estimated_price_minor: Option<i64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub store: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveChange {
    pub id: String,
    pub expected_revision: i64,
    pub collection: Collection,
}

/// The full new order of a collection, a prefix, or a permutation of selected positions.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReorderRequest {
    pub collection: Collection,
    pub ids: Vec<String>,
    pub expected_revisions: HashMap<String, i64>,
    #[serde(default)]
    pub preserve_unlisted_positions: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveChange {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PurchaseRequest {
    pub id: String,
    pub expected_revision: i64,
    /// Client-generated: a retry after a lost reply changes nothing.
    pub purchase_id: String,
    /// Local `YYYY-MM-DD`.
    pub purchased_date: String,
    #[serde(default)]
    pub actual_price_minor: Option<i64>,
    /// Defaults to the item's currency when an actual price is given.
    #[serde(default)]
    pub currency: Option<String>,
}

/// Needed again or skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenStatus {
    Needed,
    Skipped,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StatusChange {
    pub id: String,
    pub expected_revision: i64,
    pub status: OpenStatus,
    /// The purchase was a mistake: hide it from history (the row is kept).
    /// Otherwise (a restock) the purchase stays in history.
    #[serde(default)]
    pub undo_purchase: bool,
}

/// The user's confirmation that a purchase was an expense.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExpenseConfirmation {
    pub item_id: String,
    pub expected_revision: i64,
    /// Client-generated transaction id.
    pub transaction_id: String,
    pub amount_minor: i64,
    pub currency: String,
    /// Defaults to the purchase date.
    #[serde(default)]
    pub local_date: Option<String>,
    #[serde(default)]
    pub category_id: Option<String>,
    /// Defaults to the item's name.
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RediscoveryAction {
    /// Still wanted: hide it for a rediscovery interval.
    Keep,
    Snooze,
    /// Never resurface this item again (it stays in its collection).
    Dismiss,
    /// Forget earlier keep, snooze and dismiss choices.
    Reset,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RediscoveryChange {
    pub item_id: String,
    pub expected_revision: i64,
    pub action: RediscoveryAction,
    /// Snooze only: 1–365 days.
    #[serde(default)]
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxToShopping {
    pub item_id: String,
    pub expected_revision: i64,
    /// Client-generated: a retry returns the same shopping item.
    pub operation_id: String,
    /// Client id for the new shopping item.
    pub shopping_item_id: String,
    pub collection: Collection,
    /// Optional name; otherwise the capture's first line or the URL. A
    /// private capture needs one (its text never leaves the capture).
    #[serde(default)]
    pub name: Option<String>,
}

// ---- Validation ----

pub(crate) fn name(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::validation("name"));
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn short(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn long(value: &str, max: usize, field: &'static str) -> Result<String> {
    if value.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(value.to_owned())
}

/// An absolute http(s) link without credentials, kept as typed.
pub(crate) fn link(value: Option<&str>) -> Result<Option<String>> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => crate::capture::url::parse(value)
            .map(|url| Some(url.original))
            .ok_or(AppError::validation("url")),
    }
}

pub(crate) fn price(
    minor: Option<i64>,
    currency: Option<&str>,
    field: &'static str,
) -> Result<(Option<i64>, Option<String>)> {
    match (minor, currency.map(str::trim).filter(|c| !c.is_empty())) {
        (None, _) => Ok((None, None)),
        (Some(minor), _) if !(0..=crate::money::MAX_MINOR).contains(&minor) => {
            Err(AppError::validation(field))
        }
        (Some(_), None) => Err(AppError::validation("currency")),
        (Some(minor), Some(code)) => {
            Ok((Some(minor), Some(crate::money::currency(code, "currency")?)))
        }
    }
}

// ---- Reads ----

const ITEM_COLUMNS: &str =
    "i.id, i.collection, i.name, i.quantity, i.unit, i.estimated_price_minor,
    i.currency, i.url, i.category, i.priority, i.store, i.status, i.notes, i.purchased_at,
    i.purchased_date, i.expense_transaction_id, i.sort_order, i.created_at, i.updated_at,
    i.archived_at, i.revision,
    (SELECT count(*) FROM shopping_purchases p WHERE p.item_id = i.id AND p.undone_at IS NULL),
    (SELECT c.inbox_item_id FROM shopping_inbox_conversions c WHERE c.shopping_item_id = i.id
        ORDER BY c.converted_at LIMIT 1)";

fn item_row(row: &Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: row.get(0)?,
        collection: Collection::parse(&row.get::<_, String>(1)?)?,
        name: row.get(2)?,
        quantity: row.get(3)?,
        unit: row.get(4)?,
        estimated_price_minor: row.get(5)?,
        currency: row.get(6)?,
        url: row.get(7)?,
        category: row.get(8)?,
        priority: row.get(9)?,
        store: row.get(10)?,
        status: Status::parse(&row.get::<_, String>(11)?)?,
        notes: row.get(12)?,
        purchased_at: row.get(13)?,
        purchased_date: row.get(14)?,
        expense_transaction_id: row.get(15)?,
        sort_order: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
        archived_at: row.get(19)?,
        revision: row.get(20)?,
        purchase: None,
        purchase_count: row.get(21)?,
        inbox_item_id: row.get(22)?,
    })
}

const PURCHASE_COLUMNS: &str = "p.id, p.item_id, i.name, i.collection, p.purchased_at,
    p.purchased_date, p.quantity, p.actual_price_minor, p.currency, p.expense_transaction_id";

fn purchase_row(row: &Row<'_>) -> rusqlite::Result<Purchase> {
    Ok(Purchase {
        id: row.get(0)?,
        item_id: row.get(1)?,
        name: row.get(2)?,
        collection: Collection::parse(&row.get::<_, String>(3)?)?,
        purchased_at: row.get(4)?,
        purchased_date: row.get(5)?,
        quantity: row.get(6)?,
        actual_price_minor: row.get(7)?,
        currency: row.get(8)?,
        expense_transaction_id: row.get(9)?,
    })
}

/// The latest purchase of an item that is not undone.
pub(crate) fn current_purchase(connection: &Connection, item: &str) -> Result<Option<Purchase>> {
    Ok(connection
        .query_row(
            &format!(
                "SELECT {PURCHASE_COLUMNS} FROM shopping_purchases p
                 JOIN shopping_items i ON i.id = p.item_id
                 WHERE p.item_id = ?1 AND p.undone_at IS NULL
                 ORDER BY p.rowid DESC LIMIT 1"
            ),
            [item],
            purchase_row,
        )
        .optional()?)
}

fn current_purchases(connection: &Connection) -> Result<HashMap<String, Purchase>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {PURCHASE_COLUMNS} FROM shopping_purchases p
         JOIN shopping_items i ON i.id = p.item_id
         WHERE i.status = 'purchased' AND p.undone_at IS NULL
         ORDER BY p.rowid"
    ))?;
    let rows = statement.query_map([], purchase_row)?;
    let mut map = HashMap::new();
    for row in rows {
        let purchase = row?;
        // Later rows win: the newest purchase is the current one.
        map.insert(purchase.item_id.clone(), purchase);
    }
    Ok(map)
}

pub(crate) fn load_items(connection: &Connection, id: Option<&str>) -> Result<Vec<Item>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {ITEM_COLUMNS} FROM shopping_items i WHERE ?1 IS NULL OR i.id = ?1
         ORDER BY i.archived_at IS NOT NULL, i.collection, i.status != 'needed', i.sort_order,
                  i.created_at, i.id"
    ))?;
    let mut items = statement
        .query_map([id], item_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut purchases = match id {
        Some(id) => current_purchase(connection, id)?
            .map(|p| HashMap::from([(id.to_owned(), p)]))
            .unwrap_or_default(),
        None => current_purchases(connection)?,
    };
    for item in &mut items {
        if item.status == Status::Purchased {
            item.purchase = purchases.remove(&item.id);
        }
    }
    Ok(items)
}

pub fn get_item(connection: &Connection, id: &str) -> Result<Option<Item>> {
    uuid(id, "id")?;
    Ok(load_items(connection, Some(id))?.pop())
}

pub fn require_item(connection: &Connection, id: &str) -> Result<Item> {
    get_item(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Purchases newest first, undone ones excluded.
pub fn history(connection: &Connection, limit: i64) -> Result<Vec<Purchase>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {PURCHASE_COLUMNS} FROM shopping_purchases p
         JOIN shopping_items i ON i.id = p.item_id
         WHERE p.undone_at IS NULL
         ORDER BY p.purchased_date DESC, p.purchased_at DESC, p.rowid DESC LIMIT ?1"
    ))?;
    let rows = statement
        .query_map([limit], purchase_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn counts(connection: &Connection) -> Result<Vec<CollectionCount>> {
    let mut statement = connection.prepare(
        "SELECT collection, sum(status = 'needed'), sum(status = 'purchased') FROM shopping_items
         WHERE archived_at IS NULL GROUP BY collection",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (collection, needed, purchased) = row?;
        map.insert(collection, (needed, purchased));
    }
    Ok(Collection::ALL
        .iter()
        .map(|collection| {
            let (needed, purchased) = map.get(collection.as_str()).copied().unwrap_or((0, 0));
            CollectionCount {
                collection: *collection,
                needed,
                purchased,
            }
        })
        .collect())
}

pub(crate) fn default_currency(connection: &Connection) -> Result<String> {
    Ok(connection
        .query_row(
            "SELECT default_currency FROM finance_settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| "USD".to_owned()))
}

fn expense_categories(connection: &Connection) -> Result<Vec<CategoryOption>> {
    let mut statement = connection.prepare(
        "SELECT id, name FROM finance_categories WHERE kind = 'expense' AND archived_at IS NULL
         ORDER BY sort_order, lower(name), id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(CategoryOption {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn overview(connection: &Connection, now_ms: i64) -> Result<Overview> {
    Ok(Overview {
        items: load_items(connection, None)?,
        counts: counts(connection)?,
        history: history(connection, HISTORY_LIMIT)?,
        rediscovery: rediscovery(connection, now_ms)?,
        default_currency: default_currency(connection)?,
        expense_categories: expense_categories(connection)?,
    })
}

/// Checks the schema `029_shopping.sql` introduced (from version 29 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, item_id, purchased_at, purchased_date, quantity, actual_price_minor, currency,
                expense_transaction_id, undone_at FROM shopping_purchases LIMIT 0",
        "SELECT item_id, last_surfaced_at, snoozed_until, dismissed_at, updated_at
         FROM shopping_rediscovery LIMIT 0",
        "SELECT inbox_item_id, shopping_item_id, operation_id, converted_at
         FROM shopping_inbox_conversions LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let indexes: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type = 'index' AND name IN
             ('shopping_purchases_by_item', 'shopping_purchases_recent',
              'shopping_inbox_conversions_by_item')",
        [],
        |row| row.get(0),
    )?;
    if indexes != 3 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

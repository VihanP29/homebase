//! Shopping writes. Edits and status changes check a revision; creates take
//! a client id so a retry returns the original item. Every related change
//! (status and purchase row, expense and item link) commits together.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;

use super::{
    current_purchase, link, long, name, price, require_item, short, ArchiveChange, Collection,
    ExpenseConfirmation, Item, ItemEdit, MoveChange, NewItem, OpenStatus, PurchaseRequest,
    ReorderRequest, Status, StatusChange, MAX_CATEGORY_CHARS, MAX_NOTES_CHARS, MAX_QUANTITY,
    MAX_REORDER, MAX_STORE_CHARS, MAX_UNIT_CHARS,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::bump_guard,
    money::{self, NewTransaction, Source},
    tasks::uuid,
    time, AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub item: Item,
    /// Whether this call inserted the item (false for a retried create).
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseResult {
    pub item: Item,
    /// The item's one expense (new or the one recorded earlier).
    pub transaction_id: String,
    /// Whether this call created the expense (false for any retry).
    pub created: bool,
    #[serde(skip)]
    pub changed: bool,
}

/// Validated editable fields shared by create and edit.
#[derive(PartialEq)]
pub(crate) struct Fields {
    pub name: String,
    pub quantity: i64,
    pub unit: String,
    pub estimated_price_minor: Option<i64>,
    pub currency: Option<String>,
    pub url: Option<String>,
    pub category: String,
    pub priority: Option<i64>,
    pub store: String,
    pub notes: String,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fields(
    name_value: &str,
    quantity: i64,
    unit: &str,
    estimated_price_minor: Option<i64>,
    currency: Option<&str>,
    url: Option<&str>,
    category: &str,
    priority: Option<i64>,
    store: &str,
    notes: &str,
) -> Result<Fields> {
    let name = name(name_value)?;
    if !(1..=MAX_QUANTITY).contains(&quantity) {
        return Err(AppError::validation("quantity"));
    }
    let unit = short(unit, MAX_UNIT_CHARS, "unit")?;
    let (estimated_price_minor, currency) =
        price(estimated_price_minor, currency, "estimatedPriceMinor")?;
    let url = link(url)?;
    let category = short(category, MAX_CATEGORY_CHARS, "category")?;
    if priority.is_some_and(|value| !(1..=3).contains(&value)) {
        return Err(AppError::validation("priority"));
    }
    let store = short(store, MAX_STORE_CHARS, "store")?;
    let notes = long(notes, MAX_NOTES_CHARS, "notes")?;
    Ok(Fields {
        name,
        quantity,
        unit,
        estimated_price_minor,
        currency,
        url,
        category,
        priority,
        store,
        notes,
    })
}

fn next_order(transaction: &Transaction<'_>, collection: Collection) -> Result<i64> {
    Ok(transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM shopping_items WHERE collection = ?1",
        [collection.as_str()],
        |row| row.get(0),
    )?)
}

/// Inserts inside the caller's transaction (also used by Inbox conversion).
pub(crate) fn create_in(
    transaction: &Transaction<'_>,
    id: &str,
    collection: Collection,
    valid: &Fields,
    now_ms: i64,
) -> Result<CreateResult> {
    uuid(id, "id")?;
    if let Some(existing) = super::get_item(transaction, id)? {
        // A retried create after a lost reply; other content is a conflict.
        return if existing.name == valid.name && existing.collection == collection {
            Ok(CreateResult {
                item: existing,
                created: false,
            })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let sort_order = next_order(transaction, collection)?;
    transaction.execute(
        "INSERT INTO shopping_items (id, collection, name, quantity, unit, estimated_price_minor,
             currency, url, category, priority, store, notes, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
        params![
            id,
            collection.as_str(),
            valid.name,
            valid.quantity,
            valid.unit,
            valid.estimated_price_minor,
            valid.currency,
            valid.url,
            valid.category,
            valid.priority,
            valid.store,
            valid.notes,
            sort_order,
            now_ms
        ],
    )?;
    Ok(CreateResult {
        item: require_item(transaction, id)?,
        created: true,
    })
}

pub fn create_item(connection: &mut Connection, new: NewItem, now_ms: i64) -> Result<CreateResult> {
    uuid(&new.id, "id")?;
    let valid = fields(
        &new.name,
        new.quantity,
        &new.unit,
        new.estimated_price_minor,
        new.currency.as_deref(),
        new.url.as_deref(),
        &new.category,
        new.priority,
        &new.store,
        &new.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = create_in(&transaction, &new.id, new.collection, &valid, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Item> {
    uuid(id, "id")?;
    let item = require_item(transaction, id)?;
    if item.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(item.revision)?;
    Ok(item)
}

/// An archived item is read-only until restored.
fn writable(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Item> {
    let item = current(transaction, id, expected)?;
    if item.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(item)
}

fn reload_commit(transaction: Transaction<'_>, id: &str) -> Result<(Item, bool)> {
    let item = require_item(&transaction, id)?;
    transaction.commit()?;
    Ok((item, true))
}

pub fn edit_item(connection: &mut Connection, edit: ItemEdit, now_ms: i64) -> Result<(Item, bool)> {
    uuid(&edit.id, "id")?;
    let valid = fields(
        &edit.name,
        edit.quantity,
        &edit.unit,
        edit.estimated_price_minor,
        edit.currency.as_deref(),
        edit.url.as_deref(),
        &edit.category,
        edit.priority,
        &edit.store,
        &edit.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = writable(&transaction, &edit.id, edit.expected_revision)?;
    let before = Fields {
        name: item.name.clone(),
        quantity: item.quantity,
        unit: item.unit.clone(),
        estimated_price_minor: item.estimated_price_minor,
        currency: item.currency.clone(),
        url: item.url.clone(),
        category: item.category.clone(),
        priority: item.priority,
        store: item.store.clone(),
        notes: item.notes.clone(),
    };
    if before == valid {
        return Ok((item, false));
    }
    transaction.execute(
        "UPDATE shopping_items SET name = ?2, quantity = ?3, unit = ?4, estimated_price_minor = ?5,
             currency = ?6, url = ?7, category = ?8, priority = ?9, store = ?10, notes = ?11,
             updated_at = ?12, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            valid.name,
            valid.quantity,
            valid.unit,
            valid.estimated_price_minor,
            valid.currency,
            valid.url,
            valid.category,
            valid.priority,
            valid.store,
            valid.notes,
            now_ms
        ],
    )?;
    reload_commit(transaction, &edit.id)
}

/// Moves to another collection, at the end of its order.
pub fn move_item(
    connection: &mut Connection,
    change: MoveChange,
    now_ms: i64,
) -> Result<(Item, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = writable(&transaction, &change.id, change.expected_revision)?;
    if item.collection == change.collection {
        return Ok((item, false));
    }
    let order = next_order(&transaction, change.collection)?;
    transaction.execute(
        "UPDATE shopping_items SET collection = ?2, sort_order = ?3, updated_at = ?4,
             revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.collection.as_str(), order, now_ms],
    )?;
    // A move out of the wishlist starts rediscovery afresh if it comes back.
    transaction.execute(
        "DELETE FROM shopping_rediscovery WHERE item_id = ?1",
        [&change.id],
    )?;
    reload_commit(transaction, &change.id)
}

/// Sets the order of a collection's items against the client's revisions.
/// Ids not listed keep their relative order after the listed ones.
pub fn reorder_items(
    connection: &mut Connection,
    request: ReorderRequest,
    now_ms: i64,
) -> Result<(Vec<Item>, bool)> {
    if request.ids.is_empty()
        || request.ids.len() > MAX_REORDER
        || request.ids.len() != request.expected_revisions.len()
    {
        return Err(AppError::validation("ids"));
    }
    let mut seen = std::collections::HashSet::new();
    for id in &request.ids {
        uuid(id, "ids")?;
        if !seen.insert(id.as_str()) || !request.expected_revisions.contains_key(id) {
            return Err(AppError::validation("ids"));
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut statement = transaction.prepare(
        "SELECT id, sort_order, revision FROM shopping_items WHERE collection = ?1 AND archived_at IS NULL
         ORDER BY sort_order, created_at, id",
    )?;
    let existing = statement
        .query_map([request.collection.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, i64>(1)?, row.get::<_, i64>(2)?),
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(statement);
    let positions: std::collections::HashMap<_, _> = existing
        .iter()
        .map(|(id, state)| (id.as_str(), *state))
        .collect();
    for id in &request.ids {
        let (_, revision) = positions
            .get(id.as_str())
            .ok_or(AppError::validation("ids"))?;
        if request.expected_revisions[id] != *revision {
            return Err(AppError::new(ErrorCode::Conflict));
        }
    }
    let existing_ids = existing.iter().map(|(id, _)| id);
    let order: Vec<&String> = if request.preserve_unlisted_positions {
        let mut reordered = request.ids.iter();
        existing_ids
            .map(|id| {
                if seen.contains(id.as_str()) {
                    reordered
                        .next()
                        .expect("every requested item has a position")
                } else {
                    id
                }
            })
            .collect()
    } else {
        request
            .ids
            .iter()
            .chain(existing_ids.filter(|id| !seen.contains(id.as_str())))
            .collect()
    };
    let mut changed = false;
    for (position, id) in order.iter().enumerate() {
        let position =
            i64::try_from(position + 1).map_err(|_| AppError::new(ErrorCode::Unexpected))?;
        let (before, revision) = positions[id.as_str()];
        if before != position {
            bump_guard(revision)?;
            transaction.execute(
                "UPDATE shopping_items SET sort_order = ?2, updated_at = ?3, revision = revision + 1
                 WHERE id = ?1",
                params![id, position, now_ms],
            )?;
            changed = true;
        }
    }
    let items = super::load_items(&transaction, None)?
        .into_iter()
        .filter(|item| item.collection == request.collection && item.archived_at.is_none())
        .collect();
    transaction.commit()?;
    Ok((items, changed))
}

/// Archives or restores. Archived items keep every field and their history.
pub fn archive_item(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Item, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = current(&transaction, &change.id, change.expected_revision)?;
    if item.archived_at.is_some() == change.archived {
        return Ok((item, false));
    }
    transaction.execute(
        "UPDATE shopping_items SET archived_at = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    reload_commit(transaction, &change.id)
}

/// Marks purchased with a local date and an optional actual price, writes
/// one purchase row and records `shopping.purchased`. Never creates an
/// expense: that needs [`confirm_expense`].
pub fn mark_purchased(
    connection: &mut Connection,
    request: PurchaseRequest,
    now_ms: i64,
) -> Result<(Item, bool)> {
    uuid(&request.id, "id")?;
    let purchase_id = uuid(&request.purchase_id, "purchaseId")?;
    let date = time::format_date(time::date(request.purchased_date.trim(), "purchasedDate")?);
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<String> = transaction
        .query_row(
            "SELECT item_id FROM shopping_purchases WHERE id = ?1",
            [&request.purchase_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(item) = existing {
        // A retry after a lost reply.
        if item != request.id {
            return Err(AppError::validation("purchaseId"));
        }
        return Ok((require_item(&transaction, &request.id)?, false));
    }
    let item = writable(&transaction, &request.id, request.expected_revision)?;
    if item.status == Status::Purchased {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let currency = request.currency.clone().or_else(|| item.currency.clone());
    let (actual, currency) = price(
        request.actual_price_minor,
        currency.as_deref(),
        "actualPriceMinor",
    )?;
    transaction.execute(
        "INSERT INTO shopping_purchases (id, item_id, purchased_at, purchased_date, quantity,
             actual_price_minor, currency)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            request.purchase_id,
            request.id,
            now_ms,
            date,
            item.quantity,
            actual,
            currency
        ],
    )?;
    transaction.execute(
        "UPDATE shopping_items SET status = 'purchased', purchased_at = ?2, purchased_date = ?3,
             updated_at = ?2, revision = revision + 1
         WHERE id = ?1",
        params![request.id, now_ms, date],
    )?;
    activity::record(
        &transaction,
        Activity {
            kind: ActivityKind::ShoppingPurchased,
            entity_id: uuid(&request.id, "id")?,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(purchase_id),
        },
    )?;
    reload_commit(transaction, &request.id)
}

/// Needed again (a restock, or `undoPurchase` for a mistake) or skipped.
/// A confirmed expense stays linked and stays in Finances either way; the
/// user removes it there if the purchase never happened.
pub fn set_status(
    connection: &mut Connection,
    change: StatusChange,
    now_ms: i64,
) -> Result<(Item, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = writable(&transaction, &change.id, change.expected_revision)?;
    let target = match change.status {
        OpenStatus::Needed => Status::Needed,
        OpenStatus::Skipped => Status::Skipped,
    };
    if item.status == target {
        return Ok((item, false));
    }
    if change.undo_purchase && item.status == Status::Purchased {
        if let Some(purchase) = current_purchase(&transaction, &change.id)? {
            transaction.execute(
                "UPDATE shopping_purchases SET undone_at = ?2 WHERE id = ?1",
                params![purchase.id, now_ms],
            )?;
        }
    }
    transaction.execute(
        "UPDATE shopping_items SET status = ?2, purchased_at = NULL, purchased_date = NULL,
             updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, target.as_str(), now_ms],
    )?;
    reload_commit(transaction, &change.id)
}

/// Records the user-confirmed expense for a purchased item, at most once per
/// item. The expense goes through `money::insert_transaction` (source
/// `shopping`, source id = item id) and the item link is set in the same
/// database transaction. Any retry returns the expense already recorded.
pub fn confirm_expense(
    connection: &mut Connection,
    request: ExpenseConfirmation,
    now_ms: i64,
) -> Result<ExpenseResult> {
    uuid(&request.item_id, "itemId")?;
    uuid(&request.transaction_id, "transactionId")?;
    if request.amount_minor <= 0 || request.amount_minor > money::MAX_MINOR {
        return Err(AppError::validation("amountMinor"));
    }
    let currency = money::currency(request.currency.trim(), "currency")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = require_item(&transaction, &request.item_id)?;
    if let Some(id) = item.expense_transaction_id.clone() {
        return Ok(ExpenseResult {
            item,
            transaction_id: id,
            created: false,
            changed: false,
        });
    }
    // An expense recorded earlier whose link was lost (cannot normally
    // happen) is relinked rather than duplicated.
    let earlier: Option<String> = transaction
        .query_row(
            "SELECT id FROM transactions WHERE source = 'shopping' AND source_id = ?1",
            [&request.item_id],
            |row| row.get(0),
        )
        .optional()?;
    if earlier.is_none() {
        if item.revision != request.expected_revision || item.archived_at.is_some() {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        if item.status != Status::Purchased {
            return Err(AppError::new(ErrorCode::Conflict));
        }
    }
    bump_guard(item.revision)?;
    let date = match request.local_date.as_deref().map(str::trim) {
        None | Some("") => item
            .purchased_date
            .clone()
            .ok_or(AppError::validation("localDate"))?,
        Some(value) => time::format_date(time::date(value, "localDate")?),
    };
    if let Some(category) = request.category_id.as_deref() {
        uuid(category, "categoryId")?;
        let valid: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM finance_categories
                 WHERE id = ?1 AND kind = 'expense' AND archived_at IS NULL)",
            [category],
            |row| row.get(0),
        )?;
        if !valid {
            return Err(AppError::validation("categoryId"));
        }
    }
    let description = match request.description.as_deref().map(str::trim) {
        None | Some("") => item.name.clone(),
        Some(value) if value.chars().count() > 200 => {
            return Err(AppError::validation("description"))
        }
        Some(value) => value.to_owned(),
    };
    let (id, created) = money::insert_transaction(
        &transaction,
        &NewTransaction {
            id: &request.transaction_id,
            income: false,
            amount_minor: request.amount_minor,
            currency: &currency,
            local_date: &date,
            category_id: request.category_id.as_deref(),
            description: &description,
            notes: "",
            source: Source::Shopping,
            source_id: Some(&request.item_id),
            import_fingerprint: None,
        },
        now_ms,
    )?;
    // A client id that names someone else's transaction is refused.
    let ours: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM transactions
             WHERE id = ?1 AND source = 'shopping' AND source_id = ?2)",
        params![id, request.item_id],
        |row| row.get(0),
    )?;
    if !ours {
        return Err(AppError::validation("transactionId"));
    }
    transaction.execute(
        "UPDATE shopping_items SET expense_transaction_id = ?2, updated_at = ?3,
             revision = revision + 1
         WHERE id = ?1",
        params![request.item_id, id, now_ms],
    )?;
    if let Some(purchase) = current_purchase(&transaction, &request.item_id)? {
        transaction.execute(
            "UPDATE shopping_purchases SET expense_transaction_id = ?2 WHERE id = ?1",
            params![purchase.id, id],
        )?;
    }
    let item = require_item(&transaction, &request.item_id)?;
    transaction.commit()?;
    Ok(ExpenseResult {
        item,
        transaction_id: id,
        created,
        changed: true,
    })
}

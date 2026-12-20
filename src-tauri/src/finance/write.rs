//! Settings, categories, transactions and budgets. Creates take a client id
//! (a retried create returns the stored record); edits check a revision.

use rusqlite::{
    params, Connection, OptionalExtension, Transaction as SqlTransaction, TransactionBehavior,
};
use serde::{Deserialize, Serialize};

use super::{
    amount, check_revision, color, line, local_date, long_text, month, name, not_found,
    read::{self, settings_row},
    require_category, ArchiveChange, Budget, Category, FinanceSettings, Kind, RevisionedId,
    Transaction, MAX_DESCRIPTION_CHARS, MAX_NAME_CHARS, MAX_NOTES_CHARS,
};
use crate::{
    money::{self, NewTransaction, Source},
    tasks::uuid,
    AppError, ErrorCode, Result,
};

// ---- Settings ----

pub fn read_settings(connection: &Connection) -> Result<FinanceSettings> {
    Ok(connection.query_row(
        "SELECT default_currency, hide_amounts_on_home, updated_at, revision
         FROM finance_settings WHERE id = 1",
        [],
        settings_row,
    )?)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsUpdate {
    pub default_currency: String,
    pub hide_amounts_on_home: bool,
    pub expected_revision: i64,
}

pub fn update_settings(
    connection: &mut Connection,
    update: SettingsUpdate,
    now_ms: i64,
) -> Result<(FinanceSettings, bool)> {
    let currency = money::currency(&update.default_currency, "defaultCurrency")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = read_settings(&transaction)?;
    check_revision(current.revision, update.expected_revision)?;
    if current.default_currency == currency
        && current.hide_amounts_on_home == update.hide_amounts_on_home
    {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE finance_settings SET default_currency = ?1, hide_amounts_on_home = ?2,
             updated_at = ?3, revision = revision + 1 WHERE id = 1",
        params![currency, update.hide_amounts_on_home, now_ms],
    )?;
    let settings = read_settings(&transaction)?;
    transaction.commit()?;
    Ok((settings, true))
}

// ---- Categories ----

/// Seeded once, on first use. Archiving them later never brings them back.
pub const DEFAULT_CATEGORIES: &[(Kind, &str)] = &[
    (Kind::Expense, "Groceries"),
    (Kind::Expense, "Dining"),
    (Kind::Expense, "Housing"),
    (Kind::Expense, "Utilities"),
    (Kind::Expense, "Transport"),
    (Kind::Expense, "Shopping"),
    (Kind::Expense, "Health"),
    (Kind::Expense, "Entertainment"),
    (Kind::Expense, "Subscriptions"),
    (Kind::Expense, "Other"),
    (Kind::Income, "Salary"),
    (Kind::Income, "Other income"),
];

/// Seeds the default categories the first time finance is opened. Returns
/// whether it seeded (the caller emits a change).
pub fn ensure_default_categories(connection: &mut Connection, now_ms: i64) -> Result<bool> {
    let seeded: Option<i64> = connection.query_row(
        "SELECT categories_seeded_at FROM finance_state WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    if seeded.is_some() {
        return Ok(false);
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let claimed = transaction.execute(
        "UPDATE finance_state SET categories_seeded_at = ?1
         WHERE id = 1 AND categories_seeded_at IS NULL",
        [now_ms],
    )?;
    if claimed == 0 {
        return Ok(false);
    }
    for (index, (kind, label)) in DEFAULT_CATEGORIES.iter().enumerate() {
        if name_taken(&transaction, *kind, label, None)? {
            continue;
        }
        transaction.execute(
            "INSERT INTO finance_categories (id, name, kind, sort_order, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                super::new_id(),
                label,
                kind.as_str(),
                i64::try_from(index).unwrap_or(0) + 1,
                now_ms
            ],
        )?;
    }
    transaction.commit()?;
    Ok(true)
}

fn name_taken(
    connection: &Connection,
    kind: Kind,
    value: &str,
    except: Option<&str>,
) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM finance_categories WHERE kind = ?1
             AND lower(trim(name)) = lower(trim(?2)) AND archived_at IS NULL
             AND (?3 IS NULL OR id <> ?3))",
        params![kind.as_str(), value, except],
        |row| row.get(0),
    )?)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCategory {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CategoryEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
}

fn require_category_record(connection: &Connection, id: &str) -> Result<Category> {
    read::get_category(connection, id)?.ok_or_else(not_found)
}

pub fn create_category(
    connection: &mut Connection,
    new: NewCategory,
    now_ms: i64,
) -> Result<(Category, bool)> {
    uuid(&new.id, "id")?;
    let label = name(&new.name, MAX_NAME_CHARS, "name")?;
    let color = color(new.color.as_deref())?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = read::get_category(&transaction, &new.id)? {
        return if existing.name == label && existing.kind == new.kind {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    if name_taken(&transaction, new.kind, &label, None)? {
        return Err(AppError::validation("name"));
    }
    let sort_order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM finance_categories WHERE kind = ?1",
        [new.kind.as_str()],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO finance_categories (id, name, kind, color, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![new.id, label, new.kind.as_str(), color, sort_order, now_ms],
    )?;
    let category = require_category_record(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((category, true))
}

pub fn edit_category(
    connection: &mut Connection,
    edit: CategoryEdit,
    now_ms: i64,
) -> Result<(Category, bool)> {
    uuid(&edit.id, "id")?;
    let label = name(&edit.name, MAX_NAME_CHARS, "name")?;
    let color = color(edit.color.as_deref())?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_category_record(&transaction, &edit.id)?;
    check_revision(current.revision, edit.expected_revision)?;
    if current.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.name == label && current.color == color {
        return Ok((current, false));
    }
    if name_taken(&transaction, current.kind, &label, Some(&edit.id))? {
        return Err(AppError::validation("name"));
    }
    transaction.execute(
        "UPDATE finance_categories SET name = ?2, color = ?3, updated_at = ?4,
             revision = revision + 1 WHERE id = ?1",
        params![edit.id, label, color, now_ms],
    )?;
    let category = require_category_record(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((category, true))
}

/// Archived categories stay on their transactions, budgets and bills.
pub fn archive_category(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Category, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_category_record(&transaction, &change.id)?;
    check_revision(current.revision, change.expected_revision)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    if !change.archived && name_taken(&transaction, current.kind, &current.name, Some(&change.id))?
    {
        return Err(AppError::validation("name"));
    }
    transaction.execute(
        "UPDATE finance_categories SET archived_at = ?2, updated_at = ?3,
             revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let category = require_category_record(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((category, true))
}

// ---- Transactions ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTransactionRequest {
    pub id: String,
    pub kind: Kind,
    pub amount_minor: i64,
    pub currency: String,
    pub local_date: String,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransactionEdit {
    pub id: String,
    pub expected_revision: i64,
    pub kind: Kind,
    pub amount_minor: i64,
    pub currency: String,
    pub local_date: String,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTransactionResult {
    pub transaction: Transaction,
    /// False for a retried create.
    pub created: bool,
}

struct TransactionFields {
    amount_minor: i64,
    currency: String,
    local_date: String,
    description: String,
    notes: String,
}

fn transaction_fields(
    amount_minor: i64,
    currency: &str,
    date: &str,
    description: &str,
    notes: &str,
) -> Result<TransactionFields> {
    Ok(TransactionFields {
        amount_minor: amount(amount_minor, "amountMinor")?,
        currency: money::currency(currency, "currency")?,
        local_date: local_date(date, "localDate")?,
        description: line(description, MAX_DESCRIPTION_CHARS, "description")?,
        notes: long_text(notes, MAX_NOTES_CHARS, "notes")?,
    })
}

fn require_transaction(connection: &Connection, id: &str) -> Result<Transaction> {
    read::get_transaction(connection, id)?.ok_or_else(not_found)
}

pub fn create_transaction(
    connection: &mut Connection,
    new: NewTransactionRequest,
    now_ms: i64,
) -> Result<CreateTransactionResult> {
    uuid(&new.id, "id")?;
    let valid = transaction_fields(
        new.amount_minor,
        &new.currency,
        &new.local_date,
        &new.description,
        &new.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = read::get_transaction(&transaction, &new.id)? {
        return if existing.kind == new.kind
            && existing.amount_minor == valid.amount_minor
            && existing.currency == valid.currency
        {
            Ok(CreateTransactionResult {
                transaction: existing,
                created: false,
            })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    require_category(&transaction, new.category_id.as_deref(), new.kind, false)?;
    let (id, created) = money::insert_transaction(
        &transaction,
        &NewTransaction {
            id: &new.id,
            income: new.kind == Kind::Income,
            amount_minor: valid.amount_minor,
            currency: &valid.currency,
            local_date: &valid.local_date,
            category_id: new.category_id.as_deref(),
            description: &valid.description,
            notes: &valid.notes,
            source: Source::Manual,
            source_id: None,
            import_fingerprint: None,
        },
        now_ms,
    )?;
    let stored = require_transaction(&transaction, &id)?;
    transaction.commit()?;
    Ok(CreateTransactionResult {
        transaction: stored,
        created,
    })
}

fn writable_transaction(
    transaction: &SqlTransaction<'_>,
    id: &str,
    expected: i64,
) -> Result<Transaction> {
    let current = require_transaction(transaction, id)?;
    check_revision(current.revision, expected)?;
    if current.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(current)
}

pub fn edit_transaction(
    connection: &mut Connection,
    edit: TransactionEdit,
    now_ms: i64,
) -> Result<(Transaction, bool)> {
    uuid(&edit.id, "id")?;
    let valid = transaction_fields(
        edit.amount_minor,
        &edit.currency,
        &edit.local_date,
        &edit.description,
        &edit.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = writable_transaction(&transaction, &edit.id, edit.expected_revision)?;
    let unchanged_category = edit.category_id == current.category_id && edit.kind == current.kind;
    require_category(
        &transaction,
        edit.category_id.as_deref(),
        edit.kind,
        unchanged_category,
    )?;
    let same = current.kind == edit.kind
        && current.amount_minor == valid.amount_minor
        && current.currency == valid.currency
        && current.local_date == valid.local_date
        && current.category_id == edit.category_id
        && current.description == valid.description
        && current.notes == valid.notes;
    if same {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE transactions SET kind = ?2, amount_minor = ?3, currency = ?4, local_date = ?5,
             category_id = ?6, description = ?7, notes = ?8, updated_at = ?9,
             revision = revision + 1 WHERE id = ?1",
        params![
            edit.id,
            edit.kind.as_str(),
            valid.amount_minor,
            valid.currency,
            valid.local_date,
            edit.category_id,
            valid.description,
            valid.notes,
            now_ms
        ],
    )?;
    let stored = require_transaction(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((stored, true))
}

/// Archived transactions leave every total but stay restorable.
pub fn archive_transaction(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Transaction, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_transaction(&transaction, &change.id)?;
    check_revision(current.revision, change.expected_revision)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE transactions SET archived_at = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let stored = require_transaction(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((stored, true))
}

// ---- Budgets ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBudget {
    pub id: String,
    pub month: String,
    #[serde(default)]
    pub category_id: Option<String>,
    pub amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetEdit {
    pub id: String,
    pub expected_revision: i64,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetCopy {
    pub from_month: String,
    pub to_month: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyResult {
    pub budgets: Vec<Budget>,
    /// Budgets added (those already set for the month are kept as they are).
    pub copied: usize,
}

fn require_budget(connection: &Connection, id: &str) -> Result<Budget> {
    read::get_budget(connection, id)?.ok_or_else(not_found)
}

fn budget_exists(
    connection: &Connection,
    month: &str,
    category: Option<&str>,
    currency: &str,
) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM budgets WHERE month = ?1
             AND coalesce(category_id, '') = coalesce(?2, '') AND currency = ?3)",
        params![month, category, currency],
        |row| row.get(0),
    )?)
}

/// One budget per month, category (or the whole month) and currency.
pub fn create_budget(
    connection: &mut Connection,
    new: NewBudget,
    now_ms: i64,
) -> Result<(Budget, bool)> {
    uuid(&new.id, "id")?;
    let month = month(&new.month, "month")?;
    let amount_minor = amount(new.amount_minor, "amountMinor")?;
    let currency = money::currency(&new.currency, "currency")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = read::get_budget(&transaction, &new.id)? {
        return if existing.month == month
            && existing.category_id == new.category_id
            && existing.currency == currency
        {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    require_category(
        &transaction,
        new.category_id.as_deref(),
        Kind::Expense,
        false,
    )?;
    if budget_exists(&transaction, &month, new.category_id.as_deref(), &currency)? {
        return Err(AppError::validation("categoryId"));
    }
    transaction.execute(
        "INSERT INTO budgets (id, month, category_id, amount_minor, currency, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![new.id, month, new.category_id, amount_minor, currency, now_ms],
    )?;
    let budget = require_budget(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((budget, true))
}

pub fn edit_budget(
    connection: &mut Connection,
    edit: BudgetEdit,
    now_ms: i64,
) -> Result<(Budget, bool)> {
    uuid(&edit.id, "id")?;
    let amount_minor = amount(edit.amount_minor, "amountMinor")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_budget(&transaction, &edit.id)?;
    check_revision(current.revision, edit.expected_revision)?;
    if current.amount_minor == amount_minor {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE budgets SET amount_minor = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![edit.id, amount_minor, now_ms],
    )?;
    let budget = require_budget(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((budget, true))
}

/// Removes a budget (a plan, not history: transactions are untouched).
/// Deleting one that is already gone is a no-op.
pub fn delete_budget(connection: &mut Connection, request: RevisionedId) -> Result<((), bool)> {
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some(current) = read::get_budget(&transaction, &request.id)? else {
        return Ok(((), false));
    };
    check_revision(current.revision, request.expected_revision)?;
    transaction.execute("DELETE FROM budgets WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(((), true))
}

/// Copies one month's budgets into another, skipping any already set there
/// and any whose category was archived. Idempotent.
pub fn copy_budgets(
    connection: &mut Connection,
    copy: BudgetCopy,
    now_ms: i64,
) -> Result<(CopyResult, bool)> {
    let from = month(&copy.from_month, "fromMonth")?;
    let to = month(&copy.to_month, "toMonth")?;
    if from == to {
        return Err(AppError::validation("toMonth"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut copied = 0;
    for budget in read::budgets(&transaction, &from)? {
        if let Some(category) = budget.category_id.as_deref() {
            let active: Option<bool> = transaction
                .query_row(
                    "SELECT archived_at IS NULL FROM finance_categories WHERE id = ?1",
                    [category],
                    |row| row.get(0),
                )
                .optional()?;
            if active != Some(true) {
                continue;
            }
        }
        if budget_exists(
            &transaction,
            &to,
            budget.category_id.as_deref(),
            &budget.currency,
        )? {
            continue;
        }
        transaction.execute(
            "INSERT INTO budgets (id, month, category_id, amount_minor, currency, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![
                super::new_id(),
                to,
                budget.category_id,
                budget.amount_minor,
                budget.currency,
                now_ms
            ],
        )?;
        copied += 1;
    }
    let budgets = read::budgets(&transaction, &to)?;
    transaction.commit()?;
    Ok((CopyResult { budgets, copied }, copied > 0))
}

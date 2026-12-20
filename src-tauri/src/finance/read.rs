//! Reads: rows, single records and the Finances overview (one query shared
//! by the Finances page and every finance Home widget).

use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use super::{
    bills::{self, Upcoming},
    month_range, savings,
    summary::{self, SubscriptionTotal, Summary},
    Bill, Budget, Category, FinanceSettings, Kind, PurchasePlan, SavingsGoal, Transaction,
    TransactionSource, MAX_MONTH_TRANSACTIONS,
};
use crate::{tasks::uuid, time, Result};

pub(crate) fn settings_row(row: &Row<'_>) -> rusqlite::Result<FinanceSettings> {
    Ok(FinanceSettings {
        default_currency: row.get(0)?,
        hide_amounts_on_home: row.get(1)?,
        updated_at: row.get(2)?,
        revision: row.get(3)?,
    })
}

pub(crate) const CATEGORY_COLUMNS: &str =
    "id, name, kind, color, sort_order, created_at, updated_at, archived_at, revision";

pub(crate) fn category_row(row: &Row<'_>) -> rusqlite::Result<Category> {
    Ok(Category {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: Kind::parse(&row.get::<_, String>(2)?)?,
        color: row.get(3)?,
        sort_order: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        archived_at: row.get(7)?,
        revision: row.get(8)?,
    })
}

pub(crate) const TRANSACTION_COLUMNS: &str = "id, kind, amount_minor, currency, local_date,
    category_id, description, notes, source, source_id, created_at, updated_at, archived_at, revision";

pub(crate) fn transaction_row(row: &Row<'_>) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: row.get(0)?,
        kind: Kind::parse(&row.get::<_, String>(1)?)?,
        amount_minor: row.get(2)?,
        currency: row.get(3)?,
        local_date: row.get(4)?,
        category_id: row.get(5)?,
        description: row.get(6)?,
        notes: row.get(7)?,
        source: TransactionSource::parse(&row.get::<_, String>(8)?)?,
        source_id: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        archived_at: row.get(12)?,
        revision: row.get(13)?,
    })
}

pub(crate) const BUDGET_COLUMNS: &str =
    "id, month, category_id, amount_minor, currency, created_at, updated_at, revision";

pub(crate) fn budget_row(row: &Row<'_>) -> rusqlite::Result<Budget> {
    Ok(Budget {
        id: row.get(0)?,
        month: row.get(1)?,
        category_id: row.get(2)?,
        amount_minor: row.get(3)?,
        currency: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        revision: row.get(7)?,
    })
}

pub fn get_category(connection: &Connection, id: &str) -> Result<Option<Category>> {
    uuid(id, "id")?;
    Ok(connection
        .query_row(
            &format!("SELECT {CATEGORY_COLUMNS} FROM finance_categories WHERE id = ?1"),
            [id],
            category_row,
        )
        .optional()?)
}

pub fn get_transaction(connection: &Connection, id: &str) -> Result<Option<Transaction>> {
    uuid(id, "id")?;
    Ok(connection
        .query_row(
            &format!("SELECT {TRANSACTION_COLUMNS} FROM transactions WHERE id = ?1"),
            [id],
            transaction_row,
        )
        .optional()?)
}

pub fn get_budget(connection: &Connection, id: &str) -> Result<Option<Budget>> {
    uuid(id, "id")?;
    Ok(connection
        .query_row(
            &format!("SELECT {BUDGET_COLUMNS} FROM budgets WHERE id = ?1"),
            [id],
            budget_row,
        )
        .optional()?)
}

pub fn categories(connection: &Connection) -> Result<Vec<Category>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {CATEGORY_COLUMNS} FROM finance_categories
         ORDER BY archived_at IS NOT NULL, kind, sort_order, lower(name), id"
    ))?;
    let rows = statement
        .query_map([], category_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Transactions dated `from..=to`, newest first, archived ones included,
/// and whether more than `limit` matched.
pub fn transactions(
    connection: &Connection,
    from: &str,
    to: &str,
    limit: usize,
) -> Result<(Vec<Transaction>, bool)> {
    let mut statement = connection.prepare(&format!(
        "SELECT {TRANSACTION_COLUMNS} FROM transactions WHERE local_date BETWEEN ?1 AND ?2
         ORDER BY local_date DESC, created_at DESC, id LIMIT ?3"
    ))?;
    let mut rows = statement
        .query_map(
            rusqlite::params![
                from,
                to,
                i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1)
            ],
            transaction_row,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let truncated = rows.len() > limit;
    rows.truncate(limit);
    Ok((rows, truncated))
}

pub fn budgets(connection: &Connection, month: &str) -> Result<Vec<Budget>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {BUDGET_COLUMNS} FROM budgets WHERE month = ?1
         ORDER BY category_id IS NOT NULL, currency, created_at, id"
    ))?;
    let rows = statement
        .query_map([month], budget_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OverviewRequest {
    /// `YYYY-MM`: the month shown.
    pub month: String,
    /// The user's local date, for the week summary and upcoming bills.
    pub today: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub month: String,
    pub today: String,
    pub settings: FinanceSettings,
    /// All categories, archived ones last.
    pub categories: Vec<Category>,
    /// The month's transactions, newest first (archived ones included).
    pub transactions: Vec<Transaction>,
    pub transactions_truncated: bool,
    pub budgets: Vec<Budget>,
    /// Every bill and subscription, archived ones last.
    pub bills: Vec<Bill>,
    pub upcoming: Upcoming,
    /// Active subscriptions per currency, as monthly and yearly totals.
    pub subscriptions: Vec<SubscriptionTotal>,
    pub savings: Vec<SavingsGoal>,
    pub plans: Vec<PurchasePlan>,
    pub shopping_choices: Vec<ShoppingChoice>,
    /// The whole month, with budgets.
    pub month_summary: Summary,
    /// Monday to Sunday of the week containing `today`.
    pub week_summary: Summary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShoppingChoice {
    pub id: String,
    pub name: String,
}

fn shopping_choices(connection: &Connection) -> Result<Vec<ShoppingChoice>> {
    let mut statement = connection.prepare(
        "SELECT id, name FROM shopping_items WHERE archived_at IS NULL ORDER BY name, id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(ShoppingChoice {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn overview(connection: &Connection, request: &OverviewRequest) -> Result<Overview> {
    let (from, to) = month_range(&request.month, "month")?;
    let today = time::date(&request.today, "today")?;
    let monday = time::add_days(today, -i64::from(today.weekday().to_monday_zero_offset()))?;
    let sunday = time::add_days(monday, 6)?;
    let settings = super::read_settings(connection)?;
    let (transactions, transactions_truncated) =
        transactions(connection, &from, &to, MAX_MONTH_TRANSACTIONS)?;
    let bills = bills::all(connection)?;
    let upcoming = bills::upcoming(&bills, today, super::UPCOMING_DAYS)?;
    let subscriptions = summary::subscriptions(&bills);
    Ok(Overview {
        month: request.month.clone(),
        today: time::format_date(today),
        settings,
        categories: categories(connection)?,
        transactions,
        transactions_truncated,
        budgets: budgets(connection, &request.month)?,
        bills,
        upcoming,
        subscriptions,
        savings: savings::goals(connection)?,
        plans: savings::plans(connection)?,
        shopping_choices: shopping_choices(connection)?,
        month_summary: summary::summary(connection, &from, &to)?,
        week_summary: summary::summary(
            connection,
            &time::format_date(monday),
            &time::format_date(sunday),
        )?,
    })
}

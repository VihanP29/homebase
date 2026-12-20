//! Finances (M6 Agent S, PROJECT_BRIEF §19, ADR-055). Manual entry and CSV
//! only: no bank connections and no network.
//!
//! The 027 core rows (settings, categories, transactions, budgets, bills) are
//! lead-owned; `028_finance.sql` adds savings goals and contributions,
//! purchase plans, bill payments and anchors, and CSV import batches.
//!
//! Amounts are integers in the currency's minor unit (`homebase::money`).
//! Totals are only ever summed within one currency, in `i128`, so they are
//! exact. Every transaction is created through `money::insert_transaction`.
//! Amounts and text never reach activity metadata; the only activity kind is
//! `finance.savings_reached` (entity only).

pub mod bills;
pub mod csv;
mod read;
pub mod savings;
pub mod summary;
#[cfg(test)]
mod tests;
pub mod write;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{money, tasks::uuid, time, AppError, ErrorCode, Result};

pub use bills::{
    archive_bill, create_bill, edit_bill, mark_bill_paid, monthly_equivalent, next_due, PaidResult,
};
pub use csv::{export_csv, import_csv, preview_import, ExportResult, ImportPreview, ImportResult};
pub use read::{get_transaction, overview, Overview, OverviewRequest};

pub use savings::{
    archive_plan, archive_savings_goal, delete_contribution, save_contribution, save_goal,
    save_plan, ContributionResult,
};
pub use summary::{summary, Summary};
pub use write::{
    archive_category, archive_transaction, copy_budgets, create_budget, create_category,
    create_transaction, delete_budget, edit_budget, edit_category, edit_transaction,
    ensure_default_categories, read_settings, update_settings, CopyResult, CreateTransactionResult,
};

pub const MAX_NAME_CHARS: usize = 80;
pub const MAX_BILL_NAME_CHARS: usize = 120;
pub const MAX_PLAN_NAME_CHARS: usize = 200;
pub const MAX_DESCRIPTION_CHARS: usize = 200;
pub const MAX_NOTES_CHARS: usize = 2000;
pub const MAX_NOTE_CHARS: usize = 200;
pub const MAX_URL_CHARS: usize = 2048;
pub const MAX_COLOR_CHARS: usize = 32;
/// Transactions sent with one overview month (the rest stay in the database).
pub const MAX_MONTH_TRANSACTIONS: usize = 2000;
/// Days ahead the upcoming-bills list covers.
pub const UPCOMING_DAYS: i64 = 30;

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

text_enum!(Kind {
    Expense => "expense",
    Income => "income",
});

text_enum!(BillKind {
    Bill => "bill",
    Subscription => "subscription",
});

text_enum!(Cadence {
    Weekly => "weekly",
    Monthly => "monthly",
    Quarterly => "quarterly",
    Yearly => "yearly",
});

text_enum!(TransactionSource {
    Manual => "manual",
    Csv => "csv",
    Shopping => "shopping",
    Bill => "bill",
});

text_enum!(PlanStatus {
    Planned => "planned",
    Purchased => "purchased",
    Dropped => "dropped",
});

// ---- Records ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceSettings {
    pub default_currency: String,
    pub hide_amounts_on_home: bool,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub color: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: String,
    pub kind: Kind,
    pub amount_minor: i64,
    pub currency: String,
    pub local_date: String,
    pub category_id: Option<String>,
    pub description: String,
    pub notes: String,
    pub source: TransactionSource,
    /// The shopping item, or the bill payment key (`<billId>:<dueDate>`).
    pub source_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub id: String,
    pub month: String,
    /// None is the whole month's budget.
    pub category_id: Option<String>,
    pub amount_minor: i64,
    pub currency: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BillPayment {
    pub id: String,
    pub due_date: String,
    pub paid_on: String,
    pub transaction_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    pub id: String,
    pub name: String,
    pub kind: BillKind,
    pub amount_minor: i64,
    pub currency: String,
    pub cadence: Cadence,
    pub next_due_date: String,
    pub category_id: Option<String>,
    pub url: Option<String>,
    pub notes: String,
    pub active: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    /// The amount per month (rounded half up), for the subscription overview.
    pub monthly_minor: i64,
    /// Most recent first, at most `bills::RECENT_PAYMENTS`.
    pub payments: Vec<BillPayment>,
    /// The day of month month-based cadences keep (not sent to the UI).
    #[serde(skip)]
    pub anchor_day: Option<i8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contribution {
    pub id: String,
    pub goal_id: String,
    /// Negative for a withdrawal.
    pub amount_minor: i64,
    pub local_date: String,
    pub note: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavingsGoal {
    pub id: String,
    pub name: String,
    pub target_minor: i64,
    pub currency: String,
    pub target_date: Option<String>,
    pub notes: String,
    /// The sum of contributions (never below zero).
    #[serde(serialize_with = "summary::minor_string")]
    pub saved_minor: i128,
    /// 0–100 (floor), 100 once the target is reached.
    pub percent: u8,
    pub reached_at: Option<i64>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    /// Newest first.
    pub contributions: Vec<Contribution>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchasePlan {
    pub id: String,
    pub name: String,
    pub estimated_minor: i64,
    pub currency: String,
    pub target_month: Option<String>,
    pub priority: Option<u8>,
    pub status: PlanStatus,
    pub shopping_item_id: Option<String>,
    pub notes: String,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

// ---- Shared requests ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveChange {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevisionedId {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemId {
    pub id: String,
}

// ---- Validation ----

pub(crate) fn name(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

/// Optional single-line text (trimmed, may be empty).
pub(crate) fn line(value: &str, max: usize, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > max || trimmed.contains(['\n', '\r']) {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn long_text(value: &str, max: usize, field: &'static str) -> Result<String> {
    if value.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(value.to_owned())
}

/// A positive amount within the stored range.
pub(crate) fn amount(value: i64, field: &'static str) -> Result<i64> {
    if value <= 0 || value > money::MAX_MINOR {
        return Err(AppError::validation(field));
    }
    Ok(value)
}

pub(crate) fn local_date(value: &str, field: &'static str) -> Result<String> {
    Ok(time::format_date(time::date(value, field)?))
}

pub(crate) fn optional_date(value: Option<&str>, field: &'static str) -> Result<Option<String>> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => local_date(value, field).map(Some),
    }
}

/// `YYYY-MM`, year 1–9999.
pub(crate) fn month(value: &str, field: &'static str) -> Result<String> {
    let bytes = value.as_bytes();
    let valid = bytes.len() == 7
        && bytes[4] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || byte.is_ascii_digit());
    if !valid {
        return Err(AppError::validation(field));
    }
    let year: i16 = value[0..4]
        .parse()
        .map_err(|_| AppError::validation(field))?;
    let month: i8 = value[5..7]
        .parse()
        .map_err(|_| AppError::validation(field))?;
    if year < 1 || !(1..=12).contains(&month) {
        return Err(AppError::validation(field));
    }
    Ok(value.to_owned())
}

/// First and last local date of a `YYYY-MM` month.
pub(crate) fn month_range(value: &str, field: &'static str) -> Result<(String, String)> {
    let value = month(value, field)?;
    let first = time::date(&format!("{value}-01"), field)?;
    Ok((
        time::format_date(first),
        time::format_date(first.last_of_month()),
    ))
}

/// An http(s) link without spaces, or None.
pub(crate) fn url(value: Option<&str>, field: &'static str) -> Result<Option<String>> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let lower = value.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    let valid = value.len() <= MAX_URL_CHARS
        && rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && !value.chars().any(|c| c.is_whitespace() || c.is_control());
    if valid {
        Ok(Some(value.to_owned()))
    } else {
        Err(AppError::validation(field))
    }
}

pub(crate) fn color(value: Option<&str>) -> Result<Option<String>> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value)
            if value.len() <= MAX_COLOR_CHARS
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '#' || c == '-' || c == '_') =>
        {
            Ok(Some(value.to_owned()))
        }
        Some(_) => Err(AppError::validation("color")),
    }
}

/// An active category of the given kind (a transaction or bill may keep a
/// category archived since; `unchanged` skips the check for that case).
pub(crate) fn require_category(
    connection: &Connection,
    id: Option<&str>,
    kind: Kind,
    unchanged: bool,
) -> Result<()> {
    let Some(id) = id else { return Ok(()) };
    uuid(id, "categoryId")?;
    let row: Option<(String, Option<i64>)> = connection
        .query_row(
            "SELECT kind, archived_at FROM finance_categories WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match row {
        Some((stored, archived))
            if stored == kind.as_str() && (unchanged || archived.is_none()) =>
        {
            Ok(())
        }
        _ => Err(AppError::validation("categoryId")),
    }
}

pub(crate) fn check_revision(stored: i64, expected: i64) -> Result<()> {
    if stored != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    crate::capture::bump_guard(stored)
}

pub(crate) fn new_id() -> String {
    ::uuid::Uuid::new_v4().to_string()
}

pub(crate) fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound)
}

/// Checks the schema `028_finance.sql` introduced (from version 28 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, categories_seeded_at FROM finance_state LIMIT 0",
        "SELECT bill_id, anchor_day FROM bill_anchors LIMIT 0",
        "SELECT id, bill_id, due_date, paid_on, transaction_id, created_at FROM bill_payments LIMIT 0",
        "SELECT id, name, target_minor, currency, target_date, notes, reached_at, sort_order,
                created_at, updated_at, archived_at, revision FROM savings_goals LIMIT 0",
        "SELECT id, goal_id, amount_minor, local_date, note, created_at FROM savings_contributions LIMIT 0",
        "SELECT id, name, estimated_minor, currency, target_month, priority, status,
                shopping_item_id, notes, sort_order, created_at, updated_at, archived_at, revision
         FROM purchase_plans LIMIT 0",
        "SELECT id, file_name, row_count, imported_count, duplicate_count, invalid_count, created_at
         FROM finance_import_batches LIMIT 0",
        "SELECT transaction_id, batch_id, line FROM finance_import_rows LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let state: i64 =
        connection.query_row("SELECT count(*) FROM finance_state", [], |row| row.get(0))?;
    let indexes: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type = 'index'
         AND name IN ('transactions_by_fingerprint', 'bill_payments_by_bill',
                      'savings_contributions_by_goal', 'finance_import_rows_by_batch')",
        [],
        |row| row.get(0),
    )?;
    if state != 1 || indexes != 4 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

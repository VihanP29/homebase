//! Bills and subscriptions. "Mark paid" records one expense through
//! `money::insert_transaction` (source `bill`, source id
//! `<billId>:<dueDate>`), stores a `bill_payments` row unique per bill and
//! due date, and rolls `next_due_date` forward by the cadence. A retry finds
//! the payment row and changes nothing, so a bill paid twice still has one
//! transaction and its due date rolled once.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{
    amount, check_revision, line, local_date, long_text, name, not_found, require_category, url,
    ArchiveChange, Bill, BillKind, BillPayment, Cadence, Kind, MAX_BILL_NAME_CHARS,
    MAX_NOTES_CHARS,
};
use crate::{
    money::{self, NewTransaction, Source},
    tasks::uuid,
    time, AppError, ErrorCode, Result,
};

/// Payments listed on each bill.
pub const RECENT_PAYMENTS: usize = 6;
/// Projected occurrences of one bill in the upcoming list.
pub const MAX_OCCURRENCES: usize = 8;

const BILL_COLUMNS: &str = "id, name, kind, amount_minor, currency, cadence, next_due_date,
    category_id, url, notes, active, created_at, updated_at, archived_at, revision";

fn bill_row(row: &Row<'_>) -> rusqlite::Result<Bill> {
    let amount_minor: i64 = row.get(3)?;
    let cadence = Cadence::parse(&row.get::<_, String>(5)?)?;
    Ok(Bill {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: BillKind::parse(&row.get::<_, String>(2)?)?,
        amount_minor,
        currency: row.get(4)?,
        cadence,
        next_due_date: row.get(6)?,
        category_id: row.get(7)?,
        url: row.get(8)?,
        notes: row.get(9)?,
        active: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        archived_at: row.get(13)?,
        revision: row.get(14)?,
        monthly_minor: monthly_equivalent(amount_minor, cadence),
        payments: Vec::new(),
        anchor_day: None,
    })
}

/// The amount per month, rounded half up in integer minor units:
/// weekly × 52 / 12, quarterly / 3, yearly / 12.
pub fn monthly_equivalent(amount_minor: i64, cadence: Cadence) -> i64 {
    let amount = i128::from(amount_minor);
    let (numerator, denominator) = match cadence {
        Cadence::Weekly => (amount * 52, 12),
        Cadence::Monthly => (amount, 1),
        Cadence::Quarterly => (amount, 3),
        Cadence::Yearly => (amount, 12),
    };
    i64::try_from((numerator * 2 + denominator) / (denominator * 2)).unwrap_or(i64::MAX)
}

fn payments(
    connection: &Connection,
    bill: Option<&str>,
) -> Result<HashMap<String, Vec<BillPayment>>> {
    let mut statement = connection.prepare(
        "SELECT bill_id, id, due_date, paid_on, transaction_id FROM bill_payments
         WHERE ?1 IS NULL OR bill_id = ?1 ORDER BY bill_id, due_date DESC, created_at DESC",
    )?;
    let rows = statement.query_map([bill], |row| {
        Ok((
            row.get::<_, String>(0)?,
            BillPayment {
                id: row.get(1)?,
                due_date: row.get(2)?,
                paid_on: row.get(3)?,
                transaction_id: row.get(4)?,
            },
        ))
    })?;
    let mut map: HashMap<String, Vec<BillPayment>> = HashMap::new();
    for row in rows {
        let (bill, payment) = row?;
        let list = map.entry(bill).or_default();
        if list.len() < RECENT_PAYMENTS {
            list.push(payment);
        }
    }
    Ok(map)
}

fn load(connection: &Connection, id: Option<&str>) -> Result<Vec<Bill>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {BILL_COLUMNS} FROM bills WHERE ?1 IS NULL OR id = ?1
         ORDER BY archived_at IS NOT NULL, active DESC, next_due_date, lower(name), id"
    ))?;
    let mut bills = statement
        .query_map([id], bill_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut paid = payments(connection, id)?;
    for bill in &mut bills {
        bill.payments = paid.remove(&bill.id).unwrap_or_default();
        bill.anchor_day = anchor(connection, &bill.id)?;
    }
    Ok(bills)
}

pub fn all(connection: &Connection) -> Result<Vec<Bill>> {
    load(connection, None)
}

pub fn get_bill(connection: &Connection, id: &str) -> Result<Option<Bill>> {
    uuid(id, "id")?;
    Ok(load(connection, Some(id))?.pop())
}

fn require_bill(connection: &Connection, id: &str) -> Result<Bill> {
    get_bill(connection, id)?.ok_or_else(not_found)
}

fn anchor(connection: &Connection, bill: &str) -> Result<Option<i8>> {
    Ok(connection
        .query_row(
            "SELECT anchor_day FROM bill_anchors WHERE bill_id = ?1",
            [bill],
            |row| row.get(0),
        )
        .optional()?)
}

fn set_anchor(connection: &Connection, bill: &str, due: Date) -> Result<()> {
    connection.execute(
        "INSERT INTO bill_anchors (bill_id, anchor_day) VALUES (?1, ?2)
         ON CONFLICT (bill_id) DO UPDATE SET anchor_day = excluded.anchor_day",
        params![bill, due.day()],
    )?;
    Ok(())
}

/// The due date after `due`. Month-based cadences keep the anchor day where
/// the month has it (31 Jan → 28 Feb → 31 Mar), so dates never drift.
pub fn next_due(due: Date, cadence: Cadence, anchor_day: Option<i8>) -> Result<Date> {
    advance_due(due, cadence, anchor_day, 1)
}

fn month_index(date: Date) -> i32 {
    i32::from(date.year()) * 12 + i32::from(date.month()) - 1
}

fn months_per_period(cadence: Cadence) -> i32 {
    match cadence {
        Cadence::Weekly => 0,
        Cadence::Monthly => 1,
        Cadence::Quarterly => 3,
        Cadence::Yearly => 12,
    }
}

fn advance_due(due: Date, cadence: Cadence, anchor_day: Option<i8>, count: i32) -> Result<Date> {
    if cadence == Cadence::Weekly {
        return time::add_days(due, i64::from(count) * 7);
    }
    let index = month_index(due) + months_per_period(cadence) * count;
    let year = i16::try_from(index / 12).map_err(|_| AppError::validation("nextDueDate"))?;
    let month = i8::try_from(index % 12 + 1).map_err(|_| AppError::validation("nextDueDate"))?;
    let first = Date::new(year, month, 1).map_err(|_| AppError::validation("nextDueDate"))?;
    let day = anchor_day.unwrap_or(due.day()).min(first.days_in_month());
    Date::new(year, month, day).map_err(|_| AppError::validation("nextDueDate"))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBill {
    pub id: String,
    pub name: String,
    pub kind: BillKind,
    pub amount_minor: i64,
    pub currency: String,
    pub cadence: Cadence,
    pub next_due_date: String,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BillEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    pub kind: BillKind,
    pub amount_minor: i64,
    pub currency: String,
    pub cadence: Cadence,
    pub next_due_date: String,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub active: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarkPaid {
    pub bill_id: String,
    pub expected_revision: i64,
    /// The due date being paid: the bill's current `nextDueDate`.
    pub due_date: String,
    /// Client-generated id of the expense this payment records.
    pub transaction_id: String,
    pub paid_on: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaidResult {
    pub bill: Bill,
    pub payment: BillPayment,
    /// False when this due date was already paid (a retry).
    pub created: bool,
}

struct Fields {
    name: String,
    amount_minor: i64,
    currency: String,
    next_due: Date,
    url: Option<String>,
    notes: String,
}

fn fields(
    name_value: &str,
    amount_minor: i64,
    currency: &str,
    next_due_date: &str,
    link: Option<&str>,
    notes: &str,
) -> Result<Fields> {
    Ok(Fields {
        name: name(name_value, MAX_BILL_NAME_CHARS, "name")?,
        amount_minor: amount(amount_minor, "amountMinor")?,
        currency: money::currency(currency, "currency")?,
        next_due: time::date(next_due_date, "nextDueDate")?,
        url: url(link, "url")?,
        notes: long_text(notes, MAX_NOTES_CHARS, "notes")?,
    })
}

pub fn create_bill(connection: &mut Connection, new: NewBill, now_ms: i64) -> Result<(Bill, bool)> {
    uuid(&new.id, "id")?;
    let valid = fields(
        &new.name,
        new.amount_minor,
        &new.currency,
        &new.next_due_date,
        new.url.as_deref(),
        &new.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get_bill(&transaction, &new.id)? {
        return if existing.name == valid.name && existing.amount_minor == valid.amount_minor {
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
    transaction.execute(
        "INSERT INTO bills (id, name, kind, amount_minor, currency, cadence, next_due_date,
             category_id, url, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            new.id,
            valid.name,
            new.kind.as_str(),
            valid.amount_minor,
            valid.currency,
            new.cadence.as_str(),
            time::format_date(valid.next_due),
            new.category_id,
            valid.url,
            valid.notes,
            now_ms
        ],
    )?;
    set_anchor(&transaction, &new.id, valid.next_due)?;
    let bill = require_bill(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((bill, true))
}

pub fn edit_bill(connection: &mut Connection, edit: BillEdit, now_ms: i64) -> Result<(Bill, bool)> {
    uuid(&edit.id, "id")?;
    let valid = fields(
        &edit.name,
        edit.amount_minor,
        &edit.currency,
        &edit.next_due_date,
        edit.url.as_deref(),
        &edit.notes,
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_bill(&transaction, &edit.id)?;
    check_revision(current.revision, edit.expected_revision)?;
    if current.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    require_category(
        &transaction,
        edit.category_id.as_deref(),
        Kind::Expense,
        edit.category_id == current.category_id,
    )?;
    let due = time::format_date(valid.next_due);
    let same = current.name == valid.name
        && current.kind == edit.kind
        && current.amount_minor == valid.amount_minor
        && current.currency == valid.currency
        && current.cadence == edit.cadence
        && current.next_due_date == due
        && current.category_id == edit.category_id
        && current.url == valid.url
        && current.notes == valid.notes
        && current.active == edit.active;
    if same {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE bills SET name = ?2, kind = ?3, amount_minor = ?4, currency = ?5, cadence = ?6,
             next_due_date = ?7, category_id = ?8, url = ?9, notes = ?10, active = ?11,
             updated_at = ?12, revision = revision + 1 WHERE id = ?1",
        params![
            edit.id,
            valid.name,
            edit.kind.as_str(),
            valid.amount_minor,
            valid.currency,
            edit.cadence.as_str(),
            due,
            edit.category_id,
            valid.url,
            valid.notes,
            edit.active,
            now_ms
        ],
    )?;
    if current.next_due_date != due {
        set_anchor(&transaction, &edit.id, valid.next_due)?;
    }
    let bill = require_bill(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((bill, true))
}

/// Archived bills keep their payments and transactions.
pub fn archive_bill(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Bill, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_bill(&transaction, &change.id)?;
    check_revision(current.revision, change.expected_revision)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE bills SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let bill = require_bill(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((bill, true))
}

fn payment_for(connection: &Connection, bill: &str, due: &str) -> Result<Option<BillPayment>> {
    Ok(connection
        .query_row(
            "SELECT id, due_date, paid_on, transaction_id FROM bill_payments
             WHERE bill_id = ?1 AND due_date = ?2",
            params![bill, due],
            |row| {
                Ok(BillPayment {
                    id: row.get(0)?,
                    due_date: row.get(1)?,
                    paid_on: row.get(2)?,
                    transaction_id: row.get(3)?,
                })
            },
        )
        .optional()?)
}

/// Pays the bill's current due date. Retry-safe: the same due date paid
/// again returns the first payment, its transaction and the rolled date.
pub fn mark_bill_paid(
    connection: &mut Connection,
    request: MarkPaid,
    now_ms: i64,
) -> Result<PaidResult> {
    uuid(&request.bill_id, "billId")?;
    uuid(&request.transaction_id, "transactionId")?;
    let due = local_date(&request.due_date, "dueDate")?;
    let paid_on = local_date(&request.paid_on, "paidOn")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let bill = require_bill(&transaction, &request.bill_id)?;
    if let Some(payment) = payment_for(&transaction, &bill.id, &due)? {
        return Ok(PaidResult {
            bill,
            payment,
            created: false,
        });
    }
    if bill.archived_at.is_some() || !bill.active || bill.next_due_date != due {
        // A stale view: the bill moved on, was paused or was archived.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    check_revision(bill.revision, request.expected_revision)?;
    let source_id = format!("{}:{due}", bill.id);
    let description = line(&bill.name, super::MAX_DESCRIPTION_CHARS, "name").unwrap_or_else(|_| {
        bill.name
            .chars()
            .take(super::MAX_DESCRIPTION_CHARS)
            .collect()
    });
    // A category archived since stays on the bill and on its payment.
    let (_, created) = money::insert_transaction(
        &transaction,
        &NewTransaction {
            id: &request.transaction_id,
            income: false,
            amount_minor: bill.amount_minor,
            currency: &bill.currency,
            local_date: &paid_on,
            category_id: bill.category_id.as_deref(),
            description: &description,
            notes: "",
            source: Source::Bill,
            source_id: Some(&source_id),
            import_fingerprint: None,
        },
        now_ms,
    )?;
    if !created {
        // The id already belongs to another transaction.
        return Err(AppError::validation("transactionId"));
    }
    let payment_id = super::new_id();
    transaction.execute(
        "INSERT INTO bill_payments (id, bill_id, due_date, paid_on, transaction_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            payment_id,
            bill.id,
            due,
            paid_on,
            request.transaction_id,
            now_ms
        ],
    )?;
    let next = next_due(
        time::date(&due, "dueDate")?,
        bill.cadence,
        anchor(&transaction, &bill.id)?,
    )?;
    transaction.execute(
        "UPDATE bills SET next_due_date = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![bill.id, time::format_date(next), now_ms],
    )?;
    let payment = payment_for(&transaction, &bill.id, &due)?.ok_or_else(not_found)?;
    let bill = require_bill(&transaction, &bill.id)?;
    transaction.commit()?;
    Ok(PaidResult {
        bill,
        payment,
        created: true,
    })
}

// ---- Upcoming ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingBill {
    pub bill_id: String,
    pub name: String,
    pub kind: BillKind,
    pub amount_minor: i64,
    pub currency: String,
    pub due_date: String,
    /// Days from today (negative when past due).
    pub days_until: i64,
    /// Only the bill's current due date can be marked paid.
    pub payable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrencyAmount {
    pub currency: String,
    #[serde(serialize_with = "super::summary::minor_string")]
    pub amount_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upcoming {
    pub from: String,
    pub to: String,
    /// Past-due and coming occurrences of active bills, soonest first.
    pub items: Vec<UpcomingBill>,
    /// Sum of `items` per currency.
    pub totals: Vec<CurrencyAmount>,
}

/// Active bills due before `today + days`, including past-due ones, with
/// later occurrences in the window projected from the cadence.
pub fn upcoming(bills: &[Bill], today: Date, days: i64) -> Result<Upcoming> {
    let end = time::add_days(today, days)?;
    let mut items = Vec::new();
    for bill in bills
        .iter()
        .filter(|bill| bill.active && bill.archived_at.is_none())
    {
        let mut due = time::date(&bill.next_due_date, "nextDueDate")?;
        for occurrence in 0..MAX_OCCURRENCES {
            if due > end {
                break;
            }
            items.push(UpcomingBill {
                bill_id: bill.id.clone(),
                name: bill.name.clone(),
                kind: bill.kind,
                amount_minor: bill.amount_minor,
                currency: bill.currency.clone(),
                due_date: time::format_date(due),
                days_until: due
                    .since(today)
                    .map_err(|_| AppError::validation("today"))?
                    .get_days()
                    .into(),
                payable: occurrence == 0,
            });
            if occurrence + 1 == MAX_OCCURRENCES {
                break;
            }
            if due < today {
                // Keep the actual overdue bill and project only future occurrences.
                let periods = if bill.cadence == Cadence::Weekly {
                    today
                        .since(due)
                        .map_err(|_| AppError::validation("today"))?
                        .get_days()
                        / 7
                } else {
                    (month_index(today) - month_index(due)) / months_per_period(bill.cadence)
                };
                let projected = advance_due(due, bill.cadence, bill.anchor_day, periods)?;
                due = if projected < today {
                    advance_due(due, bill.cadence, bill.anchor_day, periods + 1)?
                } else {
                    projected
                };
            } else {
                due = next_due(due, bill.cadence, bill.anchor_day)?;
            }
        }
    }
    items.sort_by(|a, b| {
        a.due_date
            .cmp(&b.due_date)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.bill_id.cmp(&b.bill_id))
    });
    let mut sums: BTreeMap<String, i128> = BTreeMap::new();
    for item in &items {
        *sums.entry(item.currency.clone()).or_default() += i128::from(item.amount_minor);
    }
    Ok(Upcoming {
        from: time::format_date(today),
        to: time::format_date(end),
        items,
        totals: sums
            .into_iter()
            .map(|(currency, sum)| CurrencyAmount {
                currency,
                amount_minor: sum,
            })
            .collect(),
    })
}

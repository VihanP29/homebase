use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{
    amount, check_revision, local_date, long_text, month, name, not_found, optional_date,
    ArchiveChange, Contribution, PlanStatus, PurchasePlan, SavingsGoal, MAX_BILL_NAME_CHARS,
    MAX_NOTES_CHARS, MAX_NOTE_CHARS, MAX_PLAN_NAME_CHARS,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    money,
    tasks::uuid,
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalInput {
    pub id: String,
    pub expected_revision: Option<i64>,
    pub name: String,
    pub target_minor: i64,
    pub currency: String,
    pub target_date: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContributionInput {
    pub id: String,
    pub goal_id: String,
    pub expected_revision: i64,
    pub amount_minor: i64,
    pub local_date: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveContribution {
    pub id: String,
    pub goal_id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributionResult {
    pub goal: SavingsGoal,
    pub changed: bool,
    pub activity_recorded: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanInput {
    pub id: String,
    pub expected_revision: Option<i64>,
    pub name: String,
    pub estimated_minor: i64,
    pub currency: String,
    pub target_month: Option<String>,
    pub priority: Option<u8>,
    pub status: PlanStatus,
    pub shopping_item_id: Option<String>,
    #[serde(default)]
    pub notes: String,
}

fn load_goals(connection: &Connection, id: Option<&str>) -> Result<Vec<SavingsGoal>> {
    let mut statement = connection.prepare(
        "SELECT id, goal_id, amount_minor, local_date, note, created_at
         FROM savings_contributions WHERE (?1 IS NULL OR goal_id = ?1)
         ORDER BY local_date DESC, created_at DESC, id",
    )?;
    let mut history: HashMap<String, Vec<Contribution>> = HashMap::new();
    let contributions = statement.query_map([id], |row| {
        Ok(Contribution {
            id: row.get(0)?,
            goal_id: row.get(1)?,
            amount_minor: row.get(2)?,
            local_date: row.get(3)?,
            note: row.get(4)?,
            created_at: row.get(5)?,
        })
    })?;
    for contribution in contributions {
        let contribution = contribution?;
        history
            .entry(contribution.goal_id.clone())
            .or_default()
            .push(contribution);
    }
    let mut statement = connection.prepare(
        "SELECT id, name, target_minor, currency, target_date, notes, reached_at, sort_order,
                created_at, updated_at, archived_at, revision
         FROM savings_goals WHERE (?1 IS NULL OR id = ?1)
         ORDER BY archived_at IS NOT NULL, sort_order, created_at, id",
    )?;
    let rows = statement
        .query_map([id], |row| {
            let id: String = row.get(0)?;
            let target_minor: i64 = row.get(2)?;
            let contributions = history.remove(&id).unwrap_or_default();
            let saved_minor: i128 = contributions
                .iter()
                .map(|item| i128::from(item.amount_minor))
                .sum();
            let percent = (saved_minor * 100 / i128::from(target_minor)).clamp(0, 100) as u8;
            Ok(SavingsGoal {
                id,
                name: row.get(1)?,
                target_minor,
                currency: row.get(3)?,
                target_date: row.get(4)?,
                notes: row.get(5)?,
                reached_at: row.get(6)?,
                sort_order: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
                archived_at: row.get(10)?,
                revision: row.get(11)?,
                saved_minor,
                percent,
                contributions,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(super) fn goals(connection: &Connection) -> Result<Vec<SavingsGoal>> {
    load_goals(connection, None)
}

fn goal(connection: &Connection, id: &str) -> Result<Option<SavingsGoal>> {
    uuid(id, "id")?;
    Ok(load_goals(connection, Some(id))?.pop())
}

fn savings_reached(transaction: &Transaction<'_>, goal: &SavingsGoal, now: i64) -> Result<bool> {
    let reached = goal.saved_minor >= i128::from(goal.target_minor);
    if reached == goal.reached_at.is_some() {
        return Ok(false);
    }
    transaction.execute(
        "UPDATE savings_goals SET reached_at = ?2 WHERE id = ?1",
        params![goal.id, reached.then_some(now)],
    )?;
    if reached {
        return activity::record(
            transaction,
            Activity {
                kind: ActivityKind::FinanceSavingsReached,
                entity_id: uuid(&goal.id, "id")?,
                occurred_at_ms: now,
                area_id: None,
                operation_id: None,
            },
        );
    }
    Ok(false)
}

pub fn save_goal(
    connection: &mut Connection,
    input: GoalInput,
    now: i64,
) -> Result<ContributionResult> {
    let label = name(&input.name, MAX_BILL_NAME_CHARS, "name")?;
    let target = amount(input.target_minor, "targetMinor")?;
    let currency = money::currency(&input.currency, "currency")?;
    let date = optional_date(input.target_date.as_deref(), "targetDate")?;
    let notes = long_text(&input.notes, MAX_NOTES_CHARS, "notes")?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match (goal(&tx, &input.id)?, input.expected_revision) {
        (Some(current), None) => {
            return Ok(ContributionResult {
                goal: current,
                changed: false,
                activity_recorded: false,
            })
        }
        (Some(current), Some(expected)) => {
            check_revision(current.revision, expected)?;
            if current.archived_at.is_some() {
                return Err(AppError::new(ErrorCode::Conflict));
            }
            if current.currency != currency && !current.contributions.is_empty() {
                return Err(AppError::validation("currency"));
            }
            tx.execute(
                "UPDATE savings_goals SET name = ?2, target_minor = ?3, currency = ?4,
                        target_date = ?5, notes = ?6, updated_at = ?7, revision = revision + 1
                 WHERE id = ?1",
                params![input.id, label, target, currency, date, notes, now],
            )?;
        }
        (None, None) => {
            tx.execute(
                "INSERT INTO savings_goals (id, name, target_minor, currency, target_date, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![input.id, label, target, currency, date, notes, now],
            )?;
        }
        (None, Some(_)) => return Err(not_found()),
    }
    let current = goal(&tx, &input.id)?.ok_or_else(not_found)?;
    let recorded = savings_reached(&tx, &current, now)?;
    let saved = goal(&tx, &input.id)?.ok_or_else(not_found)?;
    tx.commit()?;
    Ok(ContributionResult {
        goal: saved,
        changed: true,
        activity_recorded: recorded,
    })
}

pub fn archive_savings_goal(
    connection: &mut Connection,
    change: ArchiveChange,
    now: i64,
) -> Result<(SavingsGoal, bool)> {
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = goal(&tx, &change.id)?.ok_or_else(not_found)?;
    check_revision(current.revision, change.expected_revision)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    tx.execute(
        "UPDATE savings_goals SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now), now],
    )?;
    let saved = goal(&tx, &change.id)?.ok_or_else(not_found)?;
    tx.commit()?;
    Ok((saved, true))
}

pub fn save_contribution(
    connection: &mut Connection,
    input: ContributionInput,
    edit: bool,
    now: i64,
) -> Result<ContributionResult> {
    uuid(&input.id, "id")?;
    uuid(&input.goal_id, "goalId")?;
    if input.amount_minor == 0 || input.amount_minor.unsigned_abs() > money::MAX_MINOR as u64 {
        return Err(AppError::validation("amountMinor"));
    }
    let date = local_date(&input.local_date, "localDate")?;
    let note = long_text(&input.note, MAX_NOTE_CHARS, "note")?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = goal(&tx, &input.goal_id)?.ok_or_else(not_found)?;
    let existing = tx
        .query_row(
            "SELECT goal_id FROM savings_contributions WHERE id = ?1",
            [&input.id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    match (existing.as_deref(), edit) {
        (Some(id), _) if id != input.goal_id => return Err(AppError::validation("id")),
        (Some(_), false) => {
            return Ok(ContributionResult {
                goal: current,
                changed: false,
                activity_recorded: false,
            })
        }
        (None, true) => return Err(not_found()),
        _ => {}
    }
    check_revision(current.revision, input.expected_revision)?;
    if current.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    tx.execute(
        "INSERT INTO savings_contributions (id, goal_id, amount_minor, local_date, note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET amount_minor = excluded.amount_minor,
            local_date = excluded.local_date, note = excluded.note",
        params![input.id, input.goal_id, input.amount_minor, date, note, now],
    )?;
    finish_contribution(tx, &input.goal_id, now)
}

pub fn delete_contribution(
    connection: &mut Connection,
    input: RemoveContribution,
    now: i64,
) -> Result<ContributionResult> {
    uuid(&input.id, "id")?;
    uuid(&input.goal_id, "goalId")?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = goal(&tx, &input.goal_id)?.ok_or_else(not_found)?;
    if !current.contributions.iter().any(|item| item.id == input.id) {
        return Ok(ContributionResult {
            goal: current,
            changed: false,
            activity_recorded: false,
        });
    }
    check_revision(current.revision, input.expected_revision)?;
    if current.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    tx.execute(
        "DELETE FROM savings_contributions WHERE id = ?1 AND goal_id = ?2",
        params![input.id, input.goal_id],
    )?;
    finish_contribution(tx, &input.goal_id, now)
}

fn finish_contribution(tx: Transaction<'_>, goal_id: &str, now: i64) -> Result<ContributionResult> {
    let current = goal(&tx, goal_id)?.ok_or_else(not_found)?;
    if current.saved_minor < 0 {
        return Err(AppError::validation("amountMinor"));
    }
    tx.execute(
        "UPDATE savings_goals SET updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![goal_id, now],
    )?;
    let recorded = savings_reached(&tx, &current, now)?;
    let goal = goal(&tx, goal_id)?.ok_or_else(not_found)?;
    tx.commit()?;
    Ok(ContributionResult {
        goal,
        changed: true,
        activity_recorded: recorded,
    })
}

fn load_plans(connection: &Connection, id: Option<&str>) -> Result<Vec<PurchasePlan>> {
    let mut statement = connection.prepare(
        "SELECT id, name, estimated_minor, currency, target_month, priority, status, shopping_item_id,
                notes, sort_order, created_at, updated_at, archived_at, revision
         FROM purchase_plans WHERE (?1 IS NULL OR id = ?1)
         ORDER BY archived_at IS NOT NULL, target_month IS NULL, target_month, priority IS NULL, priority, sort_order, id",
    )?;
    let rows = statement
        .query_map([id], |row| {
            Ok(PurchasePlan {
                id: row.get(0)?,
                name: row.get(1)?,
                estimated_minor: row.get(2)?,
                currency: row.get(3)?,
                target_month: row.get(4)?,
                priority: row.get(5)?,
                status: PlanStatus::parse(&row.get::<_, String>(6)?)?,
                shopping_item_id: row.get(7)?,
                notes: row.get(8)?,
                sort_order: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
                archived_at: row.get(12)?,
                revision: row.get(13)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(super) fn plans(connection: &Connection) -> Result<Vec<PurchasePlan>> {
    load_plans(connection, None)
}

fn plan(connection: &Connection, id: &str) -> Result<Option<PurchasePlan>> {
    uuid(id, "id")?;
    Ok(load_plans(connection, Some(id))?.pop())
}

pub fn save_plan(
    connection: &mut Connection,
    input: PlanInput,
    now: i64,
) -> Result<(PurchasePlan, bool)> {
    let label = name(&input.name, MAX_PLAN_NAME_CHARS, "name")?;
    let cost = amount(input.estimated_minor, "estimatedMinor")?;
    let currency = money::currency(&input.currency, "currency")?;
    let month = input
        .target_month
        .as_deref()
        .map(|value| month(value, "targetMonth"))
        .transpose()?;
    let notes = long_text(&input.notes, MAX_NOTES_CHARS, "notes")?;
    if input
        .priority
        .is_some_and(|value| !(1..=3).contains(&value))
    {
        return Err(AppError::validation("priority"));
    }
    if let Some(id) = &input.shopping_item_id {
        uuid(id, "shoppingItemId")?;
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = plan(&tx, &input.id)?;
    match (&current, input.expected_revision) {
        (Some(current), None) => return Ok((current.clone(), false)),
        (Some(current), Some(expected)) => {
            check_revision(current.revision, expected)?;
            if current.archived_at.is_some() {
                return Err(AppError::new(ErrorCode::Conflict));
            }
        }
        (None, Some(_)) => return Err(not_found()),
        (None, None) => {}
    }
    if let Some(id) = &input.shopping_item_id {
        let unchanged = current
            .as_ref()
            .and_then(|item| item.shopping_item_id.as_ref())
            == Some(id);
        let exists: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM shopping_items WHERE id = ?1 AND archived_at IS NULL)",
            [id],
            |row| row.get(0),
        )?;
        if !exists && !unchanged {
            return Err(AppError::validation("shoppingItemId"));
        }
    }
    tx.execute(
        "INSERT INTO purchase_plans (id, name, estimated_minor, currency, target_month, priority, status,
                                     shopping_item_id, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, estimated_minor = excluded.estimated_minor,
             currency = excluded.currency, target_month = excluded.target_month, priority = excluded.priority,
             status = excluded.status, shopping_item_id = excluded.shopping_item_id, notes = excluded.notes,
             updated_at = excluded.updated_at, revision = purchase_plans.revision + 1",
        params![input.id, label, cost, currency, month, input.priority, input.status.as_str(), input.shopping_item_id, notes, now],
    )?;
    let saved = plan(&tx, &input.id)?.ok_or_else(not_found)?;
    tx.commit()?;
    Ok((saved, true))
}

pub fn archive_plan(
    connection: &mut Connection,
    change: ArchiveChange,
    now: i64,
) -> Result<(PurchasePlan, bool)> {
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = plan(&tx, &change.id)?.ok_or_else(not_found)?;
    check_revision(current.revision, change.expected_revision)?;
    if current.archived_at.is_some() == change.archived {
        return Ok((current, false));
    }
    tx.execute(
        "UPDATE purchase_plans SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now), now],
    )?;
    let saved = plan(&tx, &change.id)?.ok_or_else(not_found)?;
    tx.commit()?;
    Ok((saved, true))
}

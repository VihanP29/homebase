//! Goal writes. Edits and state changes check a revision; creates take a
//! client id so a retry returns the original goal. Links are idempotent.

use rusqlite::{params, Connection, Transaction, TransactionBehavior};

use super::{
    long_text, require_area, require_goal, title, ArchiveChange, Category, Goal, GoalEdit,
    GoalLinkChange, GoalProgressChange, GoalState, GoalStateChange, LinkType, NewGoal,
    ProgressMode, MAX_GOAL_DESCRIPTION_CHARS, MAX_LINKS, MAX_UNIT_CHARS, MAX_VALUE,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::bump_guard,
    tasks::uuid,
    time, AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub goal: Goal,
    /// Whether this call inserted the goal (false for a retried create).
    pub created: bool,
}

/// Validated editable fields shared by create and edit.
struct Fields {
    title: String,
    description: String,
    category: Category,
    area_id: Option<String>,
    target_date: Option<String>,
    progress_mode: ProgressMode,
    manual_progress: Option<i64>,
    target_value: Option<i64>,
    current_value: Option<i64>,
    unit: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn fields(
    connection: &Connection,
    title_value: &str,
    description: &str,
    category: Category,
    area_id: Option<String>,
    target_date: Option<String>,
    progress_mode: ProgressMode,
    manual_progress: Option<i64>,
    target_value: Option<i64>,
    current_value: Option<i64>,
    unit: Option<String>,
) -> Result<Fields> {
    let title = title(title_value, "title")?;
    let description = long_text(description, MAX_GOAL_DESCRIPTION_CHARS, "description")?;
    let target_date = match target_date.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(value) => Some(time::format_date(time::date(value, "targetDate")?)),
    };
    if manual_progress.is_some_and(|value| !(0..=100).contains(&value)) {
        return Err(AppError::validation("manualProgress"));
    }
    if target_value.is_some_and(|value| !(1..=MAX_VALUE).contains(&value)) {
        return Err(AppError::validation("targetValue"));
    }
    if current_value.is_some_and(|value| !(0..=MAX_VALUE).contains(&value)) {
        return Err(AppError::validation("currentValue"));
    }
    if progress_mode == ProgressMode::Target && target_value.is_none() {
        return Err(AppError::validation("targetValue"));
    }
    let unit = match unit.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(value) if value.chars().count() > MAX_UNIT_CHARS => {
            return Err(AppError::validation("unit"))
        }
        Some(value) => Some(value.to_owned()),
    };
    require_area(connection, area_id.as_deref())?;
    Ok(Fields {
        title,
        description,
        category,
        area_id,
        target_date,
        progress_mode,
        manual_progress,
        target_value,
        current_value: match (progress_mode, current_value) {
            (ProgressMode::Target, None) => Some(0),
            (_, value) => value,
        },
        unit,
    })
}

pub fn create_goal(connection: &mut Connection, new: NewGoal, now_ms: i64) -> Result<CreateResult> {
    uuid(&new.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let valid = fields(
        &transaction,
        &new.title,
        &new.description,
        new.category,
        new.area_id,
        new.target_date,
        new.progress_mode,
        new.manual_progress,
        new.target_value,
        new.current_value,
        new.unit,
    )?;
    if let Some(existing) = super::get_goal(&transaction, &new.id)? {
        // A retried create after a lost reply; other content is a conflict.
        return if existing.title == valid.title && existing.category == valid.category {
            Ok(CreateResult {
                goal: existing,
                created: false,
            })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let sort_order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM goals",
        [],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO goals (id, title, description, category, area_id, target_date, progress_mode,
             manual_progress, target_value, current_value, unit, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        params![
            new.id,
            valid.title,
            valid.description,
            valid.category.as_str(),
            valid.area_id,
            valid.target_date,
            valid.progress_mode.as_str(),
            valid.manual_progress,
            valid.target_value,
            valid.current_value,
            valid.unit,
            sort_order,
            now_ms
        ],
    )?;
    let goal = require_goal(&transaction, &new.id)?;
    transaction.commit()?;
    Ok(CreateResult {
        goal,
        created: true,
    })
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Goal> {
    uuid(id, "id")?;
    let goal = require_goal(transaction, id)?;
    if goal.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(goal.revision)?;
    Ok(goal)
}

/// An archived goal is read-only until restored.
fn writable(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Goal> {
    let goal = current(transaction, id, expected)?;
    if goal.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(goal)
}

pub fn edit_goal(connection: &mut Connection, edit: GoalEdit, now_ms: i64) -> Result<(Goal, bool)> {
    uuid(&edit.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let goal = writable(&transaction, &edit.id, edit.expected_revision)?;
    // An unchanged area may stay even if it was archived since.
    let area = if edit.area_id == goal.area_id {
        None
    } else {
        edit.area_id.clone()
    };
    let mut valid = fields(
        &transaction,
        &edit.title,
        &edit.description,
        edit.category,
        area,
        edit.target_date,
        edit.progress_mode,
        edit.manual_progress,
        edit.target_value,
        edit.current_value,
        edit.unit,
    )?;
    valid.area_id = edit.area_id;
    let changed = goal.title != valid.title
        || goal.description != valid.description
        || goal.category != valid.category
        || goal.area_id != valid.area_id
        || goal.target_date != valid.target_date
        || goal.progress_mode != valid.progress_mode
        || goal.manual_progress.map(i64::from) != valid.manual_progress
        || goal.target_value != valid.target_value
        || goal.current_value != valid.current_value
        || goal.unit != valid.unit;
    if !changed {
        return Ok((goal, false));
    }
    transaction.execute(
        "UPDATE goals SET title = ?2, description = ?3, category = ?4, area_id = ?5,
             target_date = ?6, progress_mode = ?7, manual_progress = ?8, target_value = ?9,
             current_value = ?10, unit = ?11, updated_at = ?12, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            valid.title,
            valid.description,
            valid.category.as_str(),
            valid.area_id,
            valid.target_date,
            valid.progress_mode.as_str(),
            valid.manual_progress,
            valid.target_value,
            valid.current_value,
            valid.unit,
            now_ms
        ],
    )?;
    let goal = require_goal(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((goal, true))
}

/// Active, paused, achieved or dropped. Reaching `achieved` records
/// `goal.reached` once per transition; leaving it clears `achieved_at` but
/// keeps the activity history.
pub fn set_goal_state(
    connection: &mut Connection,
    change: GoalStateChange,
    now_ms: i64,
) -> Result<(Goal, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let goal = writable(&transaction, &change.id, change.expected_revision)?;
    if goal.state == change.state {
        return Ok((goal, false));
    }
    let achieved = change.state == GoalState::Achieved;
    transaction.execute(
        "UPDATE goals SET state = ?2, achieved_at = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = ?1",
        params![
            change.id,
            change.state.as_str(),
            achieved.then_some(now_ms),
            now_ms
        ],
    )?;
    if achieved {
        activity::record(
            &transaction,
            Activity {
                kind: ActivityKind::GoalReached,
                entity_id: uuid(&change.id, "id")?,
                area_id: goal
                    .area_id
                    .as_deref()
                    .map(|area| uuid(area, "areaId"))
                    .transpose()?,
                occurred_at_ms: now_ms,
                operation_id: None,
            },
        )?;
    }
    let goal = require_goal(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((goal, true))
}

/// The quick progress control: the manual percentage or the current value.
pub fn set_goal_progress(
    connection: &mut Connection,
    change: GoalProgressChange,
    now_ms: i64,
) -> Result<(Goal, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let goal = writable(&transaction, &change.id, change.expected_revision)?;
    let column = match goal.progress_mode {
        ProgressMode::Manual => {
            if !(0..=100).contains(&change.value) {
                return Err(AppError::validation("manualProgress"));
            }
            if goal.manual_progress.map(i64::from) == Some(change.value) {
                return Ok((goal, false));
            }
            "manual_progress"
        }
        ProgressMode::Target => {
            if !(0..=MAX_VALUE).contains(&change.value) {
                return Err(AppError::validation("currentValue"));
            }
            if goal.current_value == Some(change.value) {
                return Ok((goal, false));
            }
            "current_value"
        }
        // Linked progress follows the links; none has nothing to set.
        ProgressMode::None | ProgressMode::Linked => {
            return Err(AppError::validation("progressMode"))
        }
    };
    transaction.execute(
        &format!(
            "UPDATE goals SET {column} = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1"
        ),
        params![change.id, change.value, now_ms],
    )?;
    let goal = require_goal(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((goal, true))
}

/// Archives or restores. Archived goals keep every field and link.
pub fn archive_goal(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<(Goal, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let goal = current(&transaction, &change.id, change.expected_revision)?;
    if goal.archived_at.is_some() == change.archived {
        return Ok((goal, false));
    }
    transaction.execute(
        "UPDATE goals SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let goal = require_goal(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((goal, true))
}

/// Table, column and source table of a link kind.
fn link_table(kind: LinkType) -> (&'static str, &'static str, &'static str) {
    match kind {
        LinkType::Project => ("goal_projects", "project_id", "projects"),
        LinkType::Task => ("goal_tasks", "task_id", "tasks"),
        LinkType::Milestone => ("goal_milestones", "milestone_id", "milestones"),
        LinkType::Habit => ("goal_habits", "habit_id", "habits"),
    }
}

/// Links or unlinks a project, task, milestone or habit. Idempotent: linking
/// twice or unlinking a missing link changes nothing. A new link needs a
/// target that exists and is not archived; unlinking always works.
pub fn set_goal_link(
    connection: &mut Connection,
    change: GoalLinkChange,
    now_ms: i64,
) -> Result<(Goal, bool)> {
    uuid(&change.goal_id, "goalId")?;
    uuid(&change.target_id, "targetId")?;
    let (table, column, source) = link_table(change.target_type);
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let goal = require_goal(&transaction, &change.goal_id)?;
    let exists: bool = transaction.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE goal_id = ?1 AND {column} = ?2)"),
        params![change.goal_id, change.target_id],
        |row| row.get(0),
    )?;
    if exists == change.linked {
        return Ok((goal, false));
    }
    if change.linked {
        if goal.archived_at.is_some() {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let target: bool = transaction.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM {source} WHERE id = ?1 AND archived_at IS NULL)"
            ),
            [&change.target_id],
            |row| row.get(0),
        )?;
        if !target {
            return Err(AppError::validation("targetId"));
        }
        let count: i64 = transaction.query_row(
            &format!("SELECT count(*) FROM {table} WHERE goal_id = ?1"),
            [&change.goal_id],
            |row| row.get(0),
        )?;
        if count >= MAX_LINKS {
            return Err(AppError::validation("targetId"));
        }
        transaction.execute(
            &format!("INSERT INTO {table} (goal_id, {column}, created_at) VALUES (?1, ?2, ?3)"),
            params![change.goal_id, change.target_id, now_ms],
        )?;
    } else {
        transaction.execute(
            &format!("DELETE FROM {table} WHERE goal_id = ?1 AND {column} = ?2"),
            params![change.goal_id, change.target_id],
        )?;
    }
    // Links are not goal fields: no revision change, so an open edit form
    // never conflicts with linking.
    let goal = require_goal(&transaction, &change.goal_id)?;
    transaction.commit()?;
    Ok((goal, true))
}

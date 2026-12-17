//! End-of-day review. Unfinished work for a date is every open task planned
//! for that date. The user chooses an outcome for each one; nothing is moved
//! or dropped without a choice:
//! - roll: plan the task for a later date the user picked,
//! - keep: leave it planned for the reviewed date (it stays visible as
//!   carried-over work),
//! - unplan: clear the planned date (back to the backlog).
//!
//! Completed tasks of the day are recorded as `done`. Completion itself goes
//! through the tasks module (checkboxes), never through the review. Due dates
//! never change. Outcomes and the review record commit in one transaction,
//! and a retried submit (same id) applies nothing twice.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{clipped_minutes, CompletedTask, Day, DayQuery, ReviewDay, TASK_SOURCE, VISIBLE};
use crate::{
    activity::{self, Activity, ActivityKind},
    schedule::{BlockStatus, TimeBlock},
    tasks, time, AppError, ErrorCode, Result,
};

const MAX_REVISION: i64 = super::MAX_REVISION;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCandidate {
    pub task_id: String,
    pub title: String,
    pub area_id: String,
    pub planned_date: String,
    pub due_date: Option<String>,
    pub revision: i64,
    /// Block time for this task on the date (skipped blocks excluded).
    pub planned_minutes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewChoice {
    Roll,
    Keep,
    Unplan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewOutcome {
    Done,
    Rolled,
    Unplanned,
    Kept,
}

impl ReviewOutcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Rolled => "rolled",
            Self::Unplanned => "unplanned",
            Self::Kept => "kept",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "done" => Self::Done,
            "rolled" => Self::Rolled,
            "unplanned" => Self::Unplanned,
            "kept" => Self::Kept,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewDecision {
    pub task_id: String,
    pub expected_revision: i64,
    pub choice: ReviewChoice,
    /// Required for `roll`: a date after the reviewed date.
    #[serde(default)]
    pub roll_to: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewSubmit {
    /// Client-generated so a retried submit applies once.
    pub id: String,
    pub date: String,
    pub time_zone: String,
    #[serde(default)]
    pub reflection: String,
    /// One decision for every unfinished task, in display order.
    pub decisions: Vec<ReviewDecision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewItem {
    pub task_id: Option<String>,
    pub task_title: String,
    pub outcome: ReviewOutcome,
    pub rolled_to: Option<String>,
    pub previous_planned_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyReview {
    pub id: String,
    pub date: String,
    pub time_zone: String,
    pub reflection: String,
    pub planned_minutes: i64,
    pub actual_minutes: i64,
    pub created_at: i64,
    pub items: Vec<ReviewItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewResult {
    pub review: DailyReview,
    pub changed: bool,
    /// Whether any task's planned date changed.
    pub tasks_changed: bool,
}

fn candidates(
    connection: &Connection,
    day: &Day,
    blocks: &[TimeBlock],
) -> Result<Vec<ReviewCandidate>> {
    let mut minutes: HashMap<&str, i64> = HashMap::new();
    for block in blocks
        .iter()
        .filter(|block| block.status != BlockStatus::Skipped)
    {
        if let Some(task_id) = block.task_id.as_deref() {
            *minutes.entry(task_id).or_default() +=
                clipped_minutes(block.start_ms, block.end_ms, day.range);
        }
    }
    let mut statement = connection.prepare_cached(&format!(
        "SELECT t.id, t.title, l.area_id, t.planned_date, t.due_date, t.revision
         FROM {TASK_SOURCE}
         WHERE {VISIBLE} AND t.status = 'open' AND t.planned_date = ?1
         ORDER BY coalesce(t.priority, 9), t.sort_order, t.created_at, t.id"
    ))?;
    let rows = statement.query_map([&day.text], |row| {
        Ok(ReviewCandidate {
            task_id: row.get(0)?,
            title: row.get(1)?,
            area_id: row.get(2)?,
            planned_date: row.get(3)?,
            due_date: row.get(4)?,
            revision: row.get(5)?,
            planned_minutes: 0,
        })
    })?;
    let mut list = Vec::new();
    for row in rows {
        let mut candidate = row?;
        candidate.planned_minutes = minutes
            .get(candidate.task_id.as_str())
            .copied()
            .unwrap_or(0);
        list.push(candidate);
    }
    Ok(list)
}

fn completed(connection: &Connection, day: &Day) -> Result<Vec<CompletedTask>> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT t.id, t.title, l.area_id, t.completed_at FROM {TASK_SOURCE}
         WHERE {VISIBLE} AND t.status = 'completed' AND t.completed_at >= ?1 AND t.completed_at < ?2
         ORDER BY t.completed_at, t.id"
    ))?;
    let tasks = statement
        .query_map(params![day.range.start_ms, day.range.end_ms], |row| {
            Ok(CompletedTask {
                id: row.get(0)?,
                title: row.get(1)?,
                area_id: row.get(2)?,
                completed_at: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tasks)
}

fn review_row(row: &Row<'_>) -> rusqlite::Result<DailyReview> {
    Ok(DailyReview {
        id: row.get(0)?,
        date: row.get(1)?,
        time_zone: row.get(2)?,
        reflection: row.get(3)?,
        planned_minutes: row.get(4)?,
        actual_minutes: row.get(5)?,
        created_at: row.get(6)?,
        items: Vec::new(),
    })
}

const REVIEW_COLUMNS: &str =
    "id, local_date, time_zone, reflection, planned_minutes, actual_minutes, created_at";

fn items(connection: &Connection, review_id: &str) -> Result<Vec<ReviewItem>> {
    let mut statement = connection.prepare_cached(
        "SELECT task_id, task_title, outcome, rolled_to, previous_planned_date
         FROM daily_review_items WHERE review_id = ?1 ORDER BY position",
    )?;
    let items = statement
        .query_map([review_id], |row| {
            Ok(ReviewItem {
                task_id: row.get(0)?,
                task_title: row.get(1)?,
                outcome: ReviewOutcome::parse(&row.get::<_, String>(2)?)?,
                rolled_to: row.get(3)?,
                previous_planned_date: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items)
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<DailyReview>> {
    let review = connection
        .query_row(
            &format!("SELECT {REVIEW_COLUMNS} FROM daily_reviews WHERE id = ?1"),
            [id],
            review_row,
        )
        .optional()?;
    let Some(mut review) = review else {
        return Ok(None);
    };
    review.items = items(connection, &review.id)?;
    Ok(Some(review))
}

/// Saved reviews of a date, newest first.
pub fn history(connection: &Connection, date: &str) -> Result<Vec<DailyReview>> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {REVIEW_COLUMNS} FROM daily_reviews WHERE local_date = ?1
         ORDER BY created_at DESC, id"
    ))?;
    let mut reviews = statement
        .query_map([date], review_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for review in &mut reviews {
        review.items = items(connection, &review.id)?;
    }
    Ok(reviews)
}

pub(super) fn for_day(
    connection: &Connection,
    day: &Day,
    blocks: &[TimeBlock],
) -> Result<ReviewDay> {
    Ok(ReviewDay {
        unfinished: candidates(connection, day, blocks)?,
        completed: completed(connection, day)?,
        reviews: history(connection, &day.text)?,
    })
}

fn reflection(value: &str) -> Result<String> {
    if value.chars().count() > 10_000 {
        return Err(AppError::validation("reflection"));
    }
    Ok(value.trim().to_owned())
}

pub fn submit(
    connection: &mut Connection,
    submit: ReviewSubmit,
    now_ms: i64,
) -> Result<ReviewResult> {
    let review_id = tasks::uuid(&submit.id, "id")?;
    let day = super::day(&submit.date, &submit.time_zone)?;
    let reflection = reflection(&submit.reflection)?;
    let mut seen = HashSet::new();
    for decision in &submit.decisions {
        tasks::uuid(&decision.task_id, "decisions")?;
        if !seen.insert(decision.task_id.as_str()) {
            return Err(AppError::validation("decisions"));
        }
        match (decision.choice, &decision.roll_to) {
            (ReviewChoice::Roll, Some(date)) => {
                let target = time::date(date, "rollTo")?;
                if target <= day.date {
                    return Err(AppError::validation("rollTo"));
                }
            }
            (ReviewChoice::Roll, None) => return Err(AppError::validation("rollTo")),
            (_, Some(_)) => return Err(AppError::validation("rollTo")),
            (_, None) => {}
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &submit.id)? {
        // A retried submit after a lost reply. A different date is a conflict.
        if existing.date != day.text {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        transaction.commit()?;
        return Ok(ReviewResult {
            review: existing,
            changed: false,
            tasks_changed: false,
        });
    }
    let overview = super::overview(
        &transaction,
        &DayQuery {
            date: day.text.clone(),
            time_zone: day.zone_name.clone(),
        },
        now_ms,
    )?;
    let open: HashMap<&str, &ReviewCandidate> = overview
        .review
        .unfinished
        .iter()
        .map(|candidate| (candidate.task_id.as_str(), candidate))
        .collect();
    // The decisions must cover exactly the current unfinished work, at the
    // revisions the user saw. Anything else means the day changed: reload.
    if submit.decisions.len() != open.len() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    for decision in &submit.decisions {
        let candidate = open
            .get(decision.task_id.as_str())
            .ok_or(AppError::new(ErrorCode::Conflict))?;
        if candidate.revision != decision.expected_revision {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        if candidate.revision >= MAX_REVISION {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
    }
    transaction.execute(
        "INSERT INTO daily_reviews (id, local_date, time_zone, reflection, planned_minutes,
             actual_minutes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            submit.id,
            day.text,
            day.zone_name,
            reflection,
            overview.totals.planned_minutes,
            overview.totals.actual_minutes,
            now_ms
        ],
    )?;
    let mut tasks_changed = false;
    let mut position: i64 = 0;
    for decision in &submit.decisions {
        let candidate = open[decision.task_id.as_str()];
        let outcome = match decision.choice {
            ReviewChoice::Roll => {
                // Only the planned date moves, to the date the user chose.
                let changed = transaction.execute(
                    "UPDATE tasks SET planned_date = ?2, someday = 0, updated_at = ?3,
                         revision = revision + 1
                     WHERE id = ?1 AND status = 'open' AND revision = ?4",
                    params![
                        decision.task_id,
                        decision.roll_to,
                        now_ms,
                        decision.expected_revision
                    ],
                )?;
                if changed != 1 {
                    return Err(AppError::new(ErrorCode::Conflict));
                }
                tasks_changed = true;
                ReviewOutcome::Rolled
            }
            ReviewChoice::Unplan => {
                let changed = transaction.execute(
                    "UPDATE tasks SET planned_date = NULL, updated_at = ?2, revision = revision + 1
                     WHERE id = ?1 AND status = 'open' AND revision = ?3",
                    params![decision.task_id, now_ms, decision.expected_revision],
                )?;
                if changed != 1 {
                    return Err(AppError::new(ErrorCode::Conflict));
                }
                tasks_changed = true;
                ReviewOutcome::Unplanned
            }
            ReviewChoice::Keep => ReviewOutcome::Kept,
        };
        transaction.execute(
            "INSERT INTO daily_review_items (review_id, position, task_id, task_title, outcome,
                 rolled_to, previous_planned_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                submit.id,
                position,
                decision.task_id,
                candidate.title,
                outcome.as_str(),
                decision.roll_to,
                candidate.planned_date
            ],
        )?;
        position += 1;
    }
    for task in &overview.review.completed {
        transaction.execute(
            "INSERT INTO daily_review_items (review_id, position, task_id, task_title, outcome)
             VALUES (?1, ?2, ?3, ?4, 'done')",
            params![submit.id, position, task.id, task.title],
        )?;
        position += 1;
    }
    activity::record(
        &transaction,
        Activity {
            kind: ActivityKind::DailyReviewCompleted,
            entity_id: review_id,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(review_id),
        },
    )?;
    let review = get(&transaction, &submit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(ReviewResult {
        review,
        changed: true,
        tasks_changed,
    })
}

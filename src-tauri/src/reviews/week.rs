//! Live section data of a week, computed from every module's tables (read
//! only). Used while drafting and, once, at completion for the snapshot.
//!
//! Privacy: no journal text, no reflection, no note or session text and no
//! private capture text is ever read into this structure. Journal entries are
//! counted only; private captures show a generic title.

use std::collections::BTreeSet;

use jiff::tz::TimeZone;
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

use super::{local_today, Section};
use crate::{
    calendar,
    planner::{TASK_SOURCE, VISIBLE},
    recommend, time, Result,
};

/// Items listed per group; `total` keeps the full count.
pub const LIST_LIMIT: usize = 25;
/// A project untouched this long is inactive.
pub const INACTIVE_DAYS: i64 = 14;
/// An Inbox capture older than this is "forgotten".
pub const FORGOTTEN_DAYS: i64 = 14;
/// Upcoming deadlines, reminders and events: the next seven days.
pub const UPCOMING_DAYS: i64 = 7;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed<T> {
    pub total: i64,
    pub items: Vec<T>,
}

impl<T> Listed<T> {
    fn of(mut items: Vec<T>) -> Self {
        let total = i64::try_from(items.len()).unwrap_or(i64::MAX);
        items.truncate(LIST_LIMIT);
        Self { total, items }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub tasks_completed: i64,
    pub projects_worked_on: i64,
    pub milestones_reached: i64,
    pub learning_sessions: i64,
    pub learning_minutes: i64,
    /// A count only: journal text never leaves the Journal.
    pub journal_entries: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskLine {
    pub id: String,
    pub title: String,
    pub due_date: Option<String>,
    pub planned_date: Option<String>,
    pub completed_at: Option<i64>,
    pub project_name: Option<String>,
    pub area_name: String,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaAttention {
    pub area_id: String,
    pub name: String,
    pub overdue: i64,
    pub unfinished: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Responsibilities {
    pub completed: Listed<TaskLine>,
    pub unfinished: Listed<TaskLine>,
    pub overdue: Listed<TaskLine>,
    pub upcoming: Listed<TaskLine>,
    pub areas_needing_attention: Vec<AreaAttention>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestoneLine {
    pub id: String,
    pub title: String,
    pub project_id: String,
    pub project_name: String,
    pub completed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLine {
    pub id: String,
    pub name: String,
    pub status: String,
    pub tasks_completed: i64,
    pub last_worked_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NextAction {
    pub project_id: String,
    pub project_name: String,
    pub task_id: String,
    pub title: String,
    pub planned_date: Option<String>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsSection {
    pub milestones_reached: Vec<MilestoneLine>,
    pub worked_on: Vec<ProjectLine>,
    pub inactive: Vec<ProjectLine>,
    pub next_actions: Vec<NextAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLine {
    pub id: String,
    pub topic_id: String,
    pub topic_title: String,
    pub started_at: i64,
    pub minutes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicLine {
    pub id: String,
    pub title: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceLine {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningSection {
    pub sessions: Listed<SessionLine>,
    pub topics_explored: Vec<TopicLine>,
    pub resources_consumed: Listed<ResourceLine>,
    pub topics_to_continue: Vec<TopicLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreLine {
    pub id: String,
    pub title: String,
    pub category: String,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderLine {
    pub id: String,
    pub title: String,
    pub due_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventLine {
    pub event_id: String,
    pub title: String,
    pub start_date: String,
    pub start_time: Option<String>,
    pub all_day: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSection {
    pub saved_explore: Listed<ExploreLine>,
    pub reminders: Listed<ReminderLine>,
    pub upcoming_events: Listed<EventLine>,
    // Pre-M6 snapshots contain no shopping list.
    pub shopping: Option<Listed<ShoppingLine>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureLine {
    pub id: String,
    /// "Private capture" for a private capture.
    pub title: String,
    pub private: bool,
    pub captured_at: i64,
    /// Older than [`FORGOTTEN_DAYS`].
    pub forgotten: bool,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateLine {
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub why: String,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxSection {
    pub open: Listed<CaptureLine>,
    /// `recommend::weekly_review_candidates`: forgotten saved items.
    pub rediscover: Vec<CandidateLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancesSection {
    pub available: bool,
    #[serde(default)]
    pub spending: Vec<SpendingLine>,
    #[serde(default)]
    pub budgets: Vec<BudgetLine>,
    pub bills: Option<Listed<BillLine>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShoppingLine {
    pub id: String,
    pub name: String,
    pub quantity: i64,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingLine {
    pub currency: String,
    // Aggregate minor units can exceed JS's safe integer range.
    pub amount_minor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetLine {
    pub month: String,
    pub category: Option<String>,
    pub currency: String,
    pub amount_minor: i64,
    pub remaining_minor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BillLine {
    pub id: String,
    pub name: String,
    pub due: String,
    pub currency: String,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedHighlight {
    pub key: String,
    pub text: String,
}

/// The week's sections. A skipped section is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekData {
    pub week_start: String,
    pub week_end: String,
    /// "Today" for overdue and upcoming items.
    pub reference_date: String,
    pub stats: Stats,
    pub responsibilities: Option<Responsibilities>,
    pub projects: Option<ProjectsSection>,
    pub learning: Option<LearningSection>,
    pub personal: Option<PersonalSection>,
    pub inbox: Option<InboxSection>,
    pub finances: Option<FinancesSection>,
    pub suggested_highlights: Vec<SuggestedHighlight>,
}

struct Range {
    start_ms: i64,
    end_ms: i64,
    week_start: String,
    week_end: String,
    today: String,
    upcoming_end: String,
}

const TASK_LINE: &str = "SELECT t.id, t.title, t.due_date, t.planned_date, t.completed_at,
        p.name, a.name, t.revision";

fn task_line(row: &Row<'_>) -> rusqlite::Result<TaskLine> {
    Ok(TaskLine {
        id: row.get(0)?,
        title: row.get(1)?,
        due_date: row.get(2)?,
        planned_date: row.get(3)?,
        completed_at: row.get(4)?,
        project_name: row.get(5)?,
        area_name: row.get(6)?,
        revision: row.get(7)?,
    })
}

fn tasks(
    connection: &Connection,
    filter: &str,
    order: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<TaskLine>> {
    let mut statement = connection.prepare(&format!(
        "{TASK_LINE} FROM {TASK_SOURCE} LEFT JOIN projects p ON p.id = t.project_id
         WHERE {VISIBLE} AND {filter} ORDER BY {order}, t.id LIMIT 1000"
    ))?;
    let rows = statement
        .query_map(args, task_line)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn responsibilities(connection: &Connection, range: &Range) -> Result<Responsibilities> {
    let completed = tasks(
        connection,
        "t.status = 'completed' AND t.completed_at >= ?1 AND t.completed_at < ?2",
        "t.completed_at DESC",
        &[&range.start_ms, &range.end_ms],
    )?;
    let unfinished = tasks(
        connection,
        "t.status = 'open' AND t.someday = 0 AND t.planned_date IS NOT NULL AND t.planned_date <= ?1",
        "t.planned_date, t.sort_order",
        &[&range.week_end],
    )?;
    let overdue = tasks(
        connection,
        "t.status = 'open' AND t.due_date IS NOT NULL AND t.due_date < ?1",
        "t.due_date, t.sort_order",
        &[&range.today],
    )?;
    let upcoming = tasks(
        connection,
        "t.status = 'open' AND t.due_date IS NOT NULL AND t.due_date >= ?1 AND t.due_date < ?2",
        "t.due_date, t.sort_order",
        &[&range.today, &range.upcoming_end],
    )?;
    let mut statement = connection.prepare(&format!(
        "SELECT a.id, a.name,
                sum(t.due_date IS NOT NULL AND t.due_date < ?1),
                sum(t.someday = 0 AND t.planned_date IS NOT NULL AND t.planned_date <= ?2)
         FROM {TASK_SOURCE} WHERE {VISIBLE} AND t.status = 'open'
         GROUP BY a.id HAVING sum(t.due_date IS NOT NULL AND t.due_date < ?1) > 0
         ORDER BY 3 DESC, 4 DESC, a.sort_order, a.id"
    ))?;
    let areas_needing_attention = statement
        .query_map(params![range.today, range.week_end], |row| {
            Ok(AreaAttention {
                area_id: row.get(0)?,
                name: row.get(1)?,
                overdue: row.get(2)?,
                unfinished: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Responsibilities {
        completed: Listed::of(completed),
        unfinished: Listed::of(unfinished),
        overdue: Listed::of(overdue),
        upcoming: Listed::of(upcoming),
        areas_needing_attention,
    })
}

fn project_line(row: &Row<'_>) -> rusqlite::Result<ProjectLine> {
    Ok(ProjectLine {
        id: row.get(0)?,
        name: row.get(1)?,
        status: row.get(2)?,
        tasks_completed: row.get(3)?,
        last_worked_at: row.get(4)?,
    })
}

fn projects(connection: &Connection, range: &Range) -> Result<ProjectsSection> {
    let mut statement = connection.prepare(
        "SELECT m.id, m.title, m.project_id, p.name, m.completed_at
         FROM milestones m JOIN projects p ON p.id = m.project_id
         WHERE m.status = 'done' AND m.archived_at IS NULL AND p.archived_at IS NULL
           AND m.completed_at >= ?1 AND m.completed_at < ?2
         ORDER BY m.completed_at, m.id",
    )?;
    let milestones_reached = statement
        .query_map(params![range.start_ms, range.end_ms], |row| {
            Ok(MilestoneLine {
                id: row.get(0)?,
                title: row.get(1)?,
                project_id: row.get(2)?,
                project_name: row.get(3)?,
                completed_at: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT p.id, p.name, p.status,
                (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.archived_at IS NULL
                   AND t.status = 'completed' AND t.completed_at >= ?1 AND t.completed_at < ?2),
                p.last_worked_at
         FROM projects p WHERE p.archived_at IS NULL AND (
             (p.last_worked_at >= ?1 AND p.last_worked_at < ?2)
             OR EXISTS (SELECT 1 FROM tasks t WHERE t.project_id = p.id AND t.archived_at IS NULL
                   AND t.status = 'completed' AND t.completed_at >= ?1 AND t.completed_at < ?2)
             OR EXISTS (SELECT 1 FROM milestones m WHERE m.project_id = p.id AND m.archived_at IS NULL
                   AND m.completed_at >= ?1 AND m.completed_at < ?2))
         ORDER BY 4 DESC, p.sort_order, p.id",
    )?;
    let worked_on = statement
        .query_map(params![range.start_ms, range.end_ms], project_line)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT p.id, p.name, p.status, 0, p.last_worked_at FROM projects p
         WHERE p.archived_at IS NULL AND p.status = 'active'
           AND coalesce(p.last_worked_at, p.created_at) < ?1
           AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.project_id = p.id AND t.completed_at >= ?1)
           AND NOT EXISTS (SELECT 1 FROM milestones m WHERE m.project_id = p.id AND m.completed_at >= ?1)
         ORDER BY coalesce(p.last_worked_at, p.created_at), p.id LIMIT 25",
    )?;
    let inactive = statement
        .query_map([range.end_ms - INACTIVE_DAYS * DAY_MS], project_line)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // The pinned task when it is open, otherwise the first open task.
    let mut statement = connection.prepare(&format!(
        "SELECT p.id, p.name, t.id, t.title, t.planned_date, t.revision
         FROM projects p CROSS JOIN {TASK_SOURCE}
         WHERE t.id = coalesce(
             (SELECT x.id FROM tasks x WHERE x.id = p.pinned_task_id AND x.status = 'open'
                AND x.archived_at IS NULL),
             (SELECT x.id FROM tasks x WHERE x.project_id = p.id AND x.status = 'open'
                AND x.archived_at IS NULL AND x.parent_task_id IS NULL
              ORDER BY x.planned_date IS NULL, x.planned_date, x.sort_order, x.id LIMIT 1))
           AND p.archived_at IS NULL AND p.status = 'active' AND {VISIBLE}
         ORDER BY p.sort_order, p.id LIMIT 25"
    ))?;
    let next_actions = statement
        .query_map([], |row| {
            Ok(NextAction {
                project_id: row.get(0)?,
                project_name: row.get(1)?,
                task_id: row.get(2)?,
                title: row.get(3)?,
                planned_date: row.get(4)?,
                revision: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ProjectsSection {
        milestones_reached,
        worked_on,
        inactive,
        next_actions,
    })
}

fn topic_line(row: &Row<'_>) -> rusqlite::Result<TopicLine> {
    Ok(TopicLine {
        id: row.get(0)?,
        title: row.get(1)?,
        state: row.get(2)?,
    })
}

fn learning(connection: &Connection, range: &Range) -> Result<LearningSection> {
    // Finished sessions only; session notes and insights are never read.
    let mut statement = connection.prepare(
        "SELECT s.id, s.topic_id, t.title, s.started_at,
                max(0, (s.ended_at - s.started_at) / 60000)
         FROM learning_sessions s JOIN learning_topics t ON t.id = s.topic_id
         WHERE s.ended_at IS NOT NULL AND s.ended_at >= ?1 AND s.ended_at < ?2
         ORDER BY s.started_at, s.id",
    )?;
    let sessions = statement
        .query_map(params![range.start_ms, range.end_ms], |row| {
            Ok(SessionLine {
                id: row.get(0)?,
                topic_id: row.get(1)?,
                topic_title: row.get(2)?,
                started_at: row.get(3)?,
                minutes: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT t.id, t.title, t.state FROM learning_topics t
         WHERE t.archived_at IS NULL AND t.id IN (
             SELECT s.topic_id FROM learning_sessions s
             WHERE s.ended_at >= ?1 AND s.ended_at < ?2
             UNION
             SELECT st.topic_id FROM learning_session_topics st
             JOIN learning_sessions s ON s.id = st.session_id
             WHERE s.ended_at >= ?1 AND s.ended_at < ?2)
         ORDER BY t.title COLLATE NOCASE, t.id",
    )?;
    let topics_explored = statement
        .query_map(params![range.start_ms, range.end_ms], topic_line)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT r.id, r.title FROM resources r
         WHERE r.archived_at IS NULL AND (
             r.id IN (SELECT sr.resource_id FROM learning_session_resources sr
                      JOIN learning_sessions s ON s.id = sr.session_id
                      WHERE s.ended_at >= ?1 AND s.ended_at < ?2)
             OR (r.reading_status = 'done' AND r.updated_at >= ?1 AND r.updated_at < ?2))
         ORDER BY r.title COLLATE NOCASE, r.id LIMIT 1000",
    )?;
    let resources = statement
        .query_map(params![range.start_ms, range.end_ms], |row| {
            Ok(ResourceLine {
                id: row.get(0)?,
                title: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT t.id, t.title, t.state FROM learning_topics t
         WHERE t.archived_at IS NULL AND t.state IN ('exploring', 'in_progress', 'queued')
         ORDER BY t.last_session_at IS NULL, t.last_session_at DESC, t.queue_position, t.id
         LIMIT 10",
    )?;
    let topics_to_continue = statement
        .query_map([], topic_line)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(LearningSection {
        sessions: Listed::of(sessions),
        topics_explored,
        resources_consumed: Listed::of(resources),
        topics_to_continue,
    })
}

fn personal(
    connection: &Connection,
    range: &Range,
    zone: &TimeZone,
    now_ms: i64,
) -> Result<PersonalSection> {
    let mut statement = connection.prepare(
        "SELECT id, title, category, revision FROM explore_items
         WHERE archived_at IS NULL AND state = 'saved' AND created_at >= ?1 AND created_at < ?2
         ORDER BY created_at DESC, id LIMIT 1000",
    )?;
    let saved = statement
        .query_map(params![range.start_ms, range.end_ms], |row| {
            Ok(ExploreLine {
                id: row.get(0)?,
                title: row.get(1)?,
                category: row.get(2)?,
                revision: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let upcoming_end = time::start_of_day(time::date(&range.upcoming_end, "date")?, zone)?;
    // Reminder notes are never read, only titles and times.
    let mut statement = connection.prepare(
        "SELECT id, title, due_at FROM reminders
         WHERE state IN ('scheduled', 'snoozed') AND due_at >= ?1 AND due_at < ?2
         ORDER BY due_at, id LIMIT 1000",
    )?;
    let reminders = statement
        .query_map(params![now_ms, upcoming_end], |row| {
            Ok(ReminderLine {
                id: row.get(0)?,
                title: row.get(1)?,
                due_at: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let events = calendar::list(
        connection,
        &calendar::RangeQuery {
            from: range.today.clone(),
            to: range.upcoming_end.clone(),
            time_zone: zone.iana_name().unwrap_or("UTC").to_owned(),
        },
    )?
    .occurrences
    .into_iter()
    .map(|occurrence| EventLine {
        event_id: occurrence.event_id,
        title: occurrence.title,
        start_date: occurrence.start_date,
        start_time: occurrence.start_time,
        all_day: occurrence.all_day,
    })
    .collect();
    Ok(PersonalSection {
        saved_explore: Listed::of(saved),
        reminders: Listed::of(reminders),
        upcoming_events: Listed::of(events),
        shopping: Some(Listed::of(
            connection
                .prepare(
                    "SELECT id, name, quantity, unit FROM shopping_items
             WHERE status='needed' AND archived_at IS NULL
             ORDER BY priority IS NULL, priority, collection, sort_order, id",
                )?
                .query_map([], |row| {
                    Ok(ShoppingLine {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        quantity: row.get(2)?,
                        unit: row.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
        )),
    })
}

fn finances(connection: &Connection, range: &Range) -> Result<FinancesSection> {
    // Use the same exact totals and full-month balances as Finances, including
    // both months when a Monday–Sunday period crosses a month boundary.
    let summary = crate::finance::summary(connection, &range.week_start, &range.week_end)?;
    let spending = summary
        .totals
        .into_iter()
        .map(|total| SpendingLine {
            currency: total.currency,
            amount_minor: total.spending_minor.to_string(),
        })
        .collect();
    let mut category_name =
        connection.prepare_cached("SELECT name FROM finance_categories WHERE id=?1")?;
    let mut budgets = Vec::new();
    for budget in summary.budgets {
        let category = budget
            .category_id
            .map(|id| category_name.query_row([id], |row| row.get(0)))
            .transpose()?;
        budgets.push(BudgetLine {
            month: budget.month,
            category,
            currency: budget.currency,
            amount_minor: budget.amount_minor,
            remaining_minor: budget.remaining_minor.to_string(),
        });
    }
    let bills = connection
        .prepare(
            "SELECT id, name, next_due_date, currency, amount_minor FROM bills
         WHERE active = 1 AND archived_at IS NULL AND next_due_date < ?1
         ORDER BY next_due_date, id",
        )?
        .query_map([&range.upcoming_end], |row| {
            Ok(BillLine {
                id: row.get(0)?,
                name: row.get(1)?,
                due: row.get(2)?,
                currency: row.get(3)?,
                amount_minor: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(FinancesSection {
        available: true,
        spending,
        budgets,
        bills: Some(Listed::of(bills)),
    })
}

fn inbox(connection: &Connection, now_ms: i64) -> Result<InboxSection> {
    let mut statement = connection.prepare(
        "SELECT id, CASE WHEN privacy = 'private' THEN 'Private capture'
                    ELSE coalesce(nullif(substr(trim(raw_text), 1, 120), ''), original_url, 'File capture') END,
                privacy = 'private', captured_at, revision
         FROM inbox_items WHERE state = 'inbox' ORDER BY captured_at, id LIMIT 1000",
    )?;
    let open = statement
        .query_map([], |row| {
            let captured_at: i64 = row.get(3)?;
            Ok(CaptureLine {
                id: row.get(0)?,
                title: row.get(1)?,
                private: row.get(2)?,
                captured_at,
                forgotten: captured_at < now_ms - FORGOTTEN_DAYS * DAY_MS,
                revision: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let rediscover = recommend::weekly_review_candidates(connection, now_ms)?
        .into_iter()
        .map(|suggestion| CandidateLine {
            entity_type: suggestion.entity.entity_type.as_str().to_owned(),
            entity_id: suggestion.entity.entity_id,
            title: suggestion.title,
            why: suggestion.why,
            revision: suggestion.revision,
        })
        .collect();
    Ok(InboxSection {
        open: Listed::of(open),
        rediscover,
    })
}

fn count(connection: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<i64> {
    Ok(connection.query_row(sql, args, |row| row.get(0))?)
}

fn stats(connection: &Connection, range: &Range) -> Result<Stats> {
    let window: [&dyn rusqlite::ToSql; 2] = [&range.start_ms, &range.end_ms];
    let tasks_completed = count(
        connection,
        &format!(
            "SELECT count(*) FROM {TASK_SOURCE} WHERE {VISIBLE} AND t.status = 'completed'
             AND t.completed_at >= ?1 AND t.completed_at < ?2"
        ),
        &window,
    )?;
    let projects_worked_on = count(
        connection,
        "SELECT count(*) FROM projects p WHERE p.archived_at IS NULL AND (
             (p.last_worked_at >= ?1 AND p.last_worked_at < ?2)
             OR EXISTS (SELECT 1 FROM tasks t WHERE t.project_id = p.id AND t.archived_at IS NULL
                   AND t.status = 'completed' AND t.completed_at >= ?1 AND t.completed_at < ?2)
             OR EXISTS (SELECT 1 FROM milestones m WHERE m.project_id = p.id AND m.archived_at IS NULL
                   AND m.completed_at >= ?1 AND m.completed_at < ?2))",
        &window,
    )?;
    let milestones_reached = count(
        connection,
        "SELECT count(*) FROM milestones m JOIN projects p ON p.id = m.project_id
         WHERE m.status = 'done' AND m.archived_at IS NULL AND p.archived_at IS NULL
           AND m.completed_at >= ?1 AND m.completed_at < ?2",
        &window,
    )?;
    let (learning_sessions, learning_minutes): (i64, i64) = connection.query_row(
        "SELECT count(*), coalesce(sum(max(0, (ended_at - started_at) / 60000)), 0)
         FROM learning_sessions WHERE ended_at IS NOT NULL AND ended_at >= ?1 AND ended_at < ?2",
        window,
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let journal_entries = count(
        connection,
        "SELECT count(*) FROM journal_entries
         WHERE archived_at IS NULL AND local_date >= ?1 AND local_date <= ?2",
        &[&range.week_start, &range.week_end],
    )?;
    Ok(Stats {
        tasks_completed,
        projects_worked_on,
        milestones_reached,
        learning_sessions,
        learning_minutes,
        journal_entries,
    })
}

fn hours(minutes: i64) -> String {
    let tenths = (minutes * 10 + 30) / 60;
    format!("{}.{} h", tenths / 10, tenths % 10)
}

/// Highlight suggestions from the visible sections (never private text).
fn suggestions(week: &WeekData) -> Vec<SuggestedHighlight> {
    let mut out = Vec::new();
    if let Some(projects) = &week.projects {
        for milestone in &projects.milestones_reached {
            out.push(SuggestedHighlight {
                key: format!("milestone:{}", milestone.id),
                text: format!(
                    "Reached “{}” in {}",
                    milestone.title, milestone.project_name
                ),
            });
        }
        for project in projects.worked_on.iter().filter(|p| p.tasks_completed > 0) {
            out.push(SuggestedHighlight {
                key: format!("project:{}", project.id),
                text: format!(
                    "Made progress on {} ({} {} done)",
                    project.name,
                    project.tasks_completed,
                    if project.tasks_completed == 1 {
                        "task"
                    } else {
                        "tasks"
                    }
                ),
            });
        }
    }
    if let Some(learning) = &week.learning {
        if learning.sessions.total > 0 {
            out.push(SuggestedHighlight {
                key: "learning:week".into(),
                text: format!(
                    "{} learning {} ({})",
                    learning.sessions.total,
                    if learning.sessions.total == 1 {
                        "session"
                    } else {
                        "sessions"
                    },
                    hours(week.stats.learning_minutes)
                ),
            });
        }
        for topic in learning.topics_explored.iter().take(5) {
            out.push(SuggestedHighlight {
                key: format!("topic:{}", topic.id),
                text: format!("Studied {}", topic.title),
            });
        }
    }
    if week.responsibilities.is_some() && week.stats.tasks_completed > 0 {
        out.push(SuggestedHighlight {
            key: "tasks:week".into(),
            text: format!(
                "Completed {} {}",
                week.stats.tasks_completed,
                if week.stats.tasks_completed == 1 {
                    "task"
                } else {
                    "tasks"
                }
            ),
        });
    }
    for highlight in &mut out {
        highlight.text = crate::capture::truncate(&highlight.text, super::MAX_HIGHLIGHT_CHARS);
    }
    let mut seen = BTreeSet::new();
    out.retain(|highlight| seen.insert(highlight.key.clone()));
    out.truncate(12);
    out
}

/// Computes a week's data. `week_start` is a Monday; "today" is read in
/// `zone` from `now_ms`. Skipped sections are not included.
pub fn compute(
    connection: &Connection,
    week_start: &str,
    zone: &TimeZone,
    skipped: &[Section],
    now_ms: i64,
) -> Result<WeekData> {
    let start = time::date(week_start, "weekStart")?;
    let next = time::add_days(start, 7)?;
    let interval = time::day_range(start, next, zone)?;
    let today = local_today(zone, now_ms)?;
    let range = Range {
        start_ms: interval.start_ms,
        end_ms: interval.end_ms,
        week_start: week_start.to_owned(),
        week_end: time::format_date(time::add_days(start, 6)?),
        today: time::format_date(today),
        upcoming_end: time::format_date(time::add_days(today, UPCOMING_DAYS)?),
    };
    let on = |section: Section| !skipped.contains(&section);
    let mut week = WeekData {
        week_start: range.week_start.clone(),
        week_end: range.week_end.clone(),
        reference_date: range.today.clone(),
        stats: stats(connection, &range)?,
        responsibilities: on(Section::Responsibilities)
            .then(|| responsibilities(connection, &range))
            .transpose()?,
        projects: on(Section::Projects)
            .then(|| projects(connection, &range))
            .transpose()?,
        learning: on(Section::Learning)
            .then(|| learning(connection, &range))
            .transpose()?,
        personal: on(Section::Personal)
            .then(|| personal(connection, &range, zone, now_ms))
            .transpose()?,
        inbox: on(Section::Inbox)
            .then(|| inbox(connection, now_ms))
            .transpose()?,
        finances: on(Section::Finances)
            .then(|| finances(connection, &range))
            .transpose()?,
        suggested_highlights: Vec::new(),
    };
    week.suggested_highlights = suggestions(&week);
    Ok(week)
}

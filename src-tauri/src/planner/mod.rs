//! Daily Planner (owner: Agent F, migration `011_planner.sql`).
//!
//! - `plan`: one plan per local date with an available-time window and up
//!   to five priority tasks, guarded by a revision.
//! - `day`: the planner's read model for one local date in a zone: the plan,
//!   the unscheduled tray grouped by area, totals with an overload flag and
//!   optional suggestions, a time breakdown by area, planned versus actual,
//!   focus sessions and the end-of-day review state.
//! - `focus`: focus sessions with a single-active invariant and idempotent
//!   operations. `review`: the end-of-day review that applies only the
//!   outcomes the user chose, in one transaction.
//!
//! Planned time is read through `schedule::list` (lead contract); the planner
//! never writes `time_blocks`. Due dates are never changed here.

mod focus;
mod review;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::{civil::Date, civil::Time, tz::TimeZone};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

pub use focus::{
    change as change_focus, start as start_focus, FocusAction, FocusChange, FocusMode, FocusResult,
    FocusSession, FocusStart, FocusState,
};
pub use review::{
    history as review_history, submit as submit_review, DailyReview, ReviewCandidate, ReviewChoice,
    ReviewDecision, ReviewItem, ReviewOutcome, ReviewResult, ReviewSubmit,
};

use crate::{
    schedule::{self, BlockStatus, RangeQuery, TimeBlock},
    tasks,
    time::{self, Interval},
    AppError, ErrorCode, Result,
};

pub(crate) const MAX_REVISION: i64 = 9_007_199_254_740_991;
pub const MAX_PRIORITIES: usize = 5;
/// Default available window when a date has no saved plan: 09:00–18:00.
pub const DEFAULT_START_MINUTE: u32 = 9 * 60;
pub const DEFAULT_END_MINUTE: u32 = 18 * 60;
/// Tasks due within this many days of the planned date appear in the tray.
pub const DUE_SOON_DAYS: i64 = 3;
const MINUTE_MS: i64 = 60_000;

/// Open task id to (due date, priority).
type Deadlines = HashMap<String, (Option<String>, Option<u8>)>;

/// Visible tasks: not archived, in an active list of an active area.
pub(crate) const TASK_SOURCE: &str = "tasks t JOIN task_lists l ON l.id = t.list_id
     JOIN areas a ON a.id = l.area_id";
pub(crate) const VISIBLE: &str =
    "t.archived_at IS NULL AND l.archived_at IS NULL AND a.archived_at IS NULL";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DayQuery {
    pub date: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyPlan {
    pub date: String,
    pub available_start_minute: u32,
    pub available_end_minute: u32,
    pub notes: String,
    /// Task ids in priority order.
    pub priorities: Vec<String>,
    /// 0 when the date has no saved plan (defaults are shown).
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanUpdate {
    pub date: String,
    /// 0 creates the plan for a date that has none.
    pub expected_revision: i64,
    pub available_start_minute: u32,
    pub available_end_minute: u32,
    pub notes: String,
    pub priorities: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayReason {
    /// Planned for this date.
    Planned,
    /// Planned for an earlier date and still open (never moved silently).
    Carried,
    /// The deadline has passed.
    Overdue,
    /// Due within `DUE_SOON_DAYS`.
    DueSoon,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayTask {
    pub id: String,
    pub title: String,
    pub list_id: String,
    pub area_id: String,
    pub priority: Option<u8>,
    pub due_date: Option<String>,
    pub planned_date: Option<String>,
    pub estimate_minutes: Option<u32>,
    pub revision: i64,
    pub reason: TrayReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaGroup {
    pub area_id: String,
    pub name: String,
    pub color: Option<String>,
    pub tasks: Vec<TrayTask>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    /// Real length of the local day (1380, 1440 or 1500 minutes).
    pub day_minutes: i64,
    /// Real length of the available window on this date.
    pub available_minutes: i64,
    /// Non-skipped block time on this date.
    pub planned_minutes: i64,
    /// Estimates of tray tasks planned for this date (not yet in a block).
    pub unscheduled_minutes: i64,
    /// Tray tasks planned for this date without an estimate.
    pub unestimated_tasks: u32,
    pub committed_minutes: i64,
    /// Available minus committed; negative when overloaded.
    pub free_minutes: i64,
    pub overloaded: bool,
    /// Focus session time plus done blocks without a focus session.
    pub actual_minutes: i64,
}

/// A suggestion of work to move when the day is overloaded. Only a
/// suggestion: nothing moves unless the user acts on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub task_id: String,
    /// Set when the suggested work is a planned block (move the block).
    pub block_id: Option<String>,
    pub title: String,
    pub minutes: i64,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaTime {
    /// `None` collects blocks without an area.
    pub area_id: Option<String>,
    pub name: String,
    pub color: Option<String>,
    pub planned_minutes: i64,
    pub actual_minutes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusDay {
    /// The running or paused session, whatever date it started on.
    pub active: Option<FocusSession>,
    /// Sessions started on this date, newest first.
    pub sessions: Vec<FocusSession>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedTask {
    pub id: String,
    pub title: String,
    pub area_id: String,
    pub completed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDay {
    /// Open work planned for this date that needs an explicit choice.
    pub unfinished: Vec<ReviewCandidate>,
    pub completed: Vec<CompletedTask>,
    /// Saved reviews of this date, newest first (history is kept).
    pub reviews: Vec<DailyReview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayOverview {
    pub date: String,
    pub time_zone: String,
    pub plan: DailyPlan,
    pub tray: Vec<AreaGroup>,
    pub totals: Totals,
    pub suggestions: Vec<Suggestion>,
    pub breakdown: Vec<AreaTime>,
    pub focus: FocusDay,
    pub review: ReviewDay,
}

/// A validated local date and zone with the day's instant range.
pub(crate) struct Day {
    pub date: Date,
    pub text: String,
    pub zone: TimeZone,
    pub zone_name: String,
    pub range: Interval,
}

pub(crate) fn day(date: &str, zone_name: &str) -> Result<Day> {
    let date = time::date(date, "date")?;
    let zone = time::zone(zone_name, "timeZone")?;
    let range = time::day_range(date, time::add_days(date, 1)?, &zone)?;
    Ok(Day {
        date,
        text: time::format_date(date),
        zone,
        zone_name: zone_name.to_owned(),
        range,
    })
}

/// Instant of a wall-clock minute (0..=1440) of a local date.
pub(crate) fn minute_instant(day: &Day, minute: u32) -> Result<i64> {
    if minute >= 1440 {
        return time::start_of_day(time::add_days(day.date, 1)?, &day.zone);
    }
    let hour = i8::try_from(minute / 60).map_err(|_| AppError::validation("minute"))?;
    let rest = i8::try_from(minute % 60).map_err(|_| AppError::validation("minute"))?;
    let wall = Time::new(hour, rest, 0, 0).map_err(|_| AppError::validation("minute"))?;
    time::to_instant(day.date, wall, &day.zone)
}

/// Minutes of `[start, end)` that fall inside `range`.
pub(crate) fn clipped_minutes(start_ms: i64, end_ms: i64, range: Interval) -> i64 {
    let start = start_ms.max(range.start_ms);
    let end = end_ms.min(range.end_ms);
    ((end - start).max(0)) / MINUTE_MS
}

fn window(start: u32, end: u32) -> Result<(u32, u32)> {
    if start >= 1440 {
        return Err(AppError::validation("availableStartMinute"));
    }
    if end > 1440 || end <= start {
        return Err(AppError::validation("availableEndMinute"));
    }
    Ok((start, end))
}

fn plan_notes(value: &str) -> Result<String> {
    if value.chars().count() > 10_000 {
        return Err(AppError::validation("notes"));
    }
    Ok(value.to_owned())
}

pub fn plan(connection: &Connection, date: &str) -> Result<DailyPlan> {
    let date = time::format_date(time::date(date, "date")?);
    let stored = connection
        .query_row(
            "SELECT available_start_minute, available_end_minute, notes, revision
             FROM daily_plans WHERE local_date = ?1",
            [&date],
            |row| {
                Ok((
                    row.get::<_, u32>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((start, end, notes, revision)) = stored else {
        return Ok(DailyPlan {
            date,
            available_start_minute: DEFAULT_START_MINUTE,
            available_end_minute: DEFAULT_END_MINUTE,
            notes: String::new(),
            priorities: Vec::new(),
            revision: 0,
        });
    };
    let mut statement = connection.prepare_cached(
        "SELECT task_id FROM daily_plan_priorities WHERE local_date = ?1 ORDER BY position",
    )?;
    let priorities = statement
        .query_map([&date], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(DailyPlan {
        date,
        available_start_minute: start,
        available_end_minute: end,
        notes,
        priorities,
        revision,
    })
}

/// Saves the plan of a date. Priorities must be distinct, visible tasks.
/// Returns the plan and whether anything changed.
pub fn save_plan(
    connection: &mut Connection,
    update: PlanUpdate,
    now_ms: i64,
) -> Result<(DailyPlan, bool)> {
    let date = time::format_date(time::date(&update.date, "date")?);
    let (start, end) = window(update.available_start_minute, update.available_end_minute)?;
    let notes = plan_notes(&update.notes)?;
    if update.priorities.len() > MAX_PRIORITIES {
        return Err(AppError::validation("priorities"));
    }
    let mut seen = HashSet::new();
    for id in &update.priorities {
        tasks::uuid(id, "priorities")?;
        if !seen.insert(id.as_str()) {
            return Err(AppError::validation("priorities"));
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = plan(&transaction, &date)?;
    if current.revision != update.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let unchanged = current.revision > 0
        && current.available_start_minute == start
        && current.available_end_minute == end
        && current.notes == notes
        && current.priorities == update.priorities;
    if unchanged {
        transaction.commit()?;
        return Ok((current, false));
    }
    // A priority already on the plan may stay after its task was completed;
    // a new one must be an open, visible task.
    for id in update
        .priorities
        .iter()
        .filter(|id| !current.priorities.contains(id))
    {
        let open: bool = transaction.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM {TASK_SOURCE}
                 WHERE t.id = ?1 AND t.status = 'open' AND {VISIBLE})"
            ),
            [id],
            |row| row.get(0),
        )?;
        if !open {
            return Err(AppError::validation("priorities"));
        }
    }
    transaction.execute(
        "INSERT INTO daily_plans (local_date, available_start_minute, available_end_minute, notes,
             created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)
         ON CONFLICT (local_date) DO UPDATE SET available_start_minute = excluded.available_start_minute,
             available_end_minute = excluded.available_end_minute, notes = excluded.notes,
             updated_at = excluded.updated_at, revision = revision + 1",
        params![date, start, end, notes, now_ms],
    )?;
    transaction.execute(
        "DELETE FROM daily_plan_priorities WHERE local_date = ?1",
        [&date],
    )?;
    for (position, id) in update.priorities.iter().enumerate() {
        transaction.execute(
            "INSERT INTO daily_plan_priorities (local_date, task_id, position) VALUES (?1, ?2, ?3)",
            params![date, id, position as i64],
        )?;
    }
    let saved = plan(&transaction, &date)?;
    transaction.commit()?;
    Ok((saved, true))
}

struct AreaInfo {
    name: String,
    color: Option<String>,
    sort_order: i64,
}

fn areas(connection: &Connection) -> Result<HashMap<String, AreaInfo>> {
    let mut statement = connection.prepare_cached(
        "SELECT id, name, color, sort_order FROM areas WHERE archived_at IS NULL",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            AreaInfo {
                name: row.get(1)?,
                color: row.get(2)?,
                sort_order: row.get(3)?,
            },
        ))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (id, info) = row?;
        map.insert(id, info);
    }
    Ok(map)
}

/// Area of each task id (visible or not), for attributing time.
fn task_areas(connection: &Connection, ids: &[&str]) -> Result<HashMap<String, String>> {
    let mut map = HashMap::new();
    let mut statement = connection.prepare_cached(
        "SELECT l.area_id FROM tasks t JOIN task_lists l ON l.id = t.list_id WHERE t.id = ?1",
    )?;
    for id in ids {
        if map.contains_key(*id) {
            continue;
        }
        if let Some(area) = statement
            .query_row([id], |row| row.get::<_, String>(0))
            .optional()?
        {
            map.insert((*id).to_owned(), area);
        }
    }
    Ok(map)
}

fn tray(connection: &Connection, day: &Day, blocks: &[TimeBlock]) -> Result<Vec<TrayTask>> {
    let scheduled: HashSet<&str> = blocks
        .iter()
        .filter(|block| block.status != BlockStatus::Skipped)
        .filter_map(|block| block.task_id.as_deref())
        .collect();
    let soon = time::format_date(time::add_days(day.date, DUE_SOON_DAYS)?);
    let mut statement = connection.prepare_cached(&format!(
        "SELECT t.id, t.title, t.list_id, l.area_id, t.priority, t.due_date, t.planned_date,
                t.estimate_minutes, t.revision
         FROM {TASK_SOURCE}
         WHERE {VISIBLE} AND t.status = 'open' AND t.someday = 0
           AND (t.planned_date <= ?1
                OR (t.due_date IS NOT NULL AND t.due_date <= ?2
                    AND (t.planned_date IS NULL OR t.planned_date <= ?1)))
         ORDER BY coalesce(t.priority, 9), coalesce(t.due_date, '9999-12-31'), t.sort_order,
                  t.created_at, t.id"
    ))?;
    let rows = statement.query_map(params![day.text, soon], |row| {
        Ok(TrayTask {
            id: row.get(0)?,
            title: row.get(1)?,
            list_id: row.get(2)?,
            area_id: row.get(3)?,
            priority: row.get(4)?,
            due_date: row.get(5)?,
            planned_date: row.get(6)?,
            estimate_minutes: row.get(7)?,
            revision: row.get(8)?,
            reason: TrayReason::Planned,
        })
    })?;
    let mut tasks = Vec::new();
    for row in rows {
        let mut task = row?;
        if scheduled.contains(task.id.as_str()) {
            continue;
        }
        task.reason = reason(&task, &day.text);
        tasks.push(task);
    }
    Ok(tasks)
}

fn reason(task: &TrayTask, date: &str) -> TrayReason {
    match (task.due_date.as_deref(), task.planned_date.as_deref()) {
        (Some(due), _) if due < date => TrayReason::Overdue,
        (_, Some(planned)) if planned == date => TrayReason::Planned,
        (_, Some(planned)) if planned < date => TrayReason::Carried,
        _ => TrayReason::DueSoon,
    }
}

fn group(tasks: Vec<TrayTask>, areas: &HashMap<String, AreaInfo>) -> Vec<AreaGroup> {
    let mut groups: BTreeMap<(i64, String, String), Vec<TrayTask>> = BTreeMap::new();
    for task in tasks {
        let (order, name) = areas
            .get(&task.area_id)
            .map(|area| (area.sort_order, area.name.clone()))
            .unwrap_or((i64::MAX, String::new()));
        groups
            .entry((order, name, task.area_id.clone()))
            .or_default()
            .push(task);
    }
    groups
        .into_iter()
        .map(|((_, name, area_id), tasks)| AreaGroup {
            color: areas.get(&area_id).and_then(|area| area.color.clone()),
            area_id,
            name,
            tasks,
        })
        .collect()
}

/// Work that could move when `excess` minutes are over the available time:
/// planned work without a deadline first, then the latest deadline, then the
/// lowest priority. Work due on or before this date is never suggested.
fn suggestions(
    excess: i64,
    day: &Day,
    tray: &[TrayTask],
    blocks: &[TimeBlock],
    due: &Deadlines,
) -> Vec<Suggestion> {
    if excess <= 0 {
        return Vec::new();
    }
    let movable =
        |due_date: &Option<String>| due_date.as_deref().is_none_or(|d| d > day.text.as_str());
    let mut candidates: Vec<(Suggestion, Option<u8>)> = Vec::new();
    for task in tray {
        if task.reason == TrayReason::Planned && movable(&task.due_date) {
            if let Some(minutes) = task.estimate_minutes {
                candidates.push((
                    Suggestion {
                        task_id: task.id.clone(),
                        block_id: None,
                        title: task.title.clone(),
                        minutes: i64::from(minutes),
                        due_date: task.due_date.clone(),
                    },
                    task.priority,
                ));
            }
        }
    }
    for block in blocks {
        let Some(task_id) = &block.task_id else {
            continue;
        };
        if block.status != BlockStatus::Planned || block.local_date != day.text {
            continue;
        }
        let Some((due_date, priority)) = due.get(task_id) else {
            continue;
        };
        if movable(due_date) {
            candidates.push((
                Suggestion {
                    task_id: task_id.clone(),
                    block_id: Some(block.id.clone()),
                    title: block.title.clone(),
                    minutes: clipped_minutes(block.start_ms, block.end_ms, day.range),
                    due_date: due_date.clone(),
                },
                *priority,
            ));
        }
    }
    candidates.sort_by(|(a, pa), (b, pb)| {
        let due_a = a.due_date.as_deref().unwrap_or("9999-99-99");
        let due_b = b.due_date.as_deref().unwrap_or("9999-99-99");
        due_b
            .cmp(due_a)
            .then(pb.unwrap_or(9).cmp(&pa.unwrap_or(9)))
            .then(b.minutes.cmp(&a.minutes))
            .then(a.task_id.cmp(&b.task_id))
    });
    let mut covered = 0;
    let mut picked = Vec::new();
    for (suggestion, _) in candidates {
        if covered >= excess {
            break;
        }
        covered += suggestion.minutes;
        picked.push(suggestion);
    }
    picked
}

/// Open tasks' deadline and priority, for overload suggestions.
fn task_deadlines(connection: &Connection, ids: &[&str]) -> Result<Deadlines> {
    let mut map = HashMap::new();
    let mut statement = connection.prepare_cached(&format!(
        "SELECT t.due_date, t.priority FROM {TASK_SOURCE}
         WHERE t.id = ?1 AND t.status = 'open' AND {VISIBLE}"
    ))?;
    for id in ids {
        if let Some(row) = statement
            .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?
        {
            map.insert((*id).to_owned(), row);
        }
    }
    Ok(map)
}

/// The planner's read model for one local date.
pub fn overview(connection: &Connection, query: &DayQuery, now_ms: i64) -> Result<DayOverview> {
    let day = day(&query.date, &query.time_zone)?;
    let plan = plan(connection, &day.text)?;
    let blocks = schedule::list(
        connection,
        &RangeQuery {
            from: day.text.clone(),
            to: time::format_date(time::add_days(day.date, 1)?),
            time_zone: day.zone_name.clone(),
        },
    )?;
    let areas = areas(connection)?;
    let tray_tasks = tray(connection, &day, &blocks)?;

    let window_start = minute_instant(&day, plan.available_start_minute)?;
    let window_end = minute_instant(&day, plan.available_end_minute)?;
    let available_minutes = ((window_end - window_start).max(0)) / MINUTE_MS;
    let active_blocks: Vec<&TimeBlock> = blocks
        .iter()
        .filter(|block| block.status != BlockStatus::Skipped)
        .collect();
    let planned_minutes: i64 = active_blocks
        .iter()
        .map(|block| clipped_minutes(block.start_ms, block.end_ms, day.range))
        .sum();
    let planned_today = tray_tasks
        .iter()
        .filter(|task| task.reason == TrayReason::Planned);
    let unscheduled_minutes: i64 = planned_today
        .clone()
        .filter_map(|task| task.estimate_minutes.map(i64::from))
        .sum();
    let unestimated_tasks = planned_today
        .filter(|task| task.estimate_minutes.is_none())
        .count() as u32;
    let committed_minutes = planned_minutes + unscheduled_minutes;

    let focus = focus::for_day(connection, &day, now_ms)?;
    let block_ids_with_focus: HashSet<&str> = focus
        .sessions
        .iter()
        .filter_map(|session| session.block_id.as_deref())
        .collect();

    // Time breakdown by area (planned blocks, actual focus and done blocks).
    let mut linked: Vec<&str> = blocks
        .iter()
        .filter_map(|block| block.task_id.as_deref())
        .collect();
    linked.extend(
        focus
            .sessions
            .iter()
            .filter_map(|session| session.task_id.as_deref()),
    );
    let areas_of_tasks = task_areas(connection, &linked)?;
    let block_area = |block: &TimeBlock| -> Option<String> {
        block.area_id.clone().or_else(|| {
            block
                .task_id
                .as_ref()
                .and_then(|id| areas_of_tasks.get(id).cloned())
        })
    };
    let mut times: HashMap<Option<String>, (i64, i64)> = HashMap::new();
    for block in &active_blocks {
        let minutes = clipped_minutes(block.start_ms, block.end_ms, day.range);
        let entry = times.entry(block_area(block)).or_default();
        entry.0 += minutes;
        if block.status == BlockStatus::Done && !block_ids_with_focus.contains(block.id.as_str()) {
            entry.1 += minutes;
        }
    }
    let blocks_by_id: HashMap<&str, &TimeBlock> = blocks
        .iter()
        .map(|block| (block.id.as_str(), block))
        .collect();
    for session in focus
        .sessions
        .iter()
        .filter(|s| s.mode.is_work() && s.state != FocusState::Skipped)
    {
        let area = session
            .task_id
            .as_ref()
            .and_then(|id| areas_of_tasks.get(id).cloned())
            .or_else(|| {
                session
                    .block_id
                    .as_deref()
                    .and_then(|id| blocks_by_id.get(id))
                    .and_then(|block| block_area(block))
            });
        times.entry(area).or_default().1 += session.actual_minutes;
    }
    let actual_minutes = times.values().map(|(_, actual)| actual).sum();
    let mut breakdown: Vec<(i64, AreaTime)> = times
        .into_iter()
        .filter(|(_, (planned, actual))| *planned > 0 || *actual > 0)
        .map(|(area_id, (planned, actual))| {
            let info = area_id.as_ref().and_then(|id| areas.get(id));
            (
                info.map_or(i64::MAX, |area| area.sort_order),
                AreaTime {
                    name: info.map_or_else(|| "Other".to_owned(), |area| area.name.clone()),
                    color: info.and_then(|area| area.color.clone()),
                    area_id,
                    planned_minutes: planned,
                    actual_minutes: actual,
                },
            )
        })
        .collect();
    breakdown.sort_by(|(a, x), (b, y)| a.cmp(b).then(x.name.cmp(&y.name)));
    let breakdown = breakdown.into_iter().map(|(_, area)| area).collect();

    let excess = committed_minutes - available_minutes;
    let deadlines = task_deadlines(connection, &linked)?;
    let suggestions = suggestions(excess, &day, &tray_tasks, &blocks, &deadlines);
    let review = review::for_day(connection, &day, &blocks)?;
    Ok(DayOverview {
        date: day.text.clone(),
        time_zone: day.zone_name.clone(),
        plan,
        tray: group(tray_tasks, &areas),
        totals: Totals {
            day_minutes: (day.range.end_ms - day.range.start_ms) / MINUTE_MS,
            available_minutes,
            planned_minutes,
            unscheduled_minutes,
            unestimated_tasks,
            committed_minutes,
            free_minutes: available_minutes - committed_minutes,
            overloaded: excess > 0,
            actual_minutes,
        },
        suggestions,
        breakdown,
        focus,
        review,
    })
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT local_date, available_start_minute, available_end_minute, notes, created_at,
                updated_at, revision FROM daily_plans LIMIT 0",
    )?;
    connection
        .prepare("SELECT local_date, task_id, position FROM daily_plan_priorities LIMIT 0")?;
    connection.prepare(
        "SELECT id, local_date, time_zone, reflection, planned_minutes, actual_minutes, created_at
         FROM daily_reviews LIMIT 0",
    )?;
    connection.prepare(
        "SELECT review_id, position, task_id, task_title, outcome, rolled_to, previous_planned_date
         FROM daily_review_items LIMIT 0",
    )?;
    connection.prepare(&format!(
        "SELECT {} FROM focus_sessions LIMIT 0",
        focus::COLUMNS
    ))?;
    connection.prepare(
        "SELECT operation_id, session_id, action, occurred_at FROM focus_session_events LIMIT 0",
    )?;
    let index: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema
         WHERE type = 'index' AND name = 'focus_sessions_one_active')",
        [],
        |row| row.get(0),
    )?;
    if !index {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

//! Extras for the Planner's end-of-day review (`DailyReviewExtras`): tasks
//! completed today, focus time planned versus actual, and whether a journal
//! entry exists for the day (a count only, never its text).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::week::TaskLine;
use crate::{
    planner::{TASK_SOURCE, VISIBLE},
    time, Result,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DailyQuery {
    pub date: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSummary {
    /// Finished work sessions (deep work and pomodoro) on the date.
    pub sessions: i64,
    pub planned_minutes: i64,
    /// Running time, pauses excluded.
    pub actual_minutes: i64,
    /// A work session is still running or paused.
    pub in_progress: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyExtras {
    pub date: String,
    pub completed: Vec<TaskLine>,
    pub focus: FocusSummary,
    pub journal_entries: i64,
}

pub fn daily_extras(connection: &Connection, query: &DailyQuery) -> Result<DailyExtras> {
    let zone = time::zone(&query.time_zone, "timeZone")?;
    let date = time::date(&query.date, "date")?;
    let range = time::day_range(date, time::add_days(date, 1)?, &zone)?;
    let mut statement = connection.prepare(&format!(
        "SELECT t.id, t.title, t.due_date, t.planned_date, t.completed_at, p.name, a.name, t.revision
         FROM {TASK_SOURCE} LEFT JOIN projects p ON p.id = t.project_id
         WHERE {VISIBLE} AND t.status = 'completed' AND t.completed_at >= ?1 AND t.completed_at < ?2
         ORDER BY t.completed_at, t.id LIMIT 200"
    ))?;
    let completed = statement
        .query_map([range.start_ms, range.end_ms], |row| {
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
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let focus = connection.query_row(
        "SELECT
             coalesce(sum(state IN ('completed', 'skipped')), 0),
             coalesce(sum(CASE WHEN state IN ('completed', 'skipped') THEN planned_minutes END), 0),
             coalesce(sum(CASE WHEN state IN ('completed', 'skipped')
                 THEN max(0, (ended_at - started_at - paused_ms) / 60000) END), 0),
             coalesce(max(state IN ('running', 'paused')), 0)
         FROM focus_sessions WHERE local_date = ?1 AND mode IN ('deep_work', 'pomodoro')",
        [&query.date],
        |row| {
            Ok(FocusSummary {
                sessions: row.get(0)?,
                planned_minutes: row.get(1)?,
                actual_minutes: row.get(2)?,
                in_progress: row.get(3)?,
            })
        },
    )?;
    let journal_entries = connection.query_row(
        "SELECT count(*) FROM journal_entries WHERE archived_at IS NULL AND local_date = ?1",
        [&query.date],
        |row| row.get(0),
    )?;
    Ok(DailyExtras {
        date: query.date.clone(),
        completed,
        focus,
        journal_entries,
    })
}

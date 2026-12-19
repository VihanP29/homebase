//! An optional activity summary of one local day, which the user may insert
//! into an entry's body. Read-only SQL over `activity_events`: hidden events
//! are left out, titles are resolved at read time, and private entities
//! (journal entries, private notes and every Inbox capture) show only a
//! generic title. Nothing is stored until the user saves the entry.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{time, Result};

/// Upper bound of events read for one day.
pub const MAX_DAY_EVENTS: i64 = 200;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DayActivityQuery {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// IANA zone the day is interpreted in.
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityLine {
    pub event_type: String,
    pub occurred_at: i64,
    /// Local wall time `HH:MM`.
    pub time: String,
    /// "Completed task: Draft the report", "Wrote a journal entry", …
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayActivity {
    pub date: String,
    /// Oldest first.
    pub lines: Vec<ActivityLine>,
    /// The same lines as a Markdown list, ready to insert (empty when none).
    pub markdown: String,
}

/// The phrase for an event and whether it names its entity.
fn phrase(event_type: &str) -> (&'static str, bool) {
    match event_type {
        "task.completed" => ("Completed task", true),
        "task.reopened" => ("Reopened task", true),
        "inbox.converted" => ("Sorted an Inbox capture", false),
        "focus_session.completed" => ("Finished a focus session", false),
        "daily_review.completed" => ("Completed the end-of-day review", false),
        "project.created" => ("Started project", true),
        "project.status_changed" => ("Changed the status of project", true),
        "project.archived" => ("Archived project", true),
        "project.restored" => ("Restored project", true),
        "project.milestone_completed" => ("Reached milestone", true),
        "project.milestone_reopened" => ("Reopened milestone", true),
        "project.decision_recorded" => ("Recorded decision", true),
        "explore.experienced" => ("Experienced", true),
        "explore.converted" => ("Turned an Explore idea into action", true),
        "learning.session_completed" => ("Learning session", true),
        "learning.topic_completed" => ("Completed learning topic", true),
        "journal.entry_created" => ("Wrote a journal entry", false),
        "weekly_reset.completed" => ("Completed the Weekly Reset", false),
        "goal.reached" => ("Reached goal", true),
        _ => ("Activity", false),
    }
}

/// The current title of an event's entity, or `None` when it no longer exists.
/// Private entities never return their text.
fn entity_title(connection: &Connection, entity_type: &str, id: &str) -> Result<Option<String>> {
    let sql = match entity_type {
        "task" => "SELECT title FROM tasks WHERE id = ?1",
        "project" => "SELECT name FROM projects WHERE id = ?1",
        "milestone" => "SELECT title FROM milestones WHERE id = ?1",
        "project_decision" => "SELECT title FROM project_decisions WHERE id = ?1",
        "explore_item" => "SELECT title FROM explore_items WHERE id = ?1",
        "learning_topic" => "SELECT title FROM learning_topics WHERE id = ?1",
        "learning_session" => {
            "SELECT t.title FROM learning_sessions s JOIN learning_topics t ON t.id = s.topic_id
             WHERE s.id = ?1"
        }
        "goal" => "SELECT title FROM goals WHERE id = ?1",
        "habit" => "SELECT name FROM habits WHERE id = ?1",
        "note" => {
            "SELECT CASE WHEN privacy = 'private' THEN 'Private note'
                         ELSE coalesce(title, 'Untitled note') END FROM notes WHERE id = ?1"
        }
        _ => return Ok(None),
    };
    Ok(connection
        .query_row(sql, [id], |row| row.get(0))
        .optional()?)
}

pub fn day_activity(connection: &Connection, query: &DayActivityQuery) -> Result<DayActivity> {
    let date = time::date(&query.date, "date")?;
    let zone = time::zone(&query.time_zone, "timeZone")?;
    let range = time::day_range(date, time::add_days(date, 1)?, &zone)?;
    let mut statement = connection.prepare(
        "SELECT event_type, occurred_at, entity_type, entity_id FROM activity_events
         WHERE occurred_at >= ?1 AND occurred_at < ?2 AND hidden_at IS NULL
         ORDER BY occurred_at, id LIMIT ?3",
    )?;
    let rows = statement
        .query_map(
            params![range.start_ms, range.end_ms, MAX_DAY_EVENTS],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut lines = Vec::with_capacity(rows.len());
    for (event_type, occurred_at, entity_type, entity_id) in rows {
        let (label, named) = phrase(&event_type);
        let text = if named {
            match entity_title(connection, &entity_type, &entity_id)? {
                Some(title) => format!("{label}: {}", title.trim()),
                None => format!("{label}: Deleted item"),
            }
        } else {
            label.to_owned()
        };
        let (_, local) = time::to_local(occurred_at, &zone)?;
        lines.push(ActivityLine {
            event_type,
            occurred_at,
            time: time::format_time(local),
            text,
        });
    }
    let markdown = if lines.is_empty() {
        String::new()
    } else {
        let mut out = format!("### Activity on {}\n", query.date);
        for line in &lines {
            out.push_str(&format!("- {} {}\n", line.time, line.text));
        }
        out
    };
    Ok(DayActivity {
        date: query.date.clone(),
        lines,
        markdown,
    })
}

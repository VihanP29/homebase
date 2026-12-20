//! Personal activity timeline (M5 Agent P, PROJECT_BRIEF §18).
//!
//! The timeline reads `activity_events` (002, 004) and the manual entries of
//! `024_timeline.sql`. It never copies module data: titles, projects, topics
//! and areas are resolved at read time by plain read-only SQL on the owning
//! modules' tables. Private entities only ever show a generic title, so no
//! user text of a private note, capture, journal entry or review reaches the
//! timeline, its widget or its exports.
//!
//! - [`policy`]: per-kind recording policy (on by default, always under the
//!   global Record activity setting). `activity::insert` consults it.
//! - [`query`]: range queries grouped by local day, filters, search, heatmap.
//! - [`entries`]: manual timeline entries (create, edit, delete).
//! - [`events`]: hide, unhide and delete recorded events.
//! - [`export`]: JSON or CSV text of a range, redacted, after confirmation.

pub mod entries;
pub mod events;
pub mod export;
pub mod policy;
pub mod query;
#[cfg(test)]
mod tests;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::{AppError, ErrorCode, Result};

pub use entries::{
    create_entry, delete_entry, edit_entry, get_entry, EntryDelete, EntryEdit, EntryResult,
    NewEntry,
};
pub use events::{delete_event, set_event_hidden, EventDelete, EventHidden};
pub use export::{export, ExportFormat, ExportRequest, ExportResult};
pub use policy::{read_policy, records, update_policy, KindPolicy, PolicyUpdate, TimelineSettings};
pub use query::{heatmap, timeline, HeatmapQuery, HeatmapView, TimelineQuery, TimelineView};

/// The widest range a query, heatmap or export may span (inclusive days).
pub const MAX_RANGE_DAYS: i64 = 3_660;
/// The most items one query returns; `truncated` tells the UI there is more.
pub const MAX_ITEMS: usize = 1_000;
pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_NOTE_CHARS: usize = 5_000;
pub const MAX_SEARCH_CHARS: usize = 200;
/// Event type of a manual entry in query results and exports (never stored
/// in `activity_events`).
pub const MANUAL_TYPE: &str = "timeline.manual";

/// Timeline kind groups (the tabs and the kind filter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Tasks,
    Projects,
    Learning,
    Resources,
    Explore,
    Journal,
    Planner,
    Reviews,
    Goals,
    Inbox,
    Manual,
    Other,
}

impl Group {
    pub const ALL: &'static [Group] = &[
        Group::Tasks,
        Group::Projects,
        Group::Learning,
        Group::Resources,
        Group::Explore,
        Group::Journal,
        Group::Planner,
        Group::Reviews,
        Group::Goals,
        Group::Inbox,
        Group::Manual,
        Group::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Group::Tasks => "tasks",
            Group::Projects => "projects",
            Group::Learning => "learning",
            Group::Resources => "resources",
            Group::Explore => "explore",
            Group::Journal => "journal",
            Group::Planner => "planner",
            Group::Reviews => "reviews",
            Group::Goals => "goals",
            Group::Inbox => "inbox",
            Group::Manual => "manual",
            Group::Other => "other",
        }
    }
}

/// A recordable event kind: its stored `event_type`, group and display label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    pub event_type: &'static str,
    pub group: Group,
    /// What happened, e.g. "Completed task".
    pub label: &'static str,
}

const fn kind(event_type: &'static str, group: Group, label: &'static str) -> Kind {
    Kind {
        event_type,
        group,
        label,
    }
}

/// Every event type `activity::record` writes, plus the M5 kinds the journal,
/// weekly reset and goals modules append. New kinds are appended here with
/// their activity kind so the Settings card can offer a recording toggle.
pub const KINDS: &[Kind] = &[
    kind("task.completed", Group::Tasks, "Completed task"),
    kind("task.reopened", Group::Tasks, "Reopened task"),
    kind("project.created", Group::Projects, "Created project"),
    kind(
        "project.status_changed",
        Group::Projects,
        "Changed project status",
    ),
    kind("project.archived", Group::Projects, "Archived project"),
    kind("project.restored", Group::Projects, "Restored project"),
    kind(
        "project.milestone_completed",
        Group::Projects,
        "Reached milestone",
    ),
    kind(
        "project.milestone_reopened",
        Group::Projects,
        "Reopened milestone",
    ),
    kind(
        "project.decision_recorded",
        Group::Projects,
        "Recorded decision",
    ),
    kind(
        "learning.session_completed",
        Group::Learning,
        "Learning session",
    ),
    kind(
        "learning.topic_completed",
        Group::Learning,
        "Completed topic",
    ),
    kind("resource.saved", Group::Resources, "Saved resource"),
    kind("resource.consumed", Group::Resources, "Finished resource"),
    kind("explore.experienced", Group::Explore, "Experienced"),
    kind("explore.converted", Group::Explore, "Turned into a plan"),
    kind("journal.entry_created", Group::Journal, "Wrote in journal"),
    kind("focus_session.completed", Group::Planner, "Focus session"),
    kind(
        "daily_review.completed",
        Group::Reviews,
        "End-of-day review",
    ),
    kind("weekly_reset.completed", Group::Reviews, "Weekly Reset"),
    kind("goal.reached", Group::Goals, "Reached goal"),
    kind(
        "finance.savings_reached",
        Group::Goals,
        "Reached savings goal",
    ),
    kind("shopping.purchased", Group::Other, "Purchased item"),
    kind("inbox.converted", Group::Inbox, "Sorted capture"),
];

pub fn kind_of(event_type: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.event_type == event_type)
}

/// Group of a stored event type; unknown (future) types are `Other`.
pub fn group_of(event_type: &str) -> Group {
    if event_type == MANUAL_TYPE {
        return Group::Manual;
    }
    kind_of(event_type).map_or(Group::Other, |kind| kind.group)
}

pub fn label_of(event_type: &str) -> &'static str {
    if event_type == MANUAL_TYPE {
        return "Manual entry";
    }
    kind_of(event_type).map_or("Activity", |kind| kind.label)
}

/// Privacy of a manual entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Privacy {
    Private,
    Standard,
}

impl Privacy {
    pub fn as_str(self) -> &'static str {
        match self {
            Privacy::Private => "private",
            Privacy::Standard => "standard",
        }
    }

    pub(crate) fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "private" => Ok(Privacy::Private),
            "standard" => Ok(Privacy::Standard),
            _ => Err(rusqlite::Error::InvalidColumnType(
                0,
                "privacy".into(),
                rusqlite::types::Type::Text,
            )),
        }
    }
}

/// A manual timeline entry as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub local_date: String,
    pub local_time: Option<String>,
    pub title: String,
    pub note: String,
    pub area_id: Option<String>,
    pub privacy: Privacy,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

/// Checks the schema `024_timeline.sql` introduced (from version 24 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, revision, updated_at FROM timeline_policy LIMIT 0",
        "SELECT event_type, recording, updated_at FROM timeline_kind_policy LIMIT 0",
        "SELECT id, local_date, local_time, title, note, area_id, privacy, created_at,
                updated_at, revision FROM timeline_entries LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let singleton: i64 =
        connection.query_row("SELECT count(*) FROM timeline_policy", [], |row| row.get(0))?;
    if singleton != 1 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

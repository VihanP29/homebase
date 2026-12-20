//! Weekly Reset (M5 Agent Q, PROJECT_BRIEF §17). One review per week
//! (`weekly_reviews.week_start` is that Monday in the user's time zone).
//!
//! - A draft shows live section data computed from every module
//!   ([`week::compute`]); nothing is stored until the user acts.
//! - Completing freezes `snapshot_json`: the dated summary, the chosen
//!   priorities and highlights. Later changes to tasks, projects or any other
//!   module never rewrite it (migration 025 rejects edits to a completed
//!   review).
//! - The reflection is private. It is never put in the snapshot unless the
//!   user explicitly includes it, and never in activity metadata, search or
//!   widgets. It can be saved as a private `weekly` journal entry.
//! - Skipped sections are omitted from the live data and from the snapshot.
//!   Older snapshots remain readable without retroactively adding financial data.

pub mod daily;
#[cfg(test)]
mod tests;
pub mod week;
mod write;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::{time, AppError, ErrorCode, Result};

pub use daily::{daily_extras, DailyExtras, DailyQuery, FocusSummary};
pub use week::{Stats, WeekData};
pub use write::{
    archive_capture, archive_explore_item, complete, edit, reschedule_task, save_to_journal,
    set_priority_done, start, update_settings, ArchiveTarget, CompleteReview, HighlightInput,
    JournalSave, PriorityDone, PriorityInput, RescheduleTask, ReviewEdit, SettingsUpdate,
    StartResult, StartReview,
};

pub const MAX_PRIORITIES: usize = 10;
pub const MAX_HIGHLIGHTS: usize = 10;
pub const MAX_REFLECTION_CHARS: usize = 20_000;
pub const MAX_NOTE_CHARS: usize = 500;
pub const MAX_HIGHLIGHT_CHARS: usize = 200;
pub const MAX_SNAPSHOT_BYTES: usize = 1_000_000;
/// How far back a missed week can still be reviewed.
pub const MAX_WEEKS_BACK: i64 = 52;
pub const SNAPSHOT_VERSION: u32 = 1;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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

text_enum!(Section {
    Responsibilities => "responsibilities",
    Projects => "projects",
    Learning => "learning",
    Personal => "personal",
    Inbox => "inbox",
    Finances => "finances",
});

text_enum!(TargetType {
    Task => "task",
    Project => "project",
    LearningTopic => "learning_topic",
    Goal => "goal",
});

text_enum!(ReviewState {
    Draft => "draft",
    Completed => "completed",
});

/// A priority for the coming week. `title` is the snapshot taken when it was
/// chosen; `target_done` and `target_missing` are read live.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Priority {
    pub id: String,
    pub target_type: TargetType,
    /// Null once the target is permanently deleted (the title remains).
    pub target_id: Option<String>,
    pub title: String,
    pub rank: u8,
    pub note: String,
    /// Checked off by the user.
    pub done_at: Option<i64>,
    /// The task, project or topic is completed or the goal achieved (live).
    pub target_done: bool,
    /// The target was deleted or archived since.
    pub target_missing: bool,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Highlight {
    pub id: String,
    pub position: u8,
    pub text: String,
    pub source_key: Option<String>,
}

/// A review as the Weekly Reset page sees it. The reflection is private and
/// only ever returned here, never in summaries, history or widgets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: String,
    pub week_start: String,
    /// Sunday, inclusive.
    pub week_end: String,
    pub time_zone: String,
    pub state: ReviewState,
    pub skipped_sections: Vec<Section>,
    pub reflection: String,
    pub journal_entry_id: Option<String>,
    /// The linked entry's revision, to update it with a revision check.
    pub journal_entry_revision: Option<i64>,
    /// Whether the snapshot carries the reflection (completed reviews only).
    pub reflection_included: bool,
    pub priorities: Vec<Priority>,
    pub highlights: Vec<Highlight>,
    pub started_at: i64,
    pub completed_at: Option<i64>,
    pub updated_at: i64,
    pub revision: i64,
}

/// A frozen priority, as it was when the review was completed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPriority {
    pub target_type: TargetType,
    pub target_id: Option<String>,
    pub title: String,
    pub rank: u8,
    pub note: String,
}

/// The completed review's dated summary (`snapshot_json`). Written once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: u32,
    pub week_start: String,
    pub week_end: String,
    pub time_zone: String,
    pub completed_at: i64,
    pub skipped_sections: Vec<Section>,
    pub week: WeekData,
    pub priorities: Vec<SnapshotPriority>,
    pub highlights: Vec<String>,
    /// Present only when the user chose to include the reflection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection: Option<String>,
}

/// A review with the data to show: live for a draft, frozen for a completed one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    pub review: Review,
    /// Draft: computed now. Completed: the snapshot's week, unchanged.
    pub week: WeekData,
    pub snapshot: Option<Snapshot>,
    /// What can be chosen as a priority (drafts only; empty once completed).
    pub candidates: Vec<Candidate>,
}

/// A task, project, learning topic or goal that can become a priority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub target_type: TargetType,
    pub id: String,
    pub title: String,
    /// Short context: a due date, a project or a state.
    pub detail: Option<String>,
}

/// History row: no reflection, no section detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSummary {
    pub id: String,
    pub week_start: String,
    pub week_end: String,
    pub state: ReviewState,
    pub completed_at: Option<i64>,
    /// From the snapshot (completed reviews only).
    pub stats: Option<Stats>,
    pub priority_count: i64,
    pub skipped_sections: Vec<Section>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSettings {
    pub default_skipped_sections: Vec<Section>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Monday of the current week in the requested time zone.
    pub this_week_start: String,
    /// This week's review, if started.
    pub current: Option<ReviewSummary>,
    /// Every review, newest week first (the current one included).
    pub history: Vec<ReviewSummary>,
    pub settings: ReviewSettings,
}

/// The Home `weekly-objectives` widget: the latest completed review's
/// priorities (chosen for the week after it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Objectives {
    pub this_week_start: String,
    pub review_id: Option<String>,
    /// The reviewed week; its priorities are for the following week.
    pub review_week_start: Option<String>,
    pub priorities: Vec<Priority>,
    /// State of this week's review, to offer Start or Resume.
    pub this_week_state: Option<ReviewState>,
    pub this_week_review_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatDelta {
    pub key: &'static str,
    pub earlier: i64,
    pub later: i64,
    pub change: i64,
}

/// Two completed reviews side by side, earlier week first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub earlier: ReviewSummary,
    pub later: ReviewSummary,
    pub earlier_snapshot: Snapshot,
    pub later_snapshot: Snapshot,
    pub deltas: Vec<StatDelta>,
    /// Priority titles chosen in both reviews (same target, or same title).
    pub repeated_priorities: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ZoneQuery {
    pub time_zone: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewQuery {
    pub id: String,
    /// The zone "today" is read in (overdue and upcoming items of a draft).
    pub time_zone: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompareQuery {
    pub id: String,
    pub other_id: String,
}

// ---- Validation and dates ----

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<uuid::Uuid> {
    crate::tasks::uuid(value, field)
}

/// Monday of the week containing `date`.
pub fn monday_of(date: jiff::civil::Date) -> Result<jiff::civil::Date> {
    let offset = i64::from(date.weekday().to_monday_zero_offset());
    time::add_days(date, -offset)
}

/// Today's local date in a zone.
pub fn local_today(zone: &jiff::tz::TimeZone, now_ms: i64) -> Result<jiff::civil::Date> {
    Ok(time::to_local(now_ms, zone)?.0)
}

pub(crate) fn week_end(week_start: &str) -> Result<String> {
    let start = time::date(week_start, "weekStart")?;
    Ok(time::format_date(time::add_days(start, 6)?))
}

/// Unique, ordered set of section keys.
pub(crate) fn normalize_sections(sections: &[Section]) -> Vec<Section> {
    let mut sorted: Vec<Section> = Section::ALL
        .iter()
        .copied()
        .filter(|section| sections.contains(section))
        .collect();
    sorted.dedup();
    sorted
}

pub(crate) fn parse_sections(json: &str) -> rusqlite::Result<Vec<Section>> {
    let keys: Vec<String> = serde_json::from_str(json).map_err(|_| {
        rusqlite::Error::InvalidColumnType(
            0,
            "skipped_sections".into(),
            rusqlite::types::Type::Text,
        )
    })?;
    let mut sections = Vec::new();
    for key in keys {
        // Unknown keys (a newer build's section) are ignored, not fatal.
        if let Ok(section) = Section::parse(&key) {
            sections.push(section);
        }
    }
    Ok(normalize_sections(&sections))
}

pub(crate) fn sections_json(sections: &[Section]) -> String {
    let keys: Vec<&str> = normalize_sections(sections)
        .iter()
        .map(|section| section.as_str())
        .collect();
    serde_json::to_string(&keys).unwrap_or_else(|_| "[]".into())
}

// ---- Reads ----

struct Row0 {
    id: String,
    week_start: String,
    time_zone: String,
    state: ReviewState,
    skipped_sections: Vec<Section>,
    snapshot_json: Option<String>,
    reflection: String,
    journal_entry_id: Option<String>,
    journal_entry_revision: Option<i64>,
    started_at: i64,
    completed_at: Option<i64>,
    updated_at: i64,
    revision: i64,
    priority_count: i64,
}

const SELECT: &str = "SELECT r.id, r.week_start, r.timezone, r.state, r.skipped_sections,
        r.snapshot_json, r.reflection, r.journal_entry_id, j.revision, r.started_at,
        r.completed_at, r.updated_at, r.revision,
        (SELECT count(*) FROM weekly_review_priorities p WHERE p.review_id = r.id)
    FROM weekly_reviews r LEFT JOIN journal_entries j ON j.id = r.journal_entry_id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Row0> {
    Ok(Row0 {
        id: row.get(0)?,
        week_start: row.get(1)?,
        time_zone: row.get(2)?,
        state: ReviewState::parse(&row.get::<_, String>(3)?)?,
        skipped_sections: parse_sections(&row.get::<_, String>(4)?)?,
        snapshot_json: row.get(5)?,
        reflection: row.get(6)?,
        journal_entry_id: row.get(7)?,
        journal_entry_revision: row.get(8)?,
        started_at: row.get(9)?,
        completed_at: row.get(10)?,
        updated_at: row.get(11)?,
        revision: row.get(12)?,
        priority_count: row.get(13)?,
    })
}

fn load_rows(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Row0>> {
    let mut statement = connection.prepare(&format!("{SELECT} {filter}"))?;
    let rows = statement
        .query_map(args, from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn parse_snapshot(json: Option<&str>) -> Result<Option<Snapshot>> {
    json.map(|json| serde_json::from_str::<Snapshot>(json).map_err(AppError::from))
        .transpose()
}

fn summary_of(row: &Row0) -> Result<ReviewSummary> {
    let snapshot = parse_snapshot(row.snapshot_json.as_deref())?;
    Ok(ReviewSummary {
        id: row.id.clone(),
        week_end: week_end(&row.week_start)?,
        week_start: row.week_start.clone(),
        state: row.state,
        completed_at: row.completed_at,
        stats: snapshot.map(|snapshot| snapshot.week.stats),
        priority_count: row.priority_count,
        skipped_sections: row.skipped_sections.clone(),
        revision: row.revision,
    })
}

pub(crate) fn priorities(connection: &Connection, review_id: &str) -> Result<Vec<Priority>> {
    let mut statement = connection.prepare(
        "SELECT p.id, p.target_type, coalesce(p.task_id, p.project_id, p.topic_id, p.goal_id),
                p.title_snapshot, p.rank, p.note, p.done_at, p.revision,
                CASE p.target_type
                    WHEN 'task' THEN (SELECT t.status = 'completed' FROM tasks t WHERE t.id = p.task_id)
                    WHEN 'project' THEN (SELECT x.status = 'completed' FROM projects x WHERE x.id = p.project_id)
                    WHEN 'learning_topic' THEN
                        (SELECT x.state = 'completed' FROM learning_topics x WHERE x.id = p.topic_id)
                    ELSE (SELECT x.state = 'achieved' FROM goals x WHERE x.id = p.goal_id) END,
                CASE p.target_type
                    WHEN 'task' THEN (SELECT t.archived_at IS NULL FROM tasks t WHERE t.id = p.task_id)
                    WHEN 'project' THEN (SELECT x.archived_at IS NULL FROM projects x WHERE x.id = p.project_id)
                    WHEN 'learning_topic' THEN
                        (SELECT x.archived_at IS NULL FROM learning_topics x WHERE x.id = p.topic_id)
                    ELSE (SELECT x.archived_at IS NULL FROM goals x WHERE x.id = p.goal_id) END
         FROM weekly_review_priorities p WHERE p.review_id = ?1 ORDER BY p.rank",
    )?;
    let rows = statement
        .query_map([review_id], |row| {
            Ok(Priority {
                id: row.get(0)?,
                target_type: TargetType::parse(&row.get::<_, String>(1)?)?,
                target_id: row.get(2)?,
                title: row.get(3)?,
                rank: row.get(4)?,
                note: row.get(5)?,
                done_at: row.get(6)?,
                revision: row.get(7)?,
                target_done: row.get::<_, Option<bool>>(8)?.unwrap_or(false),
                target_missing: !row.get::<_, Option<bool>>(9)?.unwrap_or(false),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn highlights(connection: &Connection, review_id: &str) -> Result<Vec<Highlight>> {
    let mut statement = connection.prepare(
        "SELECT id, position, text, source_key FROM weekly_review_highlights
         WHERE review_id = ?1 ORDER BY position",
    )?;
    let rows = statement
        .query_map([review_id], |row| {
            Ok(Highlight {
                id: row.get(0)?,
                position: row.get(1)?,
                text: row.get(2)?,
                source_key: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn review_of(connection: &Connection, row: Row0) -> Result<(Review, Option<Snapshot>)> {
    let snapshot = parse_snapshot(row.snapshot_json.as_deref())?;
    let review = Review {
        week_end: week_end(&row.week_start)?,
        priorities: priorities(connection, &row.id)?,
        highlights: highlights(connection, &row.id)?,
        reflection_included: snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.reflection.is_some()),
        id: row.id,
        week_start: row.week_start,
        time_zone: row.time_zone,
        state: row.state,
        skipped_sections: row.skipped_sections,
        reflection: row.reflection,
        journal_entry_id: row.journal_entry_id,
        journal_entry_revision: row.journal_entry_revision,
        started_at: row.started_at,
        completed_at: row.completed_at,
        updated_at: row.updated_at,
        revision: row.revision,
    };
    Ok((review, snapshot))
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<Review>> {
    uuid(id, "id")?;
    match load_rows(connection, "WHERE r.id = ?1", &[&id])?.pop() {
        Some(row) => Ok(Some(review_of(connection, row)?.0)),
        None => Ok(None),
    }
}

pub fn require(connection: &Connection, id: &str) -> Result<Review> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub fn snapshot(connection: &Connection, id: &str) -> Result<Option<Snapshot>> {
    uuid(id, "id")?;
    let json: Option<Option<String>> = connection
        .query_row(
            "SELECT snapshot_json FROM weekly_reviews WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    parse_snapshot(json.flatten().as_deref())
}

/// A review with its data: live for a draft (computed with `time_zone`'s
/// today), frozen for a completed review.
pub fn view(connection: &Connection, query: &ReviewQuery, now_ms: i64) -> Result<ReviewView> {
    uuid(&query.id, "id")?;
    let zone = time::zone(&query.time_zone, "timeZone")?;
    let row = load_rows(connection, "WHERE r.id = ?1", &[&query.id])?
        .pop()
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    let (review, snapshot) = review_of(connection, row)?;
    let week = match &snapshot {
        Some(snapshot) => snapshot.week.clone(),
        None => {
            let review_zone = time::zone(&review.time_zone, "timeZone").unwrap_or(zone);
            week::compute(
                connection,
                &review.week_start,
                &review_zone,
                &review.skipped_sections,
                now_ms,
            )?
        }
    };
    let candidates = if snapshot.is_none() {
        candidates(connection)?
    } else {
        Vec::new()
    };
    Ok(ReviewView {
        review,
        week,
        snapshot,
        candidates,
    })
}

/// Priority candidates: open tasks (most pressing first), projects that are
/// not completed, unfinished learning topics and active or paused goals.
pub fn candidates(connection: &Connection) -> Result<Vec<Candidate>> {
    let sources: [(TargetType, String); 4] = [
        (
            TargetType::Task,
            format!(
                "SELECT t.id, t.title, coalesce('Due ' || t.due_date, p.name, a.name)
                 FROM {} LEFT JOIN projects p ON p.id = t.project_id
                 WHERE {} AND t.status = 'open' AND t.parent_task_id IS NULL
                 ORDER BY t.due_date IS NULL, t.due_date, t.priority IS NULL, t.priority,
                          t.planned_date IS NULL, t.planned_date, t.sort_order, t.id
                 LIMIT 150",
                crate::planner::TASK_SOURCE,
                crate::planner::VISIBLE
            ),
        ),
        (
            TargetType::Project,
            "SELECT id, name, replace(status, '_', ' ') FROM projects
             WHERE archived_at IS NULL AND status <> 'completed'
             ORDER BY status <> 'active', sort_order, id LIMIT 100"
                .into(),
        ),
        (
            TargetType::LearningTopic,
            "SELECT id, title, replace(state, '_', ' ') FROM learning_topics
             WHERE archived_at IS NULL AND state <> 'completed'
             ORDER BY state NOT IN ('in_progress', 'exploring'), queue_position, sort_order, id
             LIMIT 100"
                .into(),
        ),
        (
            TargetType::Goal,
            "SELECT id, title, category FROM goals
             WHERE archived_at IS NULL AND state IN ('active', 'paused')
             ORDER BY state <> 'active', sort_order, id LIMIT 100"
                .into(),
        ),
    ];
    let mut out = Vec::new();
    for (target_type, sql) in sources {
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map([], |row| {
            Ok(Candidate {
                target_type,
                id: row.get(0)?,
                title: row.get(1)?,
                detail: row.get(2)?,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
    }
    Ok(out)
}

pub fn settings(connection: &Connection) -> Result<ReviewSettings> {
    Ok(connection.query_row(
        "SELECT default_skipped_sections, revision FROM weekly_review_settings WHERE id = 1",
        [],
        |row| {
            Ok(ReviewSettings {
                default_skipped_sections: parse_sections(&row.get::<_, String>(0)?)?,
                revision: row.get(1)?,
            })
        },
    )?)
}

pub fn this_week_start(time_zone: &str, now_ms: i64) -> Result<String> {
    let zone = time::zone(time_zone, "timeZone")?;
    Ok(time::format_date(monday_of(local_today(&zone, now_ms)?)?))
}

pub fn history(connection: &Connection) -> Result<Vec<ReviewSummary>> {
    load_rows(connection, "ORDER BY r.week_start DESC", &[])?
        .iter()
        .map(summary_of)
        .collect()
}

pub fn overview(connection: &Connection, query: &ZoneQuery, now_ms: i64) -> Result<Overview> {
    let this_week_start = this_week_start(&query.time_zone, now_ms)?;
    let history = history(connection)?;
    let current = history
        .iter()
        .find(|review| review.week_start == this_week_start)
        .cloned();
    Ok(Overview {
        this_week_start,
        current,
        history,
        settings: settings(connection)?,
    })
}

pub fn objectives(connection: &Connection, query: &ZoneQuery, now_ms: i64) -> Result<Objectives> {
    let this_week_start = this_week_start(&query.time_zone, now_ms)?;
    let latest: Option<(String, String)> = connection
        .query_row(
            "SELECT id, week_start FROM weekly_reviews WHERE state = 'completed'
             ORDER BY week_start DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let this_week: Option<(String, String)> = connection
        .query_row(
            "SELECT id, state FROM weekly_reviews WHERE week_start = ?1",
            [&this_week_start],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let priorities = match &latest {
        Some((id, _)) => priorities(connection, id)?,
        None => Vec::new(),
    };
    Ok(Objectives {
        this_week_start,
        review_id: latest.as_ref().map(|(id, _)| id.clone()),
        review_week_start: latest.map(|(_, week)| week),
        priorities,
        this_week_state: this_week
            .as_ref()
            .map(|(_, state)| ReviewState::parse(state))
            .transpose()?,
        this_week_review_id: this_week.map(|(id, _)| id),
    })
}

fn stat_values(stats: &Stats) -> [(&'static str, i64); 6] {
    [
        ("tasksCompleted", stats.tasks_completed),
        ("projectsWorkedOn", stats.projects_worked_on),
        ("milestonesReached", stats.milestones_reached),
        ("learningSessions", stats.learning_sessions),
        ("learningMinutes", stats.learning_minutes),
        ("journalEntries", stats.journal_entries),
    ]
}

/// Compares two completed reviews (in either order).
pub fn compare(connection: &Connection, query: &CompareQuery) -> Result<Comparison> {
    uuid(&query.id, "id")?;
    uuid(&query.other_id, "otherId")?;
    if query.id == query.other_id {
        return Err(AppError::validation("otherId"));
    }
    let load = |id: &str, field: &'static str| -> Result<(ReviewSummary, Snapshot)> {
        let row = load_rows(connection, "WHERE r.id = ?1", &[&id])?
            .pop()
            .ok_or(AppError::new(ErrorCode::NotFound))?;
        let snapshot =
            parse_snapshot(row.snapshot_json.as_deref())?.ok_or(AppError::validation(field))?;
        Ok((summary_of(&row)?, snapshot))
    };
    let first = load(&query.id, "id")?;
    let second = load(&query.other_id, "otherId")?;
    let ((earlier, earlier_snapshot), (later, later_snapshot)) =
        if first.0.week_start <= second.0.week_start {
            (first, second)
        } else {
            (second, first)
        };
    let deltas = stat_values(&earlier_snapshot.week.stats)
        .into_iter()
        .zip(stat_values(&later_snapshot.week.stats))
        .map(|((key, before), (_, after))| StatDelta {
            key,
            earlier: before,
            later: after,
            change: after - before,
        })
        .collect();
    let repeated_priorities = later_snapshot
        .priorities
        .iter()
        .filter(|priority| {
            earlier_snapshot.priorities.iter().any(|other| {
                (priority.target_id.is_some()
                    && priority.target_id == other.target_id
                    && priority.target_type == other.target_type)
                    || priority
                        .title
                        .trim()
                        .eq_ignore_ascii_case(other.title.trim())
            })
        })
        .map(|priority| priority.title.clone())
        .collect();
    Ok(Comparison {
        earlier,
        later,
        earlier_snapshot,
        later_snapshot,
        deltas,
        repeated_priorities,
    })
}

/// Checks the schema `025_reviews.sql` introduced (from version 25 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, review_id, target_type, task_id, project_id, topic_id, goal_id, title_snapshot,
                rank, note, done_at, created_at, revision FROM weekly_review_priorities LIMIT 0",
        "SELECT id, review_id, position, text, source_key, created_at
         FROM weekly_review_highlights LIMIT 0",
        "SELECT id, default_skipped_sections, revision FROM weekly_review_settings LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let settings: i64 = connection.query_row(
        "SELECT count(*) FROM weekly_review_settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    let guard: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema
                        WHERE type = 'trigger' AND name = 'weekly_reviews_frozen')",
        params![],
        |row| row.get(0),
    )?;
    if settings != 1 || !guard {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

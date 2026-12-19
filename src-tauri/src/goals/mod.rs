//! Goals and habits (M5 Agent R, PROJECT_BRIEF §22). Core rows live in
//! 022's `goals` and `habits` (ADR-050); `026_goals.sql` adds goal links,
//! habit occurrences, pause history and habit reminders.
//!
//! Goals are intentions, not deadlines: a goal may link to projects, tasks,
//! milestones and habits, and its progress is manual, a target value, or the
//! share of linked tasks and milestones that are done. Reaching a goal
//! records `goal.reached` (no text in the activity row).
//!
//! Habits log at most one row per local day in the habit's own time zone.
//! Logging and unlogging are idempotent. Pausing keeps every log and records
//! the paused days, which are never counted as missed. Streaks are opt-in
//! and computed only when `show_streak` is on.

pub mod evaluate;
mod habits;
pub mod remind;
#[cfg(test)]
mod tests;
mod write;

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::{tasks::uuid, time, AppError, ErrorCode, Result};
use evaluate::{Context, DayStatus, Pauses, Rule};

pub use habits::{
    archive_habit, create_habit, edit_habit, history, log_day, set_habit_paused, unlog_day,
    HabitHistory, HabitResult, WeekCell,
};
pub use write::{
    archive_goal, create_goal, edit_goal, set_goal_link, set_goal_progress, set_goal_state,
    CreateResult,
};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_GOAL_DESCRIPTION_CHARS: usize = 5000;
pub const MAX_HABIT_DESCRIPTION_CHARS: usize = 2000;
pub const MAX_UNIT_CHARS: usize = 40;
pub const MAX_VALUE: i64 = 1_000_000_000;
pub const MAX_TARGET_COUNT: i64 = 50;
/// Days shown in one history (heatmap) request.
pub const MAX_HISTORY_DAYS: i64 = 800;
/// Links of one kind on one goal.
pub const MAX_LINKS: i64 = 200;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

text_enum!(Category {
    Personal => "personal",
    Career => "career",
    Learning => "learning",
    Financial => "financial",
    Health => "health",
    Project => "project",
});

text_enum!(GoalState {
    Active => "active",
    Paused => "paused",
    Achieved => "achieved",
    Dropped => "dropped",
});

text_enum!(ProgressMode {
    None => "none",
    Manual => "manual",
    Target => "target",
    Linked => "linked",
});

text_enum!(LinkType {
    Project => "project",
    Task => "task",
    Milestone => "milestone",
    Habit => "habit",
});

text_enum!(Frequency {
    Daily => "daily",
    Weekly => "weekly",
    Days => "days",
});

text_enum!(HabitState {
    Active => "active",
    Paused => "paused",
});

/// A linked entity, resolved at read time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalLink {
    pub target_type: LinkType,
    pub id: String,
    pub title: String,
    /// Completed task or project, or done milestone (always false for a habit).
    pub done: bool,
    pub archived: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// 0–100, or null when the mode has nothing to measure yet.
    pub percent: Option<u8>,
    /// Target mode: current value; linked mode: done tasks and milestones.
    pub done: Option<i64>,
    /// Target mode: target value; linked mode: linked tasks and milestones.
    pub total: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: Category,
    pub area_id: Option<String>,
    pub target_date: Option<String>,
    pub state: GoalState,
    pub progress_mode: ProgressMode,
    pub manual_progress: Option<u8>,
    pub target_value: Option<i64>,
    pub current_value: Option<i64>,
    pub unit: Option<String>,
    pub achieved_at: Option<i64>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    /// Projects, tasks, milestones and habits, in that order, each by title.
    pub links: Vec<GoalLink>,
    pub progress: Progress,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pause {
    pub id: String,
    pub paused_at: i64,
    pub paused_on: String,
    pub resumed_at: Option<i64>,
    pub resumed_on: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayCell {
    pub date: String,
    pub count: i64,
    pub status: DayStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Habit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub area_id: Option<String>,
    pub frequency: Frequency,
    pub target_count: i64,
    /// Bit 0 = Monday … bit 6 = Sunday.
    pub weekdays: u8,
    pub timezone: String,
    pub state: HabitState,
    pub paused_at: Option<i64>,
    pub show_streak: bool,
    pub reminder_time: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
    /// Today in the habit's time zone.
    pub today: String,
    pub today_count: i64,
    /// Today still asks for a log (scheduled, not paused, target not met).
    pub due_today: bool,
    /// Monday–Sunday of the current week.
    pub week: Vec<DayCell>,
    pub week_count: i64,
    /// Only when `show_streak` is on: days (or weeks, for a weekly habit).
    pub streak: Option<u32>,
    /// Days with at least one log, ever.
    pub logged_days: i64,
    /// The local day of the habit reminder currently scheduled, if any.
    pub next_reminder_on: Option<String>,
    /// Oldest first; never deleted.
    pub pauses: Vec<Pause>,
    pub goal_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Every goal, archived ones included: active first, then by order.
    pub goals: Vec<Goal>,
    pub habits: Vec<Habit>,
}

// ---- Requests ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewGoal {
    /// Client-generated so a retried create returns the same goal.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub category: Category,
    #[serde(default)]
    pub area_id: Option<String>,
    #[serde(default)]
    pub target_date: Option<String>,
    #[serde(default = "no_progress")]
    pub progress_mode: ProgressMode,
    #[serde(default)]
    pub manual_progress: Option<i64>,
    #[serde(default)]
    pub target_value: Option<i64>,
    #[serde(default)]
    pub current_value: Option<i64>,
    #[serde(default)]
    pub unit: Option<String>,
}

fn no_progress() -> ProgressMode {
    ProgressMode::None
}

/// Full replacement of a goal's editable fields, guarded by its revision.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub category: Category,
    #[serde(default)]
    pub area_id: Option<String>,
    #[serde(default)]
    pub target_date: Option<String>,
    pub progress_mode: ProgressMode,
    #[serde(default)]
    pub manual_progress: Option<i64>,
    #[serde(default)]
    pub target_value: Option<i64>,
    #[serde(default)]
    pub current_value: Option<i64>,
    #[serde(default)]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalStateChange {
    pub id: String,
    pub expected_revision: i64,
    pub state: GoalState,
}

/// Sets the manual percentage (manual mode) or the current value (target mode).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalProgressChange {
    pub id: String,
    pub expected_revision: i64,
    pub value: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveChange {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// Links (or unlinks) one entity. Idempotent; needs no revision because a
/// link is its own row and never edits the goal's fields.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalLinkChange {
    pub goal_id: String,
    pub target_type: LinkType,
    pub target_id: String,
    pub linked: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewHabit {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub area_id: Option<String>,
    pub frequency: Frequency,
    #[serde(default = "one")]
    pub target_count: i64,
    #[serde(default = "every_day")]
    pub weekdays: i64,
    pub timezone: String,
    #[serde(default)]
    pub show_streak: bool,
    #[serde(default)]
    pub reminder_time: Option<String>,
}

fn one() -> i64 {
    1
}

fn every_day() -> i64 {
    127
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HabitEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub area_id: Option<String>,
    pub frequency: Frequency,
    pub target_count: i64,
    pub weekdays: i64,
    pub timezone: String,
    pub show_streak: bool,
    #[serde(default)]
    pub reminder_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PauseChange {
    pub id: String,
    pub expected_revision: i64,
    pub paused: bool,
}

/// Sets a day's count (idempotent: the same request twice changes nothing).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DayLog {
    pub habit_id: String,
    pub local_date: String,
    #[serde(default = "one")]
    pub count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DayUnlog {
    pub habit_id: String,
    pub local_date: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryRequest {
    pub habit_id: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemId {
    pub id: String,
}

// ---- Validation ----

pub(crate) fn title(value: &str, field: &'static str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation(field));
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn long_text(value: &str, max: usize, field: &'static str) -> Result<String> {
    if value.chars().count() > max {
        return Err(AppError::validation(field));
    }
    Ok(value.to_owned())
}

pub(crate) fn require_area(connection: &Connection, id: Option<&str>) -> Result<()> {
    let Some(id) = id else { return Ok(()) };
    uuid(id, "areaId")?;
    let active: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM areas WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if active {
        Ok(())
    } else {
        Err(AppError::validation("areaId"))
    }
}

pub(crate) fn local_today(now_ms: i64, zone: &str) -> Result<Date> {
    let zone = time::zone(zone, "timezone")?;
    Ok(time::to_local(now_ms, &zone)?.0)
}

// ---- Goal reads ----

const GOAL_COLUMNS: &str = "id, title, description, category, area_id, target_date, state,
    progress_mode, manual_progress, target_value, current_value, unit, achieved_at, sort_order,
    created_at, updated_at, archived_at, revision";

fn goal_row(row: &Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        category: Category::parse(&row.get::<_, String>(3)?)?,
        area_id: row.get(4)?,
        target_date: row.get(5)?,
        state: GoalState::parse(&row.get::<_, String>(6)?)?,
        progress_mode: ProgressMode::parse(&row.get::<_, String>(7)?)?,
        manual_progress: row.get(8)?,
        target_value: row.get(9)?,
        current_value: row.get(10)?,
        unit: row.get(11)?,
        achieved_at: row.get(12)?,
        sort_order: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        archived_at: row.get(16)?,
        revision: row.get(17)?,
        links: Vec::new(),
        progress: Progress {
            percent: None,
            done: None,
            total: None,
        },
    })
}

/// Every link of the given goals (all goals when `goal` is None).
fn links(connection: &Connection, goal: Option<&str>) -> Result<HashMap<String, Vec<GoalLink>>> {
    let sql = "SELECT g.goal_id, 'project', p.id, p.name, p.status = 'completed', p.archived_at IS NOT NULL
               FROM goal_projects g JOIN projects p ON p.id = g.project_id
               WHERE ?1 IS NULL OR g.goal_id = ?1
         UNION ALL
         SELECT g.goal_id, 'task', t.id, t.title, t.status = 'completed', t.archived_at IS NOT NULL
               FROM goal_tasks g JOIN tasks t ON t.id = g.task_id
               WHERE ?1 IS NULL OR g.goal_id = ?1
         UNION ALL
         SELECT g.goal_id, 'milestone', m.id, m.title, m.status = 'done', m.archived_at IS NOT NULL
               FROM goal_milestones g JOIN milestones m ON m.id = g.milestone_id
               WHERE ?1 IS NULL OR g.goal_id = ?1
         UNION ALL
         SELECT g.goal_id, 'habit', h.id, h.name, 0, h.archived_at IS NOT NULL
               FROM goal_habits g JOIN habits h ON h.id = g.habit_id
               WHERE ?1 IS NULL OR g.goal_id = ?1";
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([goal], |row| {
        Ok((
            row.get::<_, String>(0)?,
            GoalLink {
                target_type: LinkType::parse(&row.get::<_, String>(1)?)?,
                id: row.get(2)?,
                title: row.get(3)?,
                done: row.get(4)?,
                archived: row.get(5)?,
            },
        ))
    })?;
    let mut map: HashMap<String, Vec<GoalLink>> = HashMap::new();
    for row in rows {
        let (goal, link) = row?;
        map.entry(goal).or_default().push(link);
    }
    for list in map.values_mut() {
        list.sort_by(|a, b| {
            let rank = |link: &GoalLink| LinkType::ALL.iter().position(|t| *t == link.target_type);
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });
    }
    Ok(map)
}

/// Progress from the goal's mode. Linked progress counts tasks and
/// milestones that are not archived; projects and habits are context only.
pub fn progress(goal: &Goal) -> Progress {
    let percent = |done: i64, total: i64| -> Option<u8> {
        (total > 0).then(|| u8::try_from((done.min(total) * 100) / total).unwrap_or(100))
    };
    match goal.progress_mode {
        ProgressMode::None => Progress {
            percent: None,
            done: None,
            total: None,
        },
        ProgressMode::Manual => Progress {
            percent: goal.manual_progress,
            done: None,
            total: None,
        },
        ProgressMode::Target => {
            let done = goal.current_value.unwrap_or(0);
            Progress {
                percent: goal.target_value.and_then(|total| percent(done, total)),
                done: Some(done),
                total: goal.target_value,
            }
        }
        ProgressMode::Linked => {
            let counted = goal.links.iter().filter(|link| {
                matches!(link.target_type, LinkType::Task | LinkType::Milestone) && !link.archived
            });
            let (done, total) = counted.fold((0, 0), |(done, total), link| {
                (done + i64::from(link.done), total + 1)
            });
            Progress {
                percent: percent(done, total),
                done: Some(done),
                total: Some(total),
            }
        }
    }
}

fn load_goals(connection: &Connection, id: Option<&str>) -> Result<Vec<Goal>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {GOAL_COLUMNS} FROM goals WHERE ?1 IS NULL OR id = ?1
         ORDER BY archived_at IS NOT NULL, state = 'achieved', state = 'dropped', sort_order,
                  created_at, id"
    ))?;
    let mut goals = statement
        .query_map([id], goal_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut links = links(connection, id)?;
    for goal in &mut goals {
        goal.links = links.remove(&goal.id).unwrap_or_default();
        goal.progress = progress(goal);
    }
    Ok(goals)
}

pub fn get_goal(connection: &Connection, id: &str) -> Result<Option<Goal>> {
    uuid(id, "id")?;
    Ok(load_goals(connection, Some(id))?.pop())
}

pub fn require_goal(connection: &Connection, id: &str) -> Result<Goal> {
    get_goal(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

// ---- Habit reads ----

const HABIT_COLUMNS: &str = "id, name, description, area_id, frequency, target_count,
    weekdays_mask, timezone, state, paused_at, show_streak, reminder_time, sort_order, created_at,
    updated_at, archived_at, revision";

/// A habit row before its derived fields are filled in.
fn habit_row(row: &Row<'_>) -> rusqlite::Result<Habit> {
    Ok(Habit {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        area_id: row.get(3)?,
        frequency: Frequency::parse(&row.get::<_, String>(4)?)?,
        target_count: row.get(5)?,
        weekdays: row.get(6)?,
        timezone: row.get(7)?,
        state: HabitState::parse(&row.get::<_, String>(8)?)?,
        paused_at: row.get(9)?,
        show_streak: row.get(10)?,
        reminder_time: row.get(11)?,
        sort_order: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        archived_at: row.get(15)?,
        revision: row.get(16)?,
        today: String::new(),
        today_count: 0,
        due_today: false,
        week: Vec::new(),
        week_count: 0,
        streak: None,
        logged_days: 0,
        next_reminder_on: None,
        pauses: Vec::new(),
        goal_ids: Vec::new(),
    })
}

pub(crate) fn pauses(connection: &Connection, habit: &str) -> Result<Vec<Pause>> {
    let mut statement = connection.prepare(
        "SELECT id, paused_at, paused_on, resumed_at, resumed_on FROM habit_pauses
         WHERE habit_id = ?1 ORDER BY paused_at, id",
    )?;
    let rows = statement
        .query_map([habit], |row| {
            Ok(Pause {
                id: row.get(0)?,
                paused_at: row.get(1)?,
                paused_on: row.get(2)?,
                resumed_at: row.get(3)?,
                resumed_on: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn counts(connection: &Connection, habit: &str) -> Result<BTreeMap<Date, i64>> {
    let mut statement = connection
        .prepare("SELECT local_date, count FROM habit_occurrences WHERE habit_id = ?1")?;
    let rows = statement.query_map([habit], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    let mut map = BTreeMap::new();
    for row in rows {
        let (date, count) = row?;
        map.insert(time::date(&date, "localDate")?, count);
    }
    Ok(map)
}

/// Everything evaluation needs for one habit at `now_ms`.
pub(crate) struct Evaluated {
    pub rule: Rule,
    pub counts: BTreeMap<Date, i64>,
    pub pauses: Pauses,
    pub today: Date,
    pub start: Date,
}

impl Evaluated {
    pub fn context(&self) -> Context<'_> {
        Context {
            rule: self.rule,
            counts: &self.counts,
            today: self.today,
            start: self.start,
            pauses: &self.pauses,
        }
    }
}

pub(crate) fn evaluated(connection: &Connection, habit: &Habit, now_ms: i64) -> Result<Evaluated> {
    let zone = time::zone(&habit.timezone, "timezone")?;
    let today = time::to_local(now_ms, &zone)?.0;
    let start = time::to_local(habit.created_at, &zone)?.0;
    let mut ranges = Vec::new();
    for pause in pauses(connection, &habit.id)? {
        let from = time::date(&pause.paused_on, "pausedOn")?;
        let to = match &pause.resumed_on {
            Some(day) => time::date(day, "resumedOn")?,
            // An open pause covers every day up to today.
            None => today.max(from),
        };
        ranges.push((from, to));
    }
    Ok(Evaluated {
        rule: Rule {
            frequency: habit.frequency,
            target_count: habit.target_count,
            weekdays: habit.weekdays,
        },
        counts: counts(connection, &habit.id)?,
        pauses: Pauses(ranges),
        today,
        start,
    })
}

fn fill(connection: &Connection, habit: &mut Habit, now_ms: i64) -> Result<()> {
    let data = evaluated(connection, habit, now_ms)?;
    let context = data.context();
    let monday = evaluate::week_start(data.today)?;
    let mut week = Vec::with_capacity(7);
    for offset in 0..7 {
        let date = time::add_days(monday, offset)?;
        week.push(DayCell {
            date: time::format_date(date),
            count: context.count(date),
            status: context.day_status(date),
        });
    }
    habit.today = time::format_date(data.today);
    habit.today_count = context.count(data.today);
    habit.due_today = habit.state == HabitState::Active
        && habit.archived_at.is_none()
        && context.due_on(data.today)?;
    habit.week_count = context.week_count(monday)?;
    habit.week = week;
    habit.streak = if habit.show_streak {
        Some(context.streak()?)
    } else {
        None
    };
    habit.logged_days = i64::try_from(data.counts.len()).unwrap_or(i64::MAX);
    habit.pauses = pauses(connection, &habit.id)?;
    habit.next_reminder_on = remind::scheduled_for(connection, &habit.id)?.map(|(day, _)| day);
    let mut statement = connection
        .prepare("SELECT goal_id FROM goal_habits WHERE habit_id = ?1 ORDER BY goal_id")?;
    habit.goal_ids = statement
        .query_map([&habit.id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(())
}

fn load_habits(connection: &Connection, id: Option<&str>, now_ms: i64) -> Result<Vec<Habit>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {HABIT_COLUMNS} FROM habits WHERE ?1 IS NULL OR id = ?1
         ORDER BY archived_at IS NOT NULL, state = 'paused', sort_order, created_at, id"
    ))?;
    let mut habits = statement
        .query_map([id], habit_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for habit in &mut habits {
        fill(connection, habit, now_ms)?;
    }
    Ok(habits)
}

pub fn get_habit(connection: &Connection, id: &str, now_ms: i64) -> Result<Option<Habit>> {
    uuid(id, "id")?;
    Ok(load_habits(connection, Some(id), now_ms)?.pop())
}

pub fn require_habit(connection: &Connection, id: &str, now_ms: i64) -> Result<Habit> {
    get_habit(connection, id, now_ms)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// The bare row (no derived fields), for writes.
pub(crate) fn habit_record(connection: &Connection, id: &str) -> Result<Option<Habit>> {
    Ok(connection
        .query_row(
            &format!("SELECT {HABIT_COLUMNS} FROM habits WHERE id = ?1"),
            [id],
            habit_row,
        )
        .optional()?)
}

pub fn overview(connection: &Connection, now_ms: i64) -> Result<Overview> {
    Ok(Overview {
        goals: load_goals(connection, None)?,
        habits: load_habits(connection, None, now_ms)?,
    })
}

/// Checks the schema `026_goals.sql` introduced (from version 26 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT reminder_time FROM habits LIMIT 0",
        "SELECT goal_id, project_id, created_at FROM goal_projects LIMIT 0",
        "SELECT goal_id, task_id, created_at FROM goal_tasks LIMIT 0",
        "SELECT goal_id, milestone_id, created_at FROM goal_milestones LIMIT 0",
        "SELECT goal_id, habit_id, created_at FROM goal_habits LIMIT 0",
        "SELECT habit_id, local_date, count, recorded_at, updated_at FROM habit_occurrences LIMIT 0",
        "SELECT id, habit_id, paused_at, paused_on, resumed_at, resumed_on FROM habit_pauses LIMIT 0",
        "SELECT habit_id, due_date, reminder_id, fire_at, created_at, confirmed_at FROM habit_reminders LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let guards: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema
         WHERE (type = 'index' AND name = 'habit_pauses_one_open')
            OR (type = 'trigger' AND name = 'habits_pause_matches_history')",
        [],
        |row| row.get(0),
    )?;
    if guards != 2 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

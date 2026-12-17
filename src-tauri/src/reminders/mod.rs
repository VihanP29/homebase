//! Reminders and their delivery log (Agent G, migration `012_reminders.sql`).
//!
//! A reminder fires at a local date and wall time in a zone, resolved to an
//! instant by `time.rs` (a time in a DST gap moves forward). It may stand
//! alone or link to one task, time block or calendar event.
//!
//! Delivery (ADR-036): reminders fire only while Homebase is running. The
//! scheduler (`commands::reminders`) calls `tick`, which in one transaction
//! moves every due reminder to delivered or missed and writes one delivery
//! log row per due instant (unique, so a retried tick records nothing new);
//! native notifications are sent after the commit, so a reminder notifies at
//! most once. A reminder found more than `GRACE_MS` late (Homebase was not
//! running, or the Mac was asleep) is missed: it stays visible until the user
//! acknowledges it, and a tick yields at most one summary for missed ones.

pub mod delivery;
#[cfg(test)]
mod tests;

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{schedule as blocks, tasks, time, AppError, ErrorCode, Result};
pub use delivery::{classify, next_wake, notices, Due, Notice, GRACE_MS};

const MAX_REVISION: i64 = 9_007_199_254_740_991;
/// Snoozes are bounded to one week.
pub const MAX_SNOOZE_MINUTES: u32 = 10_080;
/// Reminders returned by the list query.
pub const LIST_LIMIT: i64 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderState {
    Scheduled,
    Snoozed,
    Delivered,
    Missed,
    Dismissed,
}

impl ReminderState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Snoozed => "snoozed",
            Self::Delivered => "delivered",
            Self::Missed => "missed",
            Self::Dismissed => "dismissed",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "scheduled" => Self::Scheduled,
            "snoozed" => Self::Snoozed,
            "delivered" => Self::Delivered,
            "missed" => Self::Missed,
            "dismissed" => Self::Dismissed,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub title: String,
    pub note: String,
    pub local_date: String,
    pub local_time: String,
    pub time_zone: String,
    pub fire_at: i64,
    pub task_id: Option<String>,
    pub time_block_id: Option<String>,
    pub calendar_event_id: Option<String>,
    pub state: ReminderState,
    /// Next instant the scheduler acts on (scheduled or snoozed only).
    pub due_at: Option<i64>,
    pub snoozed_until: Option<i64>,
    pub delivered_at: Option<i64>,
    pub dismissed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

/// Local wall-clock fire time.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FireTime {
    pub date: String,
    /// `HH:MM`.
    pub time: String,
    pub time_zone: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewReminder {
    /// Client-generated so a retried create returns the same reminder.
    pub id: String,
    /// Defaults to the linked task's or block's title.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub note: String,
    #[serde(flatten)]
    pub at: FireTime,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub time_block_id: Option<String>,
    #[serde(default)]
    pub calendar_event_id: Option<String>,
}

/// Full replacement of the editable fields. A new fire time reschedules.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReminderEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub note: String,
    #[serde(flatten)]
    pub at: FireTime,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snooze {
    pub id: String,
    pub expected_revision: i64,
    pub minutes: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dismiss {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderResult {
    pub reminder: Reminder,
    pub changed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub notifications_enabled: bool,
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreferencesUpdate {
    pub notifications_enabled: bool,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Delivered,
    Missed,
    /// Due while notifications were turned off: shown in Homebase only.
    Suppressed,
    /// The native notification could not be shown.
    Failed,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Delivered => "delivered",
            Self::Missed => "missed",
            Self::Suppressed => "suppressed",
            Self::Failed => "failed",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "delivered" => Self::Delivered,
            "missed" => Self::Missed,
            "suppressed" => Self::Suppressed,
            "failed" => Self::Failed,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub due_at: i64,
    pub outcome: Outcome,
    pub recorded_at: i64,
}

/// A reminder handled by a scheduler pass, with the due instant it was
/// handled for (the delivery log key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fired {
    pub reminder: Reminder,
    pub due_at: i64,
}

/// What one scheduler pass did. Notifications are sent from these after the
/// commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tick {
    pub delivered: Vec<Fired>,
    pub missed: Vec<Fired>,
    /// Earliest remaining due instant.
    pub next_due: Option<i64>,
    pub notifications_enabled: bool,
}

impl Tick {
    pub fn changed(&self) -> bool {
        !self.delivered.is_empty() || !self.missed.is_empty()
    }
}

// ---- Validation ----

struct Resolved {
    date: String,
    time: String,
    zone: String,
    fire_at: i64,
}

fn resolve(at: &FireTime) -> Result<Resolved> {
    let date = time::date(&at.date, "date")?;
    let wall = time::wall_time(&at.time, "time")?;
    let zone = time::zone(&at.time_zone, "timeZone")?;
    let fire_at = time::to_instant(date, wall, &zone)?;
    // Stored local fields describe the resolved instant (a time in a DST gap
    // is stored as the shifted wall time actually used).
    let (local_date, local_time) = time::to_local(fire_at, &zone)?;
    Ok(Resolved {
        date: time::format_date(local_date),
        time: time::format_time(local_time),
        zone: at.time_zone.clone(),
        fire_at,
    })
}

fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

fn note(value: &str) -> Result<String> {
    if value.chars().count() > 2_000 {
        return Err(AppError::validation("note"));
    }
    Ok(value.to_owned())
}

/// A reminder must be set for the future (one minute of slack for the
/// time it takes to submit a "now"-ish choice).
fn future(fire_at: i64, now_ms: i64) -> Result<()> {
    if fire_at < now_ms - 60_000 {
        Err(AppError::validation("time"))
    } else {
        Ok(())
    }
}

fn truncate(value: &str, max: usize) -> String {
    value
        .chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

// ---- Reads ----

const COLUMNS: &str = "id, title, note, local_date, local_time, time_zone, fire_at, task_id,
    time_block_id, calendar_event_id, state, due_at, snoozed_until, delivered_at, dismissed_at,
    created_at, updated_at, revision";

fn row(row: &Row<'_>) -> rusqlite::Result<Reminder> {
    Ok(Reminder {
        id: row.get(0)?,
        title: row.get(1)?,
        note: row.get(2)?,
        local_date: row.get(3)?,
        local_time: row.get(4)?,
        time_zone: row.get(5)?,
        fire_at: row.get(6)?,
        task_id: row.get(7)?,
        time_block_id: row.get(8)?,
        calendar_event_id: row.get(9)?,
        state: ReminderState::parse(&row.get::<_, String>(10)?)?,
        due_at: row.get(11)?,
        snoozed_until: row.get(12)?,
        delivered_at: row.get(13)?,
        dismissed_at: row.get(14)?,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
        revision: row.get(17)?,
    })
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<Reminder>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM reminders WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?)
}

/// Every reminder that still needs attention (not dismissed): missed first,
/// then delivered, then upcoming by due time.
pub fn list(connection: &Connection) -> Result<Vec<Reminder>> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM reminders WHERE state <> 'dismissed'
         ORDER BY CASE state WHEN 'missed' THEN 0 WHEN 'delivered' THEN 1 ELSE 2 END,
                  coalesce(due_at, fire_at), id
         LIMIT ?1"
    ))?;
    let rows = statement
        .query_map([LIST_LIMIT], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// A task's reminders, including dismissed ones, newest fire time first.
pub fn for_task(connection: &Connection, task_id: &str) -> Result<Vec<Reminder>> {
    tasks::uuid(task_id, "taskId")?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM reminders WHERE task_id = ?1 ORDER BY fire_at DESC, id LIMIT 100"
    ))?;
    let rows = statement
        .query_map([task_id], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Delivery log of one reminder, oldest first.
pub fn deliveries(connection: &Connection, reminder_id: &str) -> Result<Vec<Delivery>> {
    tasks::uuid(reminder_id, "id")?;
    let mut statement = connection.prepare_cached(
        "SELECT due_at, outcome, recorded_at FROM reminder_deliveries WHERE reminder_id = ?1
         ORDER BY recorded_at, due_at",
    )?;
    let rows = statement
        .query_map([reminder_id], |row| {
            Ok(Delivery {
                due_at: row.get(0)?,
                outcome: Outcome::parse(&row.get::<_, String>(1)?)?,
                recorded_at: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Earliest due instant of a scheduled or snoozed reminder.
pub fn next_due(connection: &Connection) -> Result<Option<i64>> {
    Ok(connection.query_row(
        "SELECT min(due_at) FROM reminders WHERE due_at IS NOT NULL",
        [],
        |row| row.get(0),
    )?)
}

pub fn preferences(connection: &Connection) -> Result<Preferences> {
    Ok(connection.query_row(
        "SELECT notifications_enabled, revision FROM reminder_preferences WHERE id = 1",
        [],
        |row| {
            Ok(Preferences {
                notifications_enabled: row.get(0)?,
                revision: row.get(1)?,
            })
        },
    )?)
}

// ---- Writes ----

pub fn create(
    connection: &mut Connection,
    new: NewReminder,
    now_ms: i64,
) -> Result<ReminderResult> {
    tasks::uuid(&new.id, "id")?;
    let resolved = resolve(&new.at)?;
    let note = note(&new.note)?;
    let links = [&new.task_id, &new.time_block_id, &new.calendar_event_id]
        .iter()
        .filter(|link| link.is_some())
        .count();
    if links > 1 {
        return Err(AppError::validation("link"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        // A retried create after a lost reply. Different content is a conflict.
        let same = existing.fire_at == resolved.fire_at
            && existing.task_id == new.task_id
            && existing.time_block_id == new.time_block_id
            && existing.calendar_event_id == new.calendar_event_id;
        if !same {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        transaction.commit()?;
        return Ok(ReminderResult {
            reminder: existing,
            changed: false,
        });
    }
    future(resolved.fire_at, now_ms)?;
    let linked_title = if let Some(task_id) = &new.task_id {
        tasks::uuid(task_id, "taskId")?;
        let task = tasks::get(&transaction, task_id)?.ok_or(AppError::validation("taskId"))?;
        Some(task.title)
    } else if let Some(block_id) = &new.time_block_id {
        tasks::uuid(block_id, "timeBlockId")?;
        let block =
            blocks::get(&transaction, block_id)?.ok_or(AppError::validation("timeBlockId"))?;
        Some(block.title)
    } else if let Some(event_id) = &new.calendar_event_id {
        tasks::uuid(event_id, "calendarEventId")?;
        let title: Option<String> = transaction
            .query_row(
                "SELECT title FROM calendar_events WHERE id = ?1",
                [event_id],
                |row| row.get(0),
            )
            .optional()?;
        Some(title.ok_or(AppError::validation("calendarEventId"))?)
    } else {
        None
    };
    let title = match (new.title.as_deref(), linked_title) {
        (Some(value), _) => title(value)?,
        (None, Some(linked)) => title(&truncate(&linked, 200))?,
        (None, None) => return Err(AppError::validation("title")),
    };
    transaction.execute(
        "INSERT INTO reminders (id, title, note, local_date, local_time, time_zone, fire_at,
             task_id, time_block_id, calendar_event_id, state, due_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'scheduled', ?7, ?11, ?11)",
        params![
            new.id,
            title,
            note,
            resolved.date,
            resolved.time,
            resolved.zone,
            resolved.fire_at,
            new.task_id,
            new.time_block_id,
            new.calendar_event_id,
            now_ms
        ],
    )?;
    let reminder = get(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(ReminderResult {
        reminder,
        changed: true,
    })
}

fn require_current(connection: &Connection, id: &str, expected: i64) -> Result<Reminder> {
    tasks::uuid(id, "id")?;
    let reminder = get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if reminder.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if reminder.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(reminder)
}

fn finish(
    transaction: rusqlite::Transaction<'_>,
    id: &str,
    changed: bool,
) -> Result<ReminderResult> {
    let reminder = get(&transaction, id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(ReminderResult { reminder, changed })
}

/// Edits title, note and fire time. A changed fire time reschedules the
/// reminder (from any state) and must be in the future.
pub fn edit(
    connection: &mut Connection,
    edit: ReminderEdit,
    now_ms: i64,
) -> Result<ReminderResult> {
    let title = title(&edit.title)?;
    let note = note(&edit.note)?;
    let resolved = resolve(&edit.at)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_current(&transaction, &edit.id, edit.expected_revision)?;
    let moved = current.fire_at != resolved.fire_at || current.time_zone != resolved.zone;
    if !moved && title == current.title && note == current.note {
        return finish(transaction, &edit.id, false);
    }
    if moved {
        future(resolved.fire_at, now_ms)?;
        transaction.execute(
            "UPDATE reminders SET title = ?2, note = ?3, local_date = ?4, local_time = ?5,
                 time_zone = ?6, fire_at = ?7, state = 'scheduled', due_at = ?7,
                 snoozed_until = NULL, dismissed_at = NULL, updated_at = ?8,
                 revision = revision + 1
             WHERE id = ?1",
            params![
                edit.id,
                title,
                note,
                resolved.date,
                resolved.time,
                resolved.zone,
                resolved.fire_at,
                now_ms
            ],
        )?;
    } else {
        transaction.execute(
            "UPDATE reminders SET title = ?2, note = ?3, updated_at = ?4, revision = revision + 1
             WHERE id = ?1",
            params![edit.id, title, note, now_ms],
        )?;
    }
    finish(transaction, &edit.id, true)
}

/// Snoozes for `minutes` from now. Works on upcoming, delivered and missed
/// reminders; a dismissed reminder is rescheduled by editing its time.
pub fn snooze(connection: &mut Connection, change: Snooze, now_ms: i64) -> Result<ReminderResult> {
    if !(1..=MAX_SNOOZE_MINUTES).contains(&change.minutes) {
        return Err(AppError::validation("minutes"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_current(&transaction, &change.id, change.expected_revision)?;
    if current.state == ReminderState::Dismissed {
        return Err(AppError::validation("state"));
    }
    let until = now_ms + i64::from(change.minutes) * 60_000;
    transaction.execute(
        "UPDATE reminders SET state = 'snoozed', due_at = ?2, snoozed_until = ?2, updated_at = ?3,
             revision = revision + 1
         WHERE id = ?1",
        params![change.id, until, now_ms],
    )?;
    finish(transaction, &change.id, true)
}

/// Dismisses (acknowledges) a reminder in any state. Dismissing twice is a
/// no-op.
pub fn dismiss(
    connection: &mut Connection,
    change: Dismiss,
    now_ms: i64,
) -> Result<ReminderResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tasks::uuid(&change.id, "id")?;
    let current = get(&transaction, &change.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.state == ReminderState::Dismissed {
        return finish(transaction, &change.id, false);
    }
    require_current(&transaction, &change.id, change.expected_revision)?;
    transaction.execute(
        "UPDATE reminders SET state = 'dismissed', due_at = NULL, snoozed_until = NULL,
             dismissed_at = ?2, updated_at = ?2, revision = revision + 1
         WHERE id = ?1",
        params![change.id, now_ms],
    )?;
    finish(transaction, &change.id, true)
}

/// Explicitly acknowledges every missed reminder. Returns how many.
pub fn acknowledge_missed(connection: &mut Connection, now_ms: i64) -> Result<usize> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let count = transaction.execute(
        "UPDATE reminders SET state = 'dismissed', dismissed_at = ?1, updated_at = ?1,
             revision = revision + 1
         WHERE state = 'missed' AND revision < ?2",
        params![now_ms, MAX_REVISION],
    )?;
    transaction.commit()?;
    Ok(count)
}

/// Permanently removes a reminder and its delivery log. Deleting a missing
/// reminder is a no-op.
pub fn delete(connection: &mut Connection, id: &str) -> Result<bool> {
    tasks::uuid(id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let removed = transaction.execute("DELETE FROM reminders WHERE id = ?1", [id])?;
    transaction.commit()?;
    Ok(removed > 0)
}

pub fn update_preferences(
    connection: &mut Connection,
    update: PreferencesUpdate,
) -> Result<(Preferences, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = preferences(&transaction)?;
    if current.revision != update.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.notifications_enabled == update.notifications_enabled {
        transaction.commit()?;
        return Ok((current, false));
    }
    if current.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    transaction.execute(
        "UPDATE reminder_preferences SET notifications_enabled = ?1, revision = revision + 1
         WHERE id = 1",
        [update.notifications_enabled],
    )?;
    let saved = preferences(&transaction)?;
    transaction.commit()?;
    Ok((saved, true))
}

// ---- Scheduler pass ----

/// Moves every reminder due at `now_ms` to delivered or missed in one
/// transaction and logs each due instant once. Notifications are the
/// caller's job, after this commits. Also the launch reconciliation: the
/// first pass finds everything that came due while Homebase was closed.
pub fn tick(connection: &mut Connection, now_ms: i64) -> Result<Tick> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let enabled = preferences(&transaction)?.notifications_enabled;
    let due: Vec<Reminder> = {
        let mut statement = transaction.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM reminders WHERE due_at IS NOT NULL AND due_at <= ?1
             ORDER BY due_at, id LIMIT 200"
        ))?;
        let rows = statement
            .query_map([now_ms], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let mut outcome = Tick {
        notifications_enabled: enabled,
        ..Tick::default()
    };
    for reminder in due {
        let Some(due_at) = reminder.due_at else {
            continue;
        };
        let Some(kind) = classify(due_at, now_ms) else {
            continue;
        };
        let (state, logged) = match kind {
            Due::Deliver => (
                ReminderState::Delivered,
                if enabled {
                    Outcome::Delivered
                } else {
                    Outcome::Suppressed
                },
            ),
            Due::Miss => (ReminderState::Missed, Outcome::Missed),
        };
        let fresh = transaction.execute(
            "INSERT INTO reminder_deliveries (id, reminder_id, due_at, outcome, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (reminder_id, due_at) DO NOTHING",
            params![
                Uuid::new_v4().to_string(),
                reminder.id,
                due_at,
                logged.as_str(),
                now_ms
            ],
        )? == 1;
        transaction.execute(
            "UPDATE reminders SET state = ?2, due_at = NULL, snoozed_until = NULL,
                 delivered_at = CASE WHEN ?2 = 'delivered' THEN ?3 ELSE delivered_at END,
                 updated_at = ?3, revision = revision + 1
             WHERE id = ?1 AND revision < ?4",
            params![reminder.id, state.as_str(), now_ms, MAX_REVISION],
        )?;
        if !fresh {
            // This due instant was already handled; never notify twice.
            continue;
        }
        let fired = Fired {
            reminder: get(&transaction, &reminder.id)?
                .ok_or(AppError::new(ErrorCode::Unexpected))?,
            due_at,
        };
        match kind {
            Due::Deliver => outcome.delivered.push(fired),
            Due::Miss => outcome.missed.push(fired),
        }
    }
    outcome.next_due = next_due(&transaction)?;
    transaction.commit()?;
    Ok(outcome)
}

/// Records that a native notification could not be shown.
pub fn record_failure(connection: &mut Connection, reminder_id: &str, due_at: i64) -> Result<()> {
    connection.execute(
        "UPDATE reminder_deliveries SET outcome = 'failed' WHERE reminder_id = ?1 AND due_at = ?2",
        params![reminder_id, due_at],
    )?;
    Ok(())
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(&format!("SELECT {COLUMNS} FROM reminders LIMIT 0"))?;
    connection.prepare(
        "SELECT id, reminder_id, due_at, outcome, recorded_at FROM reminder_deliveries LIMIT 0",
    )?;
    preferences(connection)?;
    Ok(())
}

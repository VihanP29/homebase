//! Focus sessions. At most one session is running or paused (enforced by a
//! partial unique index and checked first for a field-level error). Start is
//! idempotent by its client-generated id; every later change carries an
//! operation id, and a retried operation id returns the current session.
//!
//! State machine:
//! running --pause--> paused --resume--> running
//! running | paused --finish | stop--> completed
//! running | paused --skip--> skipped
//! A change to the state the session is already in is a no-op.

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Day, FocusDay, MAX_REVISION, TASK_SOURCE, VISIBLE};
use crate::{
    activity::{self, Activity, ActivityKind},
    schedule, tasks, time, AppError, ErrorCode, Result,
};

const MINUTE_MS: i64 = 60_000;
pub const MAX_PLANNED_MINUTES: u32 = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusMode {
    DeepWork,
    Pomodoro,
    ShortBreak,
    LongBreak,
}

impl FocusMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::DeepWork => "deep_work",
            Self::Pomodoro => "pomodoro",
            Self::ShortBreak => "short_break",
            Self::LongBreak => "long_break",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "deep_work" => Self::DeepWork,
            "pomodoro" => Self::Pomodoro,
            "short_break" => Self::ShortBreak,
            "long_break" => Self::LongBreak,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }

    /// Work modes count as actual time; breaks do not.
    pub fn is_work(self) -> bool {
        matches!(self, Self::DeepWork | Self::Pomodoro)
    }

    fn label(self) -> &'static str {
        match self {
            Self::DeepWork => "Deep work",
            Self::Pomodoro => "Focus",
            Self::ShortBreak => "Short break",
            Self::LongBreak => "Long break",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusState {
    Running,
    Paused,
    Completed,
    Skipped,
}

impl FocusState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Skipped => "skipped",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "running" => Self::Running,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "skipped" => Self::Skipped,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Running | Self::Paused)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSession {
    pub id: String,
    pub task_id: Option<String>,
    pub block_id: Option<String>,
    pub title: String,
    pub mode: FocusMode,
    pub planned_minutes: u32,
    pub state: FocusState,
    pub started_at: i64,
    pub paused_at: Option<i64>,
    pub paused_ms: i64,
    pub ended_at: Option<i64>,
    pub local_date: String,
    pub time_zone: String,
    pub note: String,
    pub revision: i64,
    /// Focused minutes so far (for an active session, as of the read).
    pub actual_minutes: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FocusStart {
    /// Client-generated so a retried start returns the same session.
    pub id: String,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub block_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub mode: FocusMode,
    pub planned_minutes: u32,
    pub time_zone: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusAction {
    Pause,
    Resume,
    /// The timer ran out: the end is capped at the planned length.
    Finish,
    /// Ended early (or late) by the user; counts the time spent.
    Stop,
    /// Abandoned; the time spent is still recorded but marked skipped.
    Skip,
}

impl FocusAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Finish => "finish",
            Self::Stop => "stop",
            Self::Skip => "skip",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FocusChange {
    pub id: String,
    pub operation_id: String,
    pub action: FocusAction,
    /// Outcome note, accepted with finish, stop and skip.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusResult {
    pub session: FocusSession,
    pub changed: bool,
}

pub(super) const COLUMNS: &str = "id, task_id, block_id, title, mode, planned_minutes, state, \
     started_at, paused_at, paused_ms, ended_at, local_date, time_zone, note, revision";

/// Focused milliseconds as of `now_ms`.
pub(super) fn focused_ms(session: &FocusSession, now_ms: i64) -> i64 {
    let end = session.ended_at.or(session.paused_at).unwrap_or(now_ms);
    (end - session.started_at - session.paused_ms).max(0)
}

fn row(row: &Row<'_>) -> rusqlite::Result<FocusSession> {
    Ok(FocusSession {
        id: row.get(0)?,
        task_id: row.get(1)?,
        block_id: row.get(2)?,
        title: row.get(3)?,
        mode: FocusMode::parse(&row.get::<_, String>(4)?)?,
        planned_minutes: row.get(5)?,
        state: FocusState::parse(&row.get::<_, String>(6)?)?,
        started_at: row.get(7)?,
        paused_at: row.get(8)?,
        paused_ms: row.get(9)?,
        ended_at: row.get(10)?,
        local_date: row.get(11)?,
        time_zone: row.get(12)?,
        note: row.get(13)?,
        revision: row.get(14)?,
        actual_minutes: 0,
    })
}

fn with_actual(mut session: FocusSession, now_ms: i64) -> FocusSession {
    session.actual_minutes = focused_ms(&session, now_ms) / MINUTE_MS;
    session
}

pub fn get(connection: &Connection, id: &str, now_ms: i64) -> Result<Option<FocusSession>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM focus_sessions WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?
        .map(|session| with_actual(session, now_ms)))
}

pub fn active(connection: &Connection, now_ms: i64) -> Result<Option<FocusSession>> {
    Ok(connection
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM focus_sessions WHERE state IN ('running', 'paused') LIMIT 1"
            ),
            [],
            row,
        )
        .optional()?
        .map(|session| with_actual(session, now_ms)))
}

/// The active session and the sessions started within the local day.
pub(super) fn for_day(connection: &Connection, day: &Day, now_ms: i64) -> Result<FocusDay> {
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM focus_sessions WHERE started_at >= ?1 AND started_at < ?2
         ORDER BY started_at DESC, id"
    ))?;
    let sessions = statement
        .query_map(params![day.range.start_ms, day.range.end_ms], row)?
        .map(|session| session.map(|session| with_actual(session, now_ms)))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(FocusDay {
        active: active(connection, now_ms)?,
        sessions,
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
    Ok(value.trim().to_owned())
}

fn log(
    transaction: &Transaction<'_>,
    operation_id: &str,
    session_id: &str,
    action: &str,
    now_ms: i64,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO focus_session_events (operation_id, session_id, action, occurred_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![operation_id, session_id, action, now_ms],
    )?;
    Ok(())
}

pub fn start(connection: &mut Connection, start: FocusStart, now_ms: i64) -> Result<FocusResult> {
    tasks::uuid(&start.id, "id")?;
    if !(1..=MAX_PLANNED_MINUTES).contains(&start.planned_minutes) {
        return Err(AppError::validation("plannedMinutes"));
    }
    let zone = time::zone(&start.time_zone, "timeZone")?;
    let explicit_title = start.title.as_deref().map(title).transpose()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &start.id, now_ms)? {
        // A retried start after a lost reply. Different content is a conflict.
        let same = existing.mode == start.mode
            && existing.planned_minutes == start.planned_minutes
            && (start.task_id.is_none() || existing.task_id == start.task_id)
            && (start.block_id.is_none() || existing.block_id == start.block_id);
        if !same {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        transaction.commit()?;
        return Ok(FocusResult {
            session: existing,
            changed: false,
        });
    }
    if active(&transaction, now_ms)?.is_some() {
        return Err(AppError {
            field: Some("activeSession"),
            ..AppError::new(ErrorCode::Conflict)
        });
    }
    let block = match &start.block_id {
        Some(id) => {
            tasks::uuid(id, "blockId")?;
            Some(schedule::get(&transaction, id)?.ok_or(AppError::validation("blockId"))?)
        }
        None => None,
    };
    let task_id = start
        .task_id
        .clone()
        .or_else(|| block.as_ref().and_then(|block| block.task_id.clone()));
    let task_title = match &task_id {
        Some(id) => {
            tasks::uuid(id, "taskId")?;
            Some(
                transaction
                    .query_row(
                        &format!("SELECT t.title FROM {TASK_SOURCE} WHERE t.id = ?1 AND {VISIBLE}"),
                        [id],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?
                    .ok_or(AppError::validation("taskId"))?,
            )
        }
        None => None,
    };
    let title = explicit_title
        .or(task_title)
        .or_else(|| block.as_ref().map(|block| block.title.clone()))
        .unwrap_or_else(|| start.mode.label().to_owned());
    let title = self::title(&title.chars().take(200).collect::<String>())?;
    let (local_date, _) = time::to_local(now_ms, &zone)?;
    transaction.execute(
        "INSERT INTO focus_sessions (id, task_id, block_id, title, mode, planned_minutes, state,
             started_at, local_date, time_zone, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'running', ?7, ?8, ?9, ?7, ?7)",
        params![
            start.id,
            task_id,
            start.block_id,
            title,
            start.mode.as_str(),
            start.planned_minutes,
            now_ms,
            time::format_date(local_date),
            start.time_zone,
        ],
    )?;
    log(&transaction, &start.id, &start.id, "start", now_ms)?;
    let session =
        get(&transaction, &start.id, now_ms)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(FocusResult {
        session,
        changed: true,
    })
}

pub fn change(
    connection: &mut Connection,
    change: FocusChange,
    now_ms: i64,
) -> Result<FocusResult> {
    tasks::uuid(&change.id, "id")?;
    tasks::uuid(&change.operation_id, "operationId")?;
    let note = change.note.as_deref().map(note).transpose()?;
    if note.is_some() && matches!(change.action, FocusAction::Pause | FocusAction::Resume) {
        return Err(AppError::validation("note"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current =
        get(&transaction, &change.id, now_ms)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    let previous: Option<(String, String)> = transaction
        .query_row(
            "SELECT session_id, action FROM focus_session_events WHERE operation_id = ?1",
            [&change.operation_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((session_id, action)) = previous {
        // A retried operation: report the current state without changes.
        if session_id != change.id || action != change.action.as_str() {
            return Err(AppError::validation("operationId"));
        }
        transaction.commit()?;
        return Ok(FocusResult {
            session: current,
            changed: false,
        });
    }
    if current.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    use FocusAction as A;
    use FocusState as S;
    let changed = match (current.state, change.action) {
        // Already in the requested state: nothing to record.
        (S::Paused, A::Pause) | (S::Running, A::Resume) => false,
        (S::Running, A::Pause) => {
            transaction.execute(
                "UPDATE focus_sessions SET state = 'paused', paused_at = ?2, updated_at = ?2,
                     revision = revision + 1 WHERE id = ?1",
                params![change.id, now_ms.max(current.started_at)],
            )?;
            true
        }
        (S::Paused, A::Resume) => {
            let paused_at = current.paused_at.unwrap_or(now_ms);
            transaction.execute(
                "UPDATE focus_sessions SET state = 'running', paused_at = NULL,
                     paused_ms = paused_ms + ?2, updated_at = ?3, revision = revision + 1
                 WHERE id = ?1",
                params![change.id, (now_ms - paused_at).max(0), now_ms],
            )?;
            true
        }
        (S::Running | S::Paused, A::Finish | A::Stop | A::Skip) => {
            let open_pause = current
                .paused_at
                .map_or(0, |paused_at| (now_ms - paused_at).max(0));
            let paused_ms = current.paused_ms + open_pause;
            let mut ended_at = now_ms.max(current.started_at + paused_ms);
            if change.action == A::Finish {
                let planned_end =
                    current.started_at + paused_ms + i64::from(current.planned_minutes) * MINUTE_MS;
                ended_at = ended_at.min(planned_end);
            }
            let state = if change.action == A::Skip {
                S::Skipped
            } else {
                S::Completed
            };
            transaction.execute(
                "UPDATE focus_sessions SET state = ?2, paused_at = NULL, paused_ms = ?3,
                     ended_at = ?4, note = coalesce(?5, note), updated_at = ?6,
                     revision = revision + 1
                 WHERE id = ?1",
                params![change.id, state.as_str(), paused_ms, ended_at, note, now_ms],
            )?;
            if state == S::Completed && current.mode.is_work() {
                record_completion(&transaction, &current, now_ms)?;
            }
            true
        }
        // A finished session cannot change state.
        (S::Completed | S::Skipped, _) => return Err(AppError::new(ErrorCode::Conflict)),
    };
    if changed {
        log(
            &transaction,
            &change.operation_id,
            &change.id,
            change.action.as_str(),
            now_ms,
        )?;
    }
    let session =
        get(&transaction, &change.id, now_ms)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(FocusResult { session, changed })
}

fn record_completion(
    transaction: &Transaction<'_>,
    session: &FocusSession,
    now_ms: i64,
) -> Result<()> {
    let area_id: Option<String> = match &session.task_id {
        Some(task_id) => transaction
            .query_row(
                "SELECT l.area_id FROM tasks t JOIN task_lists l ON l.id = t.list_id WHERE t.id = ?1",
                [task_id],
                |row| row.get(0),
            )
            .optional()?,
        None => None,
    };
    let entity_id = Uuid::parse_str(&session.id).map_err(|_| AppError::validation("id"))?;
    activity::record(
        transaction,
        Activity {
            kind: ActivityKind::FocusCompleted,
            entity_id,
            area_id: area_id.and_then(|id| Uuid::parse_str(&id).ok()),
            occurred_at_ms: now_ms,
            operation_id: Some(entity_id),
        },
    )?;
    Ok(())
}

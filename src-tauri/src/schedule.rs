//! Time blocks (lead-owned M2 shared contract, migration `009_schedule.sql`).
//!
//! A block is planned time on a local date in a zone. The Planner creates and
//! edits blocks, the Calendar draws them and may drag tasks onto it, and Home
//! itinerary widgets read them. All of them go through this module.
//!
//! Policy (ADR-033):
//! - Placing a task block sets the task's planned date to the block's local
//!   date and clears Someday. The due date is never changed.
//! - Overlaps are warnings returned to the caller, never rejections.
//! - Only open, unarchived tasks can be scheduled.

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::{
    tasks,
    time::{self, Interval},
    AppError, ErrorCode, Result,
};

pub const MAX_RANGE_DAYS: i64 = 62;
const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Task,
    Focus,
    Personal,
    Routine,
    Break,
}

impl BlockKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Focus => "focus",
            Self::Personal => "personal",
            Self::Routine => "routine",
            Self::Break => "break",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "task" => Self::Task,
            "focus" => Self::Focus,
            "personal" => Self::Personal,
            "routine" => Self::Routine,
            "break" => Self::Break,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockStatus {
    #[default]
    Planned,
    Done,
    Skipped,
}

impl BlockStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Done => "done",
            Self::Skipped => "skipped",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Ok(match value {
            "planned" => Self::Planned,
            "done" => Self::Done,
            "skipped" => Self::Skipped,
            _ => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeBlock {
    pub id: String,
    pub title: String,
    pub task_id: Option<String>,
    pub area_id: Option<String>,
    pub kind: BlockKind,
    pub start_ms: i64,
    pub end_ms: i64,
    pub time_zone: String,
    pub local_date: String,
    pub start_time: String,
    pub duration_minutes: u32,
    pub notes: String,
    pub status: BlockStatus,
    pub revision: i64,
}

/// Local wall-clock placement shared by create and reschedule.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Placement {
    pub date: String,
    /// `HH:MM` local time.
    pub start_time: String,
    pub duration_minutes: u32,
    /// IANA zone, normally the system zone reported by the client.
    pub time_zone: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBlock {
    /// Client-generated so a retried create returns the same block.
    pub id: String,
    /// Defaults to the task's title for task blocks.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
    /// Defaults to the task's area for task blocks.
    #[serde(default)]
    pub area_id: Option<String>,
    pub kind: BlockKind,
    #[serde(flatten)]
    pub placement: Placement,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub area_id: Option<String>,
    pub kind: BlockKind,
    pub notes: String,
    pub status: BlockStatus,
}

/// Move or resize (drag, keyboard, or intentional rescheduling).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reschedule {
    pub id: String,
    pub expected_revision: i64,
    #[serde(flatten)]
    pub placement: Placement,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RangeQuery {
    /// First local date, inclusive.
    pub from: String,
    /// Last local date, exclusive.
    pub to: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockResult {
    pub block: TimeBlock,
    /// Other blocks that overlap this one (a warning, not a rejection).
    pub conflicts: Vec<String>,
    /// Whether this call changed anything (false for a pure retry).
    pub changed: bool,
    /// Whether the linked task's planned date changed.
    pub task_changed: bool,
}

const COLUMNS: &str = "id, title, task_id, area_id, kind, start_ms, end_ms, time_zone, \
     local_date, start_time, duration_minutes, notes, status, revision";

fn row(row: &Row<'_>) -> rusqlite::Result<TimeBlock> {
    Ok(TimeBlock {
        id: row.get(0)?,
        title: row.get(1)?,
        task_id: row.get(2)?,
        area_id: row.get(3)?,
        kind: BlockKind::parse(&row.get::<_, String>(4)?)?,
        start_ms: row.get(5)?,
        end_ms: row.get(6)?,
        time_zone: row.get(7)?,
        local_date: row.get(8)?,
        start_time: row.get(9)?,
        duration_minutes: row.get(10)?,
        notes: row.get(11)?,
        status: BlockStatus::parse(&row.get::<_, String>(12)?)?,
        revision: row.get(13)?,
    })
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<TimeBlock>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM time_blocks WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?)
}

struct Resolved {
    interval: Interval,
    date: String,
    start_time: String,
    duration: u32,
    zone: String,
}

fn resolve(placement: &Placement) -> Result<Resolved> {
    let date = time::date(&placement.date, "date")?;
    let start = time::wall_time(&placement.start_time, "startTime")?;
    if !(5..=1440).contains(&placement.duration_minutes) {
        return Err(AppError::validation("durationMinutes"));
    }
    let zone = time::zone(&placement.time_zone, "timeZone")?;
    let start_ms = time::to_instant(date, start, &zone)?;
    let end_ms = start_ms + i64::from(placement.duration_minutes) * 60_000;
    // Stored local fields describe the resolved start (a time in a DST gap
    // is stored as the shifted wall time actually shown to the user).
    let (local_date, local_time) = time::to_local(start_ms, &zone)?;
    Ok(Resolved {
        interval: Interval::new(start_ms, end_ms)?,
        date: time::format_date(local_date),
        start_time: time::format_time(local_time),
        duration: placement.duration_minutes,
        zone: placement.time_zone.clone(),
    })
}

fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

fn notes(value: &str) -> Result<String> {
    if value.chars().count() > 10_000 {
        return Err(AppError::validation("notes"));
    }
    Ok(value.to_owned())
}

fn area(connection: &Connection, id: Option<&str>) -> Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    tasks::uuid(id, "areaId")?;
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM areas WHERE id = ?1 AND archived_at IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if exists {
        Ok(Some(id.to_owned()))
    } else {
        Err(AppError::validation("areaId"))
    }
}

/// Title and area of an open, unarchived task.
fn schedulable_task(connection: &Connection, id: &str) -> Result<(String, Option<String>)> {
    tasks::uuid(id, "taskId")?;
    connection
        .query_row(
            "SELECT t.title, l.area_id FROM tasks t JOIN task_lists l ON l.id = t.list_id
             WHERE t.id = ?1 AND t.status = 'open' AND t.archived_at IS NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(AppError::validation("taskId"))
}

/// Sets the linked task's planned date to the block's date. Never touches
/// the due date. Returns whether the task changed.
fn plan_task(
    transaction: &Transaction<'_>,
    task_id: &str,
    date: &str,
    now_ms: i64,
) -> Result<bool> {
    let changed = transaction.execute(
        "UPDATE tasks SET planned_date = ?1, someday = 0, updated_at = ?2, revision = revision + 1
         WHERE id = ?3 AND status = 'open' AND archived_at IS NULL
           AND (planned_date IS NOT ?1 OR someday <> 0) AND revision < ?4",
        params![date, now_ms, task_id, MAX_REVISION],
    )?;
    Ok(changed > 0)
}

/// Ids of other blocks overlapping `interval` (skipped blocks ignored).
pub fn conflicts(connection: &Connection, interval: Interval, except: &str) -> Result<Vec<String>> {
    let mut statement = connection.prepare_cached(
        "SELECT id FROM time_blocks
         WHERE start_ms < ?2 AND end_ms > ?1 AND id <> ?3 AND status <> 'skipped'
         ORDER BY start_ms, id",
    )?;
    let ids = statement
        .query_map(params![interval.start_ms, interval.end_ms, except], |row| {
            row.get(0)
        })?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

fn result(
    transaction: &Transaction<'_>,
    id: &str,
    changed: bool,
    task_changed: bool,
) -> Result<BlockResult> {
    let block = get(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    let interval = Interval::new(block.start_ms, block.end_ms)?;
    let conflicts = conflicts(transaction, interval, id)?;
    Ok(BlockResult {
        block,
        conflicts,
        changed,
        task_changed,
    })
}

/// Blocks overlapping local dates `[from, to)` in a zone, ordered by start.
pub fn list(connection: &Connection, query: &RangeQuery) -> Result<Vec<TimeBlock>> {
    let zone = time::zone(&query.time_zone, "timeZone")?;
    let from = time::date(&query.from, "from")?;
    let to = time::date(&query.to, "to")?;
    if to <= from || time::add_days(from, MAX_RANGE_DAYS)? < to {
        return Err(AppError::validation("to"));
    }
    let range = time::day_range(from, to, &zone)?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM time_blocks WHERE start_ms < ?2 AND end_ms > ?1 ORDER BY start_ms, id"
    ))?;
    let blocks = statement
        .query_map(params![range.start_ms, range.end_ms], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(blocks)
}

/// Blocks linked to a task, ordered by start (task inspector, planner).
pub fn for_task(connection: &Connection, task_id: &str) -> Result<Vec<TimeBlock>> {
    tasks::uuid(task_id, "taskId")?;
    let mut statement = connection.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM time_blocks WHERE task_id = ?1 ORDER BY start_ms, id"
    ))?;
    let blocks = statement
        .query_map([task_id], row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(blocks)
}

pub fn create(connection: &mut Connection, new: NewBlock, now_ms: i64) -> Result<BlockResult> {
    tasks::uuid(&new.id, "id")?;
    let resolved = resolve(&new.placement)?;
    let notes = notes(&new.notes)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        // A retried create after a lost reply. Different content is a conflict.
        let same = existing.task_id == new.task_id
            && existing.kind == new.kind
            && existing.start_ms == resolved.interval.start_ms
            && existing.duration_minutes == resolved.duration;
        if !same {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let outcome = result(&transaction, &new.id, false, false)?;
        transaction.commit()?;
        return Ok(outcome);
    }
    let (title, area_id) = match &new.task_id {
        Some(task_id) => {
            let (task_title, task_area) = schedulable_task(&transaction, task_id)?;
            let title = match new.title.as_deref() {
                Some(value) => self::title(value)?,
                None => task_title,
            };
            let area_id = match new.area_id.as_deref() {
                Some(value) => area(&transaction, Some(value))?,
                None => task_area,
            };
            (title, area_id)
        }
        None => {
            if new.kind == BlockKind::Task {
                return Err(AppError::validation("taskId"));
            }
            let title = self::title(new.title.as_deref().unwrap_or(""))?;
            (title, area(&transaction, new.area_id.as_deref())?)
        }
    };
    transaction.execute(
        "INSERT INTO time_blocks (id, title, task_id, area_id, kind, start_ms, end_ms, time_zone,
             local_date, start_time, duration_minutes, notes, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'planned', ?13, ?13)",
        params![
            new.id,
            title,
            new.task_id,
            area_id,
            new.kind.as_str(),
            resolved.interval.start_ms,
            resolved.interval.end_ms,
            resolved.zone,
            resolved.date,
            resolved.start_time,
            resolved.duration,
            notes,
            now_ms,
        ],
    )?;
    let task_changed = match &new.task_id {
        Some(task_id) => plan_task(&transaction, task_id, &resolved.date, now_ms)?,
        None => false,
    };
    let outcome = result(&transaction, &new.id, true, task_changed)?;
    transaction.commit()?;
    Ok(outcome)
}

fn require_current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<TimeBlock> {
    tasks::uuid(id, "id")?;
    let block = get(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if block.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if block.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(block)
}

pub fn edit(connection: &mut Connection, edit: BlockEdit, now_ms: i64) -> Result<BlockResult> {
    let title = title(&edit.title)?;
    let notes = notes(&edit.notes)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_current(&transaction, &edit.id, edit.expected_revision)?;
    if edit.kind == BlockKind::Task && current.task_id.is_none() {
        return Err(AppError::validation("kind"));
    }
    let area_id = if edit.area_id == current.area_id {
        current.area_id.clone()
    } else {
        area(&transaction, edit.area_id.as_deref())?
    };
    let unchanged = title == current.title
        && area_id == current.area_id
        && edit.kind == current.kind
        && notes == current.notes
        && edit.status == current.status;
    if unchanged {
        let outcome = result(&transaction, &edit.id, false, false)?;
        transaction.commit()?;
        return Ok(outcome);
    }
    transaction.execute(
        "UPDATE time_blocks SET title = ?1, area_id = ?2, kind = ?3, notes = ?4, status = ?5,
             updated_at = ?6, revision = revision + 1
         WHERE id = ?7",
        params![
            title,
            area_id,
            edit.kind.as_str(),
            notes,
            edit.status.as_str(),
            now_ms,
            edit.id
        ],
    )?;
    let outcome = result(&transaction, &edit.id, true, false)?;
    transaction.commit()?;
    Ok(outcome)
}

pub fn reschedule(
    connection: &mut Connection,
    change: Reschedule,
    now_ms: i64,
) -> Result<BlockResult> {
    let resolved = resolve(&change.placement)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = require_current(&transaction, &change.id, change.expected_revision)?;
    let unchanged = current.start_ms == resolved.interval.start_ms
        && current.end_ms == resolved.interval.end_ms
        && current.time_zone == resolved.zone;
    if unchanged {
        let outcome = result(&transaction, &change.id, false, false)?;
        transaction.commit()?;
        return Ok(outcome);
    }
    transaction.execute(
        "UPDATE time_blocks SET start_ms = ?1, end_ms = ?2, time_zone = ?3, local_date = ?4,
             start_time = ?5, duration_minutes = ?6, updated_at = ?7, revision = revision + 1
         WHERE id = ?8",
        params![
            resolved.interval.start_ms,
            resolved.interval.end_ms,
            resolved.zone,
            resolved.date,
            resolved.start_time,
            resolved.duration,
            now_ms,
            change.id
        ],
    )?;
    let task_changed = match (&current.task_id, current.status) {
        (Some(task_id), BlockStatus::Planned) if current.local_date != resolved.date => {
            plan_task(&transaction, task_id, &resolved.date, now_ms)?
        }
        _ => false,
    };
    let outcome = result(&transaction, &change.id, true, task_changed)?;
    transaction.commit()?;
    Ok(outcome)
}

/// Removes a block. The linked task keeps its planned date: unplanning a
/// task is an explicit task edit. Deleting a missing block is a no-op.
pub fn delete(connection: &mut Connection, id: &str) -> Result<bool> {
    tasks::uuid(id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let removed = transaction.execute("DELETE FROM time_blocks WHERE id = ?1", [id])?;
    transaction.commit()?;
    Ok(removed > 0)
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(&format!(
        "SELECT {COLUMNS}, created_at, updated_at FROM time_blocks LIMIT 0"
    ))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Profile;
    use serde_json::json;
    use uuid::Uuid;

    const NOW: i64 = 1_800_000_000_000;
    const TZ: &str = "America/New_York";

    fn id() -> String {
        Uuid::new_v4().to_string()
    }

    fn setup() -> (tempfile::TempDir, Connection) {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let connection = profile.open().unwrap();
        (temp, connection)
    }

    fn task(connection: &mut Connection, due: &str) -> tasks::Task {
        let new: tasks::NewTask = serde_json::from_value(json!({
            "id": id(), "title": "Finish HW6", "dueDate": due,
        }))
        .unwrap();
        tasks::create(connection, new, NOW).unwrap().0
    }

    fn placement(date: &str, start: &str, minutes: u32) -> Placement {
        Placement {
            date: date.into(),
            start_time: start.into(),
            duration_minutes: minutes,
            time_zone: TZ.into(),
        }
    }

    fn block_for(task_id: Option<String>, kind: BlockKind, at: Placement) -> NewBlock {
        NewBlock {
            id: id(),
            title: task_id.is_none().then(|| "Gym".into()),
            task_id,
            area_id: None,
            kind,
            placement: at,
            notes: String::new(),
        }
    }

    #[test]
    fn scheduling_sets_planned_date_and_keeps_due_date() {
        let (_temp, mut db) = setup();
        // Due Friday 2027-01-15, scheduled Wednesday 2027-01-13.
        let task = task(&mut db, "2027-01-15");
        let new = block_for(
            Some(task.id.clone()),
            BlockKind::Task,
            placement("2027-01-13", "10:30", 90),
        );
        let new_id = new.id.clone();
        let created = create(&mut db, new, NOW + 1).unwrap();
        assert!(created.changed && created.task_changed);
        assert_eq!(created.block.title, "Finish HW6");
        let after = tasks::require(&db, &task.id).unwrap();
        assert_eq!(after.due_date.as_deref(), Some("2027-01-15"));
        assert_eq!(after.planned_date.as_deref(), Some("2027-01-13"));

        // A retry returns the same block without changes.
        let mut retry = block_for(
            Some(task.id.clone()),
            BlockKind::Task,
            placement("2027-01-13", "10:30", 90),
        );
        retry.id = new_id.clone();
        assert!(!create(&mut db, retry, NOW + 2).unwrap().changed);

        // Moving to Thursday moves the planned date, not the due date.
        let moved = reschedule(
            &mut db,
            Reschedule {
                id: new_id.clone(),
                expected_revision: created.block.revision,
                placement: placement("2027-01-14", "09:00", 60),
            },
            NOW + 3,
        )
        .unwrap();
        assert!(moved.task_changed);
        let after = tasks::require(&db, &task.id).unwrap();
        assert_eq!(after.planned_date.as_deref(), Some("2027-01-14"));
        assert_eq!(after.due_date.as_deref(), Some("2027-01-15"));

        // A stale revision is rejected.
        let stale = reschedule(
            &mut db,
            Reschedule {
                id: new_id,
                expected_revision: created.block.revision,
                placement: placement("2027-01-14", "11:00", 60),
            },
            NOW + 4,
        );
        assert_eq!(stale.unwrap_err().code, ErrorCode::Conflict);
    }

    #[test]
    fn overlaps_are_reported_and_ranges_follow_local_days() {
        let (_temp, mut db) = setup();
        let a = create(
            &mut db,
            block_for(
                None,
                BlockKind::Personal,
                placement("2027-03-14", "09:00", 60),
            ),
            NOW,
        )
        .unwrap();
        let b = create(
            &mut db,
            block_for(
                None,
                BlockKind::Routine,
                placement("2027-03-14", "09:30", 60),
            ),
            NOW,
        )
        .unwrap();
        let c = create(
            &mut db,
            block_for(None, BlockKind::Break, placement("2027-03-14", "10:30", 30)),
            NOW,
        )
        .unwrap();
        assert_eq!(b.conflicts, vec![a.block.id.clone()]);
        assert!(
            c.conflicts.is_empty(),
            "half-open: 10:30 touches 10:30 without overlap"
        );

        // A block in the DST gap moves forward and keeps its duration.
        let gap = create(
            &mut db,
            block_for(None, BlockKind::Focus, placement("2027-03-14", "02:30", 60)),
            NOW,
        )
        .unwrap();
        assert_eq!(gap.block.start_time, "03:30");
        assert_eq!(gap.block.end_ms - gap.block.start_ms, 3_600_000);

        let day = |from: &str, to: &str| RangeQuery {
            from: from.into(),
            to: to.into(),
            time_zone: TZ.into(),
        };
        assert_eq!(
            list(&db, &day("2027-03-14", "2027-03-15")).unwrap().len(),
            4
        );
        assert!(list(&db, &day("2027-03-15", "2027-03-16"))
            .unwrap()
            .is_empty());
        assert!(list(&db, &day("2027-03-15", "2027-03-14")).is_err());
        assert!(
            list(&db, &day("2027-01-01", "2027-06-01")).is_err(),
            "range is bounded"
        );
    }

    #[test]
    fn rejects_invalid_blocks_and_completed_tasks() {
        let (_temp, mut db) = setup();
        let mut bad = block_for(None, BlockKind::Task, placement("2027-01-13", "10:00", 30));
        assert_eq!(create(&mut db, bad, NOW).unwrap_err().field, Some("taskId"));
        bad = block_for(
            None,
            BlockKind::Personal,
            placement("2027-01-13", "25:00", 30),
        );
        assert_eq!(
            create(&mut db, bad, NOW).unwrap_err().field,
            Some("startTime")
        );
        bad = block_for(
            None,
            BlockKind::Personal,
            placement("2027-01-13", "10:00", 2),
        );
        assert_eq!(
            create(&mut db, bad, NOW).unwrap_err().field,
            Some("durationMinutes")
        );
        let mut zone = placement("2027-01-13", "10:00", 30);
        zone.time_zone = "Nowhere/City".into();
        assert_eq!(
            create(&mut db, block_for(None, BlockKind::Personal, zone), NOW)
                .unwrap_err()
                .field,
            Some("timeZone")
        );

        let task = task(&mut db, "2027-01-15");
        tasks::set_status(
            &mut db,
            tasks::StatusChange {
                id: task.id.clone(),
                status: tasks::Status::Completed,
                operation_id: id(),
            },
            NOW,
        )
        .unwrap();
        let done = block_for(
            Some(task.id),
            BlockKind::Task,
            placement("2027-01-13", "10:00", 30),
        );
        assert_eq!(
            create(&mut db, done, NOW).unwrap_err().field,
            Some("taskId")
        );
    }

    #[test]
    fn deleting_a_task_keeps_its_block_and_deleting_a_block_keeps_the_plan() {
        let (_temp, mut db) = setup();
        let task = task(&mut db, "2027-01-15");
        let created = create(
            &mut db,
            block_for(
                Some(task.id.clone()),
                BlockKind::Task,
                placement("2027-01-13", "10:00", 30),
            ),
            NOW,
        )
        .unwrap();
        assert_eq!(for_task(&db, &task.id).unwrap().len(), 1);
        assert!(delete(&mut db, &created.block.id).unwrap());
        assert!(!delete(&mut db, &created.block.id).unwrap());
        assert_eq!(
            tasks::require(&db, &task.id)
                .unwrap()
                .planned_date
                .as_deref(),
            Some("2027-01-13")
        );

        let again = create(
            &mut db,
            block_for(
                Some(task.id.clone()),
                BlockKind::Task,
                placement("2027-01-13", "11:00", 30),
            ),
            NOW,
        )
        .unwrap();
        db.execute("DELETE FROM tasks WHERE id = ?1", [&task.id])
            .unwrap();
        let kept = get(&db, &again.block.id).unwrap().unwrap();
        assert_eq!(kept.task_id, None);
        assert_eq!(kept.title, "Finish HW6");
    }
}

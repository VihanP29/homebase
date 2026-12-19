//! Habit writes and history. Edits, pauses and archives check a revision;
//! creates take a client id. Logging sets one local day's count and is
//! idempotent; logs are separate rows, so they never conflict with an edit.
//! After every committed change the habit's reminder is rolled forward
//! (best effort: a failure is retried by the next roll-forward).

use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::Serialize;
use uuid::Uuid;

use super::{
    evaluate::{self, DayStatus},
    evaluated, habit_record, local_today, long_text, remind, require_area, require_habit, title,
    ArchiveChange, DayCell, DayLog, DayUnlog, Frequency, Habit, HabitEdit, HabitState,
    HistoryRequest, NewHabit, PauseChange, MAX_HABIT_DESCRIPTION_CHARS, MAX_HISTORY_DAYS,
    MAX_TARGET_COUNT,
};
use crate::{capture::bump_guard, tasks::uuid, time, AppError, ErrorCode, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HabitResult {
    pub habit: Habit,
    /// Whether this call changed the habit or its logs (false for a retry).
    pub changed: bool,
    /// Whether a habit reminder was created or removed.
    pub reminders_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekCell {
    /// Monday.
    pub week_start: String,
    pub count: i64,
    /// Days (or, for a weekly habit, completions) the rule asked for so far,
    /// leaving out paused days and days before the habit existed.
    pub asked: i64,
    /// Of those, how many were reached.
    pub reached: i64,
    pub paused_days: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HabitHistory {
    pub habit_id: String,
    pub from: String,
    pub to: String,
    pub today: String,
    /// One cell per day from `from` to `to`, inclusive.
    pub days: Vec<DayCell>,
    /// Every week overlapping the range, oldest first.
    pub weeks: Vec<WeekCell>,
    /// Logged days and completions inside the range.
    pub logged_days: i64,
    pub total_count: i64,
}

struct Valid {
    name: String,
    description: String,
    target_count: i64,
    weekdays: i64,
    timezone: String,
    reminder_time: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn validate(
    name: &str,
    description: &str,
    frequency: Frequency,
    target_count: i64,
    weekdays: i64,
    timezone: &str,
    reminder_time: Option<&str>,
) -> Result<Valid> {
    let name = title(name, "name")?;
    let description = long_text(description, MAX_HABIT_DESCRIPTION_CHARS, "description")?;
    if !(1..=MAX_TARGET_COUNT).contains(&target_count) {
        return Err(AppError::validation("targetCount"));
    }
    // A weekly target can never exceed the days in a week times the daily cap.
    if frequency == Frequency::Weekly && target_count > 7 * MAX_TARGET_COUNT {
        return Err(AppError::validation("targetCount"));
    }
    if !evaluate::valid_mask(weekdays) {
        return Err(AppError::validation("weekdays"));
    }
    time::zone(timezone, "timezone")?;
    let reminder_time = match reminder_time.map(str::trim) {
        None | Some("") => None,
        Some(value) => Some(time::format_time(time::wall_time(value, "reminderTime")?)),
    };
    Ok(Valid {
        name,
        description,
        target_count,
        // Only chosen-weekday habits use the mask; the others keep every day.
        weekdays: if frequency == Frequency::Days {
            weekdays
        } else {
            127
        },
        timezone: timezone.to_owned(),
        reminder_time,
    })
}

/// Rolls the habit's reminder forward after a commit (best effort).
fn finish(
    connection: &mut Connection,
    id: &str,
    changed: bool,
    now_ms: i64,
) -> Result<HabitResult> {
    let reminders_changed = remind::sync_habit(connection, id, now_ms).unwrap_or(false);
    Ok(HabitResult {
        habit: require_habit(connection, id, now_ms)?,
        changed,
        reminders_changed,
    })
}

pub fn create_habit(
    connection: &mut Connection,
    new: NewHabit,
    now_ms: i64,
) -> Result<HabitResult> {
    uuid(&new.id, "id")?;
    let valid = validate(
        &new.name,
        &new.description,
        new.frequency,
        new.target_count,
        new.weekdays,
        &new.timezone,
        new.reminder_time.as_deref(),
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = habit_record(&transaction, &new.id)? {
        // A retried create after a lost reply; other content is a conflict.
        drop(transaction);
        return if existing.name == valid.name && existing.frequency == new.frequency {
            finish(connection, &new.id, false, now_ms)
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    require_area(&transaction, new.area_id.as_deref())?;
    let sort_order: i64 = transaction.query_row(
        "SELECT coalesce(max(sort_order), 0) + 1 FROM habits",
        [],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO habits (id, name, description, area_id, frequency, target_count,
             weekdays_mask, timezone, show_streak, reminder_time, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        params![
            new.id,
            valid.name,
            valid.description,
            new.area_id,
            new.frequency.as_str(),
            valid.target_count,
            valid.weekdays,
            valid.timezone,
            new.show_streak,
            valid.reminder_time,
            sort_order,
            now_ms
        ],
    )?;
    transaction.commit()?;
    finish(connection, &new.id, true, now_ms)
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Habit> {
    uuid(id, "id")?;
    let habit = habit_record(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if habit.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(habit.revision)?;
    Ok(habit)
}

/// An archived habit is read-only until restored.
fn writable(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Habit> {
    let habit = current(transaction, id, expected)?;
    if habit.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(habit)
}

pub fn edit_habit(
    connection: &mut Connection,
    edit: HabitEdit,
    now_ms: i64,
) -> Result<HabitResult> {
    uuid(&edit.id, "id")?;
    let valid = validate(
        &edit.name,
        &edit.description,
        edit.frequency,
        edit.target_count,
        edit.weekdays,
        &edit.timezone,
        edit.reminder_time.as_deref(),
    )?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let habit = writable(&transaction, &edit.id, edit.expected_revision)?;
    if edit.area_id != habit.area_id {
        require_area(&transaction, edit.area_id.as_deref())?;
    }
    let changed = habit.name != valid.name
        || habit.description != valid.description
        || habit.area_id != edit.area_id
        || habit.frequency != edit.frequency
        || habit.target_count != valid.target_count
        || i64::from(habit.weekdays) != valid.weekdays
        || habit.timezone != valid.timezone
        || habit.show_streak != edit.show_streak
        || habit.reminder_time != valid.reminder_time;
    if !changed {
        drop(transaction);
        return finish(connection, &edit.id, false, now_ms);
    }
    transaction.execute(
        "UPDATE habits SET name = ?2, description = ?3, area_id = ?4, frequency = ?5,
             target_count = ?6, weekdays_mask = ?7, timezone = ?8, show_streak = ?9,
             reminder_time = ?10, updated_at = ?11, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            valid.name,
            valid.description,
            edit.area_id,
            edit.frequency.as_str(),
            valid.target_count,
            valid.weekdays,
            valid.timezone,
            edit.show_streak,
            valid.reminder_time,
            now_ms
        ],
    )?;
    transaction.commit()?;
    finish(connection, &edit.id, true, now_ms)
}

/// Pauses or resumes. Pausing opens a pause row (its days are never counted
/// as missed); resuming closes it. Logs and earlier pauses are never touched.
pub fn set_habit_paused(
    connection: &mut Connection,
    change: PauseChange,
    now_ms: i64,
) -> Result<HabitResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let habit = writable(&transaction, &change.id, change.expected_revision)?;
    if (habit.state == HabitState::Paused) == change.paused {
        drop(transaction);
        return finish(connection, &change.id, false, now_ms);
    }
    let today = time::format_date(local_today(now_ms, &habit.timezone)?);
    if change.paused {
        transaction.execute(
            "UPDATE habits SET state = 'paused', paused_at = ?2, updated_at = ?2,
                 revision = revision + 1
             WHERE id = ?1",
            params![change.id, now_ms],
        )?;
        transaction.execute(
            "INSERT INTO habit_pauses (id, habit_id, paused_at, paused_on) VALUES (?1, ?2, ?3, ?4)",
            params![Uuid::new_v4().to_string(), change.id, now_ms, today],
        )?;
    } else {
        transaction.execute(
            "UPDATE habits SET state = 'active', paused_at = NULL, updated_at = ?2,
                 revision = revision + 1
             WHERE id = ?1",
            params![change.id, now_ms],
        )?;
        // max(): a time-zone change during the pause can put "today" earlier.
        transaction.execute(
            "UPDATE habit_pauses SET resumed_at = max(?2, paused_at), resumed_on = max(?3, paused_on)
             WHERE habit_id = ?1 AND resumed_at IS NULL",
            params![change.id, now_ms, today],
        )?;
    }
    transaction.commit()?;
    finish(connection, &change.id, true, now_ms)
}

/// Archives or restores. Archived habits keep every log and pause.
pub fn archive_habit(
    connection: &mut Connection,
    change: ArchiveChange,
    now_ms: i64,
) -> Result<HabitResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let habit = current(&transaction, &change.id, change.expected_revision)?;
    if habit.archived_at.is_some() == change.archived {
        drop(transaction);
        return finish(connection, &change.id, false, now_ms);
    }
    transaction.execute(
        "UPDATE habits SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    transaction.commit()?;
    finish(connection, &change.id, true, now_ms)
}

/// A habit that accepts logs, and the validated local date (not in the
/// future of the habit's time zone).
fn loggable(
    transaction: &Transaction<'_>,
    id: &str,
    date: &str,
    now_ms: i64,
) -> Result<(Habit, String)> {
    uuid(id, "habitId")?;
    let habit = habit_record(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if habit.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let day = time::date(date, "localDate")?;
    if day > local_today(now_ms, &habit.timezone)? || day.year() < 2000 {
        return Err(AppError::validation("localDate"));
    }
    Ok((habit, time::format_date(day)))
}

/// Sets a day's count. The same request twice changes nothing.
pub fn log_day(connection: &mut Connection, log: DayLog, now_ms: i64) -> Result<HabitResult> {
    if !(1..=MAX_TARGET_COUNT).contains(&log.count) {
        return Err(AppError::validation("count"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (habit, day) = loggable(&transaction, &log.habit_id, &log.local_date, now_ms)?;
    if habit.state == HabitState::Paused {
        // Resume first; the pause keeps these days out of the habit's record.
        return Err(AppError::validation("state"));
    }
    let changed = transaction.execute(
        "INSERT INTO habit_occurrences (habit_id, local_date, count, recorded_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT (habit_id, local_date) DO UPDATE SET count = excluded.count,
             updated_at = excluded.updated_at
         WHERE count <> excluded.count",
        params![log.habit_id, day, log.count, now_ms],
    )? > 0;
    transaction.commit()?;
    finish(connection, &log.habit_id, changed, now_ms)
}

/// Removes a day's log. Unlogging a day without a log changes nothing.
pub fn unlog_day(connection: &mut Connection, unlog: DayUnlog, now_ms: i64) -> Result<HabitResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (_, day) = loggable(&transaction, &unlog.habit_id, &unlog.local_date, now_ms)?;
    let changed = transaction.execute(
        "DELETE FROM habit_occurrences WHERE habit_id = ?1 AND local_date = ?2",
        params![unlog.habit_id, day],
    )? > 0;
    transaction.commit()?;
    finish(connection, &unlog.habit_id, changed, now_ms)
}

/// Heatmap and history for a date range (inclusive, at most
/// `MAX_HISTORY_DAYS` days), evaluated in the habit's time zone.
pub fn history(
    connection: &Connection,
    request: &HistoryRequest,
    now_ms: i64,
) -> Result<HabitHistory> {
    let habit = require_habit(connection, &request.habit_id, now_ms)?;
    let from = time::date(&request.from, "from")?;
    let to = time::date(&request.to, "to")?;
    if to < from || (to - from).get_days() as i64 >= MAX_HISTORY_DAYS {
        return Err(AppError::validation("to"));
    }
    let data = evaluated(connection, &habit, now_ms)?;
    let context = data.context();
    let mut days = Vec::new();
    let mut date = from;
    while date <= to {
        days.push(DayCell {
            date: time::format_date(date),
            count: context.count(date),
            status: context.day_status(date),
        });
        date = time::add_days(date, 1)?;
    }
    let mut weeks = Vec::new();
    let mut monday = evaluate::week_start(from)?;
    while monday <= to {
        let mut week = WeekCell {
            week_start: time::format_date(monday),
            count: context.week_count(monday)?,
            asked: 0,
            reached: 0,
            paused_days: 0,
        };
        let mut counted_days = 0;
        for offset in 0..7 {
            let day = time::add_days(monday, offset)?;
            match context.day_status(day) {
                DayStatus::Paused => week.paused_days += 1,
                DayStatus::Done if evaluate::is_scheduled(&context.rule, day) => {
                    week.asked += 1;
                    week.reached += 1;
                }
                DayStatus::Partial | DayStatus::Open => week.asked += 1,
                _ => {}
            }
            if day >= data.start && day <= data.today && !data.pauses.contains(day) {
                counted_days += 1;
            }
        }
        if habit.frequency == Frequency::Weekly {
            // A weekly target is per week; a fully paused or future week asks nothing.
            week.asked = if counted_days > 0 {
                habit.target_count
            } else {
                0
            };
            week.reached = week.count.min(week.asked);
        }
        weeks.push(week);
        monday = time::add_days(monday, 7)?;
    }
    let in_range = data.counts.range(from..=to);
    let (logged_days, total_count) = in_range.fold((0, 0), |(daysum, total), (_, count)| {
        (daysum + 1, total + count)
    });
    Ok(HabitHistory {
        habit_id: habit.id,
        from: time::format_date(from),
        to: time::format_date(to),
        today: habit.today,
        days,
        weeks,
        logged_days,
        total_count,
    })
}

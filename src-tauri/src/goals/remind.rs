//! Optional habit reminders. A habit with a reminder time gets one one-off
//! reminder for its next due day, created through `reminders::create` (the
//! reminders module is not edited). The reminder is rolled forward at launch,
//! periodically while Homebase runs, and after every habit change or log.
//!
//! Idempotence: the `habit_reminders` row (habit, due day, reminder id) is
//! committed before the reminder is created, so a restart or a retry reuses
//! the same reminder id (`reminders::create` returns the existing reminder)
//! and never duplicates it. A pending reminder for a day that no longer
//! needs one (logged, paused, archived, or the time changed) is removed;
//! delivered or dismissed reminders stay in the reminders history.

use jiff::civil::Date;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use super::{evaluated, habit_record, Habit, HabitState};
use crate::{
    reminders::{self, FireTime, NewReminder, ReminderState},
    time, ErrorCode, Result,
};

/// Days ahead searched for the next due day (a chosen-weekday habit is due
/// at least once a week).
const LOOKAHEAD_DAYS: i64 = 15;

/// The next local day that still asks for a log, and the reminder instant
/// on it (strictly after `now_ms`). None without a reminder time, or while
/// the habit is paused or archived.
pub fn next_due(
    connection: &Connection,
    habit: &Habit,
    now_ms: i64,
) -> Result<Option<(Date, i64)>> {
    let Some(wall) = habit.reminder_time.as_deref() else {
        return Ok(None);
    };
    if habit.state == HabitState::Paused || habit.archived_at.is_some() {
        return Ok(None);
    }
    let wall = time::wall_time(wall, "reminderTime")?;
    let zone = time::zone(&habit.timezone, "timezone")?;
    let data = evaluated(connection, habit, now_ms)?;
    let context = data.context();
    for offset in 0..LOOKAHEAD_DAYS {
        let day = time::add_days(data.today, offset)?;
        let fire_at = time::to_instant(day, wall, &zone)?;
        if fire_at > now_ms && context.due_on(day)? {
            return Ok(Some((day, fire_at)));
        }
    }
    Ok(None)
}

struct Link {
    due_date: String,
    reminder_id: String,
    fire_at: i64,
    confirmed: bool,
}

/// Brings one habit's reminder in line with its next due day. Returns
/// whether a reminder was created or removed. Safe to call any number of
/// times: a second call with nothing new changes nothing.
pub fn sync_habit(connection: &mut Connection, habit_id: &str, now_ms: i64) -> Result<bool> {
    let habit = habit_record(connection, habit_id)?;
    let desired = match &habit {
        Some(habit) => next_due(connection, habit, now_ms)?,
        None => None,
    };
    let desired_date = desired.map(|(day, fire_at)| (time::format_date(day), fire_at));

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let links = {
        let mut statement = transaction.prepare(
            "SELECT due_date, reminder_id, fire_at, confirmed_at IS NOT NULL FROM habit_reminders
             WHERE habit_id = ?1 ORDER BY due_date",
        )?;
        let rows = statement
            .query_map([habit_id], |row| {
                Ok(Link {
                    due_date: row.get(0)?,
                    reminder_id: row.get(1)?,
                    fire_at: row.get(2)?,
                    confirmed: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let mut stale = Vec::new();
    // (reminder id, whether the reminder still has to be created)
    let mut keep: Option<(String, bool)> = None;
    for link in links {
        let reminder = reminders::get(&transaction, &link.reminder_id)?;
        let matches = desired_date
            .as_ref()
            .is_some_and(|(day, fire_at)| *day == link.due_date && *fire_at == link.fire_at);
        if matches {
            // Missing and never confirmed: a create interrupted by a restart.
            // Missing after confirmation: the user deleted it; leave it gone.
            keep = Some((link.reminder_id, reminder.is_none() && !link.confirmed));
            continue;
        }
        let pending = reminder.as_ref().is_some_and(|reminder| {
            matches!(
                reminder.state,
                ReminderState::Scheduled | ReminderState::Snoozed
            )
        });
        if pending {
            stale.push(link.reminder_id.clone());
        }
        // Delivered and dismissed reminders stay in the reminders history;
        // only the link to them is dropped.
        transaction.execute(
            "DELETE FROM habit_reminders WHERE habit_id = ?1 AND due_date = ?2",
            params![habit_id, link.due_date],
        )?;
    }
    if keep.is_none() {
        if let Some((day, fire_at)) = &desired_date {
            let id = Uuid::new_v4().to_string();
            transaction.execute(
                "INSERT INTO habit_reminders (habit_id, due_date, reminder_id, fire_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![habit_id, day, id, fire_at, now_ms],
            )?;
            keep = Some((id, true));
        }
    }
    transaction.commit()?;

    let mut changed = false;
    for id in stale {
        changed |= reminders::delete(connection, &id)?;
    }
    if let (Some((id, true)), Some((day, _)), Some(habit)) = (&keep, &desired, &habit) {
        let created = reminders::create(
            connection,
            NewReminder {
                id: id.clone(),
                title: Some(habit.name.clone()),
                note: "Habit reminder".into(),
                at: FireTime {
                    date: time::format_date(*day),
                    time: habit.reminder_time.clone().unwrap_or_default(),
                    time_zone: habit.timezone.clone(),
                },
                task_id: None,
                time_block_id: None,
                calendar_event_id: None,
            },
            now_ms,
        );
        match created {
            Ok(result) => changed |= result.changed,
            // The instant passed between planning and creating: the next
            // roll-forward picks the following day.
            Err(error) if error.code == ErrorCode::Validation => {}
            Err(error) => return Err(error),
        }
        connection.execute(
            "UPDATE habit_reminders SET confirmed_at = ?3
             WHERE habit_id = ?1 AND reminder_id = ?2 AND confirmed_at IS NULL",
            params![habit_id, id, now_ms],
        )?;
    }
    Ok(changed)
}

/// Rolls every habit's reminder forward (launch and periodic pass). One
/// habit's failure does not stop the others; the first error is returned
/// after all were tried.
pub fn sync_all(connection: &mut Connection, now_ms: i64) -> Result<bool> {
    let ids = {
        let mut statement = connection.prepare(
            "SELECT id FROM habits WHERE reminder_time IS NOT NULL
             UNION SELECT habit_id FROM habit_reminders ORDER BY 1",
        )?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids
    };
    let mut changed = false;
    let mut first_error = None;
    for id in ids {
        match sync_habit(connection, &id, now_ms) {
            Ok(result) => changed |= result,
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(changed),
    }
}

/// The reminder currently scheduled for a habit, if any (for display).
pub fn scheduled_for(connection: &Connection, habit_id: &str) -> Result<Option<(String, i64)>> {
    Ok(connection
        .query_row(
            "SELECT due_date, fire_at FROM habit_reminders WHERE habit_id = ?1 AND confirmed_at IS NOT NULL
             ORDER BY due_date DESC LIMIT 1",
            [habit_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

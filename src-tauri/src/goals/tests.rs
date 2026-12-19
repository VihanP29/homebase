//! Goals and habits rules (synthetic data, isolated temporary profiles).

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::evaluate::{week_start, Context, DayStatus, Pauses, Rule};
use super::*;
use crate::{
    capture::test_support::{count, id, open, record_activity},
    projects, recovery, reminders, tasks,
};

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
const UTC: &str = "UTC";
const NY: &str = "America/New_York";

/// 2027-01-04 (a Monday) 12:00 UTC.
fn monday_noon() -> i64 {
    instant("2027-01-04", "12:00", UTC)
}

fn instant(date: &str, wall: &str, zone: &str) -> i64 {
    time::to_instant(
        time::date(date, "d").unwrap(),
        time::wall_time(wall, "t").unwrap(),
        &time::zone(zone, "z").unwrap(),
    )
    .unwrap()
}

fn d(value: &str) -> Date {
    time::date(value, "d").unwrap()
}

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn merged(base: Value, extra: Value) -> Value {
    let mut base = base;
    if let (Value::Object(base), Value::Object(extra)) = (&mut base, extra) {
        base.extend(extra);
    }
    base
}

fn goal(db: &mut Connection, extra: Value) -> Goal {
    let value = merged(
        json!({ "id": id(), "title": "Run a half marathon", "category": "health" }),
        extra,
    );
    create_goal(db, req(value), monday_noon()).unwrap().goal
}

fn goal_edit(goal: &Goal, changes: Value) -> GoalEdit {
    req(merged(
        json!({
            "id": goal.id, "expectedRevision": goal.revision, "title": goal.title,
            "description": goal.description, "category": goal.category, "areaId": goal.area_id,
            "targetDate": goal.target_date, "progressMode": goal.progress_mode,
            "manualProgress": goal.manual_progress, "targetValue": goal.target_value,
            "currentValue": goal.current_value, "unit": goal.unit,
        }),
        changes,
    ))
}

fn habit_at(db: &mut Connection, extra: Value, now: i64) -> Habit {
    let value = merged(
        json!({ "id": id(), "name": "Read", "frequency": "daily", "timezone": UTC }),
        extra,
    );
    create_habit(db, req(value), now).unwrap().habit
}

fn habit(db: &mut Connection, extra: Value) -> Habit {
    habit_at(db, extra, monday_noon())
}

fn habit_edit(habit: &Habit, changes: Value) -> HabitEdit {
    req(merged(
        json!({
            "id": habit.id, "expectedRevision": habit.revision, "name": habit.name,
            "description": habit.description, "areaId": habit.area_id, "frequency": habit.frequency,
            "targetCount": habit.target_count, "weekdays": habit.weekdays,
            "timezone": habit.timezone, "showStreak": habit.show_streak,
            "reminderTime": habit.reminder_time,
        }),
        changes,
    ))
}

fn log(db: &mut Connection, habit: &str, date: &str, now: i64) -> HabitResult {
    log_day(db, req(json!({ "habitId": habit, "localDate": date })), now).unwrap()
}

fn pause(db: &mut Connection, habit: &Habit, paused: bool, now: i64) -> Habit {
    set_habit_paused(
        db,
        req(json!({ "id": habit.id, "expectedRevision": habit.revision, "paused": paused })),
        now,
    )
    .unwrap()
    .habit
}

fn field<T: std::fmt::Debug>(result: Result<T>) -> &'static str {
    let error = result.unwrap_err();
    assert_eq!(error.code, ErrorCode::Validation, "{error:?}");
    error.field.unwrap()
}

fn status_of(habit: &Habit, date: &str) -> DayStatus {
    habit
        .week
        .iter()
        .find(|cell| cell.date == date)
        .map(|cell| cell.status)
        .unwrap()
}

// ---- Goals ----

#[test]
fn goals_create_edit_validate_and_retry() {
    let (_temp, _profile, mut db) = open();
    validate_schema(&db).unwrap();
    let new = json!({ "id": id(), "title": "  Learn Rust  ", "category": "learning",
        "targetDate": "2027-06-30", "description": "Slowly" });
    let created = create_goal(&mut db, req(new.clone()), monday_noon()).unwrap();
    assert!(created.created);
    assert_eq!(created.goal.title, "Learn Rust");
    assert_eq!(created.goal.state, GoalState::Active);
    assert_eq!(created.goal.progress.percent, None);
    // A retried create returns the same goal; different content conflicts.
    let retry = create_goal(&mut db, req(new.clone()), monday_noon() + 1).unwrap();
    assert!(!retry.created);
    assert_eq!(retry.goal, created.goal);
    let other = merged(new, json!({ "title": "Different" }));
    assert_eq!(
        create_goal(&mut db, req(other), monday_noon())
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let base = json!({ "id": id(), "title": "X", "category": "career" });
    for (patch, expected) in [
        (json!({ "title": "  " }), "title"),
        (json!({ "title": "x".repeat(201) }), "title"),
        (json!({ "description": "x".repeat(5001) }), "description"),
        (json!({ "targetDate": "2027-02-30" }), "targetDate"),
        (json!({ "manualProgress": 101 }), "manualProgress"),
        (json!({ "progressMode": "target" }), "targetValue"),
        (json!({ "targetValue": 0 }), "targetValue"),
        (json!({ "currentValue": -1 }), "currentValue"),
        (json!({ "unit": "x".repeat(41) }), "unit"),
        (json!({ "areaId": id() }), "areaId"),
        (json!({ "id": "nope" }), "id"),
    ] {
        let value = merged(base.clone(), patch.clone());
        assert_eq!(
            field(create_goal(&mut db, req(value), monday_noon())),
            expected,
            "{patch}"
        );
    }

    let goal = created.goal;
    let (edited, changed) = edit_goal(
        &mut db,
        goal_edit(
            &goal,
            json!({ "title": "Learn Rust well", "progressMode": "manual", "manualProgress": 30 }),
        ),
        monday_noon() + 2,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(edited.revision, 1);
    assert_eq!(edited.progress.percent, Some(30));
    // Unchanged edit: no revision bump. Stale revision: conflict.
    let (same, changed) = edit_goal(&mut db, goal_edit(&edited, json!({})), monday_noon()).unwrap();
    assert!(!changed);
    assert_eq!(same.revision, 1);
    assert_eq!(
        edit_goal(
            &mut db,
            goal_edit(&goal, json!({ "title": "Stale" })),
            monday_noon()
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );

    // Archived goals are read-only until restored and keep their fields.
    let (archived, _) = archive_goal(
        &mut db,
        req(json!({ "id": edited.id, "expectedRevision": 1, "archived": true })),
        monday_noon() + 3,
    )
    .unwrap();
    assert!(archived.archived_at.is_some());
    assert_eq!(
        edit_goal(
            &mut db,
            goal_edit(&archived, json!({ "title": "Nope" })),
            monday_noon()
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let (restored, _) = archive_goal(
        &mut db,
        req(json!({ "id": edited.id, "expectedRevision": 2, "archived": false })),
        monday_noon() + 4,
    )
    .unwrap();
    assert_eq!(restored.archived_at, None);
    assert_eq!(restored.manual_progress, Some(30));
    // Goals are found by title in global search.
    let hits = crate::search::search(
        &db,
        &crate::search::SearchRequest {
            query: "Rust".into(),
            limit: None,
        },
    )
    .unwrap();
    assert_eq!(hits.len(), 1);
}

#[test]
fn reaching_a_goal_records_activity_once_without_text() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let goal = goal(&mut db, json!({ "description": "secret plan" }));
    let set = |db: &mut Connection, revision: i64, state: &str| {
        set_goal_state(
            db,
            req(json!({ "id": goal.id, "expectedRevision": revision, "state": state })),
            monday_noon() + revision,
        )
        .unwrap()
    };
    let (reached, changed) = set(&mut db, 0, "achieved");
    assert!(changed);
    assert_eq!(reached.state, GoalState::Achieved);
    assert!(reached.achieved_at.is_some());
    // Same state again: no change, no second event.
    let (_, changed) = set(&mut db, 1, "achieved");
    assert!(!changed);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'goal.reached'"
        ),
        1
    );
    let metadata: String = db
        .query_row(
            "SELECT metadata_json || entity_type FROM activity_events",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(metadata, "{}goal");
    // Reopening clears achieved_at but keeps the history.
    let (reopened, _) = set(&mut db, 1, "active");
    assert_eq!(reopened.achieved_at, None);
    let (dropped, _) = set(&mut db, 2, "dropped");
    assert_eq!(dropped.state, GoalState::Dropped);
    assert_eq!(count(&db, "SELECT count(*) FROM activity_events"), 1);
}

#[test]
fn progress_modes_manual_target_and_linked() {
    let (_temp, _profile, mut db) = open();
    // Manual.
    let manual = goal(
        &mut db,
        json!({ "progressMode": "manual", "manualProgress": 10 }),
    );
    let (manual, _) = set_goal_progress(
        &mut db,
        req(json!({ "id": manual.id, "expectedRevision": 0, "value": 55 })),
        monday_noon(),
    )
    .unwrap();
    assert_eq!(manual.progress.percent, Some(55));
    assert_eq!(
        field(set_goal_progress(
            &mut db,
            req(json!({ "id": manual.id, "expectedRevision": 1, "value": 101 })),
            monday_noon()
        )),
        "manualProgress"
    );

    // Target value: current defaults to 0 and is capped at 100%.
    let target = goal(
        &mut db,
        json!({ "progressMode": "target", "targetValue": 21, "unit": "km" }),
    );
    assert_eq!(target.current_value, Some(0));
    assert_eq!(target.progress.percent, Some(0));
    let (target, _) = set_goal_progress(
        &mut db,
        req(json!({ "id": target.id, "expectedRevision": 0, "value": 7 })),
        monday_noon(),
    )
    .unwrap();
    assert_eq!(target.progress.percent, Some(33));
    assert_eq!(
        (target.progress.done, target.progress.total),
        (Some(7), Some(21))
    );
    let (target, _) = set_goal_progress(
        &mut db,
        req(json!({ "id": target.id, "expectedRevision": 1, "value": 40 })),
        monday_noon(),
    )
    .unwrap();
    assert_eq!(target.progress.percent, Some(100));

    // Linked: share of linked tasks and milestones that are done.
    let linked = goal(&mut db, json!({ "progressMode": "linked" }));
    assert_eq!(linked.progress.percent, None);
    assert_eq!(linked.progress.total, Some(0));
    assert_eq!(
        field(set_goal_progress(
            &mut db,
            req(json!({ "id": linked.id, "expectedRevision": 0, "value": 5 })),
            monday_noon()
        )),
        "progressMode"
    );
    let project = projects::create(
        &mut db,
        req(json!({ "id": id(), "boardId": id(), "name": "Marathon plan" })),
        monday_noon(),
    )
    .unwrap()
    .0;
    let milestone = projects::create_milestone(
        &mut db,
        req(json!({ "id": id(), "projectId": project.project.id, "title": "10 km run" })),
        monday_noon(),
    )
    .unwrap()
    .0;
    let mut task_ids = Vec::new();
    for title in ["Buy shoes", "Plan route", "Rest day"] {
        let (task, _) = tasks::create(
            &mut db,
            req::<tasks::CreateTask>(json!({ "id": id(), "title": title })),
            monday_noon(),
        )
        .unwrap();
        task_ids.push(task.id);
    }
    let read = habit(&mut db, json!({}));
    let link = |db: &mut Connection, kind: &str, target: &str, linked_flag: bool| {
        set_goal_link(
            db,
            req(
                json!({ "goalId": linked.id, "targetType": kind, "targetId": target, "linked": linked_flag }),
            ),
            monday_noon(),
        )
    };
    link(&mut db, "project", &project.project.id, true).unwrap();
    link(&mut db, "milestone", &milestone.id, true).unwrap();
    link(&mut db, "habit", &read.id, true).unwrap();
    for task in &task_ids {
        link(&mut db, "task", task, true).unwrap();
    }
    // Linking twice is a no-op; unknown targets are refused by field.
    let (_, changed) = link(&mut db, "task", &task_ids[0], true).unwrap();
    assert!(!changed);
    assert_eq!(field(link(&mut db, "task", &id(), true)), "targetId");
    assert_eq!(field(link(&mut db, "task", "bad", true)), "targetId");

    db.execute_batch(&format!(
        "UPDATE tasks SET status = 'completed', completed_at = 1 WHERE id = '{}';
         UPDATE milestones SET status = 'done', completed_at = 1 WHERE id = '{}';",
        task_ids[0], milestone.id
    ))
    .unwrap();
    let current = require_goal(&db, &linked.id).unwrap();
    assert_eq!(current.links.len(), 6);
    assert_eq!(current.links[0].target_type, LinkType::Project);
    assert_eq!(current.links[5].target_type, LinkType::Habit);
    // 1 task + 1 milestone done of 3 tasks + 1 milestone.
    assert_eq!(
        (
            current.progress.done,
            current.progress.total,
            current.progress.percent
        ),
        (Some(2), Some(4), Some(50))
    );
    // Archived tasks leave the count; unlinking removes only the link.
    db.execute(
        "UPDATE tasks SET archived_at = 1 WHERE id = ?1",
        [&task_ids[2]],
    )
    .unwrap();
    assert_eq!(
        require_goal(&db, &linked.id).unwrap().progress.percent,
        Some(66)
    );
    link(&mut db, "task", &task_ids[1], false).unwrap();
    let current = require_goal(&db, &linked.id).unwrap();
    assert_eq!(current.progress.percent, Some(100));
    assert_eq!(current.revision, 0, "links never bump the goal revision");
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 3);
    let read = require_habit(&db, &read.id, monday_noon()).unwrap();
    assert_eq!(read.goal_ids, vec![linked.id.clone()]);
}

// ---- Habits ----

#[test]
fn habits_validate_log_and_unlog_idempotently() {
    let (_temp, _profile, mut db) = open();
    let base = json!({ "id": id(), "name": "Gym", "frequency": "days", "timezone": UTC });
    for (patch, expected) in [
        (json!({ "name": "" }), "name"),
        (json!({ "description": "x".repeat(2001) }), "description"),
        (json!({ "targetCount": 0 }), "targetCount"),
        (json!({ "targetCount": 51 }), "targetCount"),
        (json!({ "weekdays": 0 }), "weekdays"),
        (json!({ "weekdays": 128 }), "weekdays"),
        (json!({ "timezone": "Mars/Base" }), "timezone"),
        (json!({ "reminderTime": "25:00" }), "reminderTime"),
        (json!({ "areaId": id() }), "areaId"),
    ] {
        let value = merged(base.clone(), patch.clone());
        assert_eq!(
            field(create_habit(&mut db, req(value), monday_noon())),
            expected,
            "{patch}"
        );
    }
    let gym = habit(&mut db, json!({ "name": "Water", "targetCount": 3 }));
    assert!(gym.due_today);
    assert_eq!(gym.today, "2027-01-04");
    assert_eq!(gym.streak, None, "streaks are off by default");

    // Partial, then done; the same log twice changes nothing.
    let partial = log_day(
        &mut db,
        req(json!({ "habitId": gym.id, "localDate": "2027-01-04", "count": 2 })),
        monday_noon(),
    )
    .unwrap();
    assert!(partial.changed);
    assert_eq!(status_of(&partial.habit, "2027-01-04"), DayStatus::Partial);
    let done = log_day(
        &mut db,
        req(json!({ "habitId": gym.id, "localDate": "2027-01-04", "count": 3 })),
        monday_noon(),
    )
    .unwrap();
    assert!(!done.habit.due_today);
    assert_eq!(status_of(&done.habit, "2027-01-04"), DayStatus::Done);
    let again = log_day(
        &mut db,
        req(json!({ "habitId": gym.id, "localDate": "2027-01-04", "count": 3 })),
        monday_noon() + 5,
    )
    .unwrap();
    assert!(!again.changed);
    assert_eq!(count(&db, "SELECT count(*) FROM habit_occurrences"), 1);

    // Future days (in the habit's zone) and bad counts are refused by field.
    for (value, expected) in [
        (
            json!({ "habitId": gym.id, "localDate": "2027-01-05" }),
            "localDate",
        ),
        (
            json!({ "habitId": gym.id, "localDate": "2027-13-01" }),
            "localDate",
        ),
        (
            json!({ "habitId": gym.id, "localDate": "2027-01-03", "count": 0 }),
            "count",
        ),
        (
            json!({ "habitId": "x", "localDate": "2027-01-03" }),
            "habitId",
        ),
    ] {
        assert_eq!(
            field(log_day(&mut db, req(value.clone()), monday_noon())),
            expected,
            "{value}"
        );
    }

    let unlog = |db: &mut Connection| {
        unlog_day(
            db,
            req(json!({ "habitId": gym.id, "localDate": "2027-01-04" })),
            monday_noon(),
        )
        .unwrap()
    };
    assert!(unlog(&mut db).changed);
    assert!(!unlog(&mut db).changed);
    assert_eq!(count(&db, "SELECT count(*) FROM habit_occurrences"), 0);

    // Edits check the revision; logs never change it.
    let current = require_habit(&db, &gym.id, monday_noon()).unwrap();
    assert_eq!(current.revision, 0);
    let edited = edit_habit(
        &mut db,
        habit_edit(
            &current,
            json!({ "name": "Drink water", "showStreak": true }),
        ),
        monday_noon(),
    )
    .unwrap();
    assert!(edited.changed);
    assert_eq!(edited.habit.streak, Some(0));
    assert_eq!(
        edit_habit(
            &mut db,
            habit_edit(&current, json!({ "name": "Stale" })),
            monday_noon()
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
}

#[test]
fn pausing_keeps_history_and_paused_days_are_never_missed() {
    let (_temp, _profile, mut db) = open();
    let start = monday_noon();
    let read = habit_at(&mut db, json!({ "showStreak": true }), start);
    for (offset, date) in ["2027-01-04", "2027-01-05", "2027-01-06"]
        .iter()
        .enumerate()
    {
        log(&mut db, &read.id, date, start + offset as i64 * DAY);
    }
    let read = require_habit(&db, &read.id, start + 2 * DAY).unwrap();
    assert_eq!(read.streak, Some(3));

    // Pause on Thursday, resume on Sunday.
    let paused = pause(&mut db, &read, true, start + 3 * DAY);
    assert_eq!(paused.state, HabitState::Paused);
    assert!(!paused.due_today);
    assert_eq!(
        field(log_day(
            &mut db,
            req(json!({ "habitId": read.id, "localDate": "2027-01-07" })),
            start + 3 * DAY
        )),
        "state"
    );
    // Pausing again is a no-op; history is intact.
    let again = set_habit_paused(
        &mut db,
        req(json!({ "id": read.id, "expectedRevision": paused.revision, "paused": true })),
        start + 4 * DAY,
    )
    .unwrap();
    assert!(!again.changed);
    let resumed = pause(&mut db, &paused, false, start + 6 * DAY);
    assert_eq!(resumed.state, HabitState::Active);
    assert_eq!(resumed.paused_at, None);
    assert_eq!(resumed.logged_days, 3);
    assert_eq!(resumed.pauses.len(), 1);
    assert_eq!(resumed.pauses[0].paused_on, "2027-01-07");
    assert_eq!(resumed.pauses[0].resumed_on.as_deref(), Some("2027-01-10"));
    for date in ["2027-01-07", "2027-01-08", "2027-01-09", "2027-01-10"] {
        assert_eq!(status_of(&resumed, date), DayStatus::Paused, "{date}");
    }
    assert_eq!(status_of(&resumed, "2027-01-04"), DayStatus::Done);
    // The pause does not break the streak: 3 days before, none counted during.
    assert_eq!(resumed.streak, Some(3));
    log(&mut db, &read.id, "2027-01-11", start + 7 * DAY);
    let after = require_habit(&db, &read.id, start + 7 * DAY).unwrap();
    assert_eq!(after.streak, Some(4));

    // A second pause adds a row; the first is never rewritten.
    let second = pause(&mut db, &after, true, start + 8 * DAY);
    let second = pause(&mut db, &second, false, start + 8 * DAY + HOUR);
    assert_eq!(second.pauses.len(), 2);
    assert_eq!(second.pauses[0].resumed_on.as_deref(), Some("2027-01-10"));
    assert_eq!(count(&db, "SELECT count(*) FROM habit_occurrences"), 4);

    // History over the range shows paused days and no "missed" status.
    let history = history(
        &db,
        &req(json!({ "habitId": read.id, "from": "2027-01-01", "to": "2027-01-17" })),
        start + 8 * DAY,
    )
    .unwrap();
    assert_eq!(history.days.len(), 17);
    assert_eq!(history.days[0].status, DayStatus::Before);
    assert_eq!(history.logged_days, 4);
    assert_eq!(history.weeks.len(), 3);
    assert_eq!(history.weeks[1].paused_days, 4);
    assert_eq!((history.weeks[1].asked, history.weeks[1].reached), (3, 3));
    assert_eq!(history.days[16].status, DayStatus::Future);
    assert_eq!(
        field(history_of(&db, &read.id, "2027-01-10", "2027-01-01")),
        "to"
    );
    assert_eq!(
        field(history_of(&db, &read.id, "2024-01-01", "2027-01-01")),
        "to"
    );
    // Archived habits keep everything.
    let current = require_habit(&db, &read.id, start).unwrap();
    let archived = archive_habit(
        &mut db,
        req(json!({ "id": read.id, "expectedRevision": current.revision, "archived": true })),
        start + 9 * DAY,
    )
    .unwrap();
    assert!(archived.habit.archived_at.is_some());
    assert_eq!(archived.habit.logged_days, 4);
    assert_eq!(count(&db, "SELECT count(*) FROM habit_pauses"), 2);
}

fn history_of(db: &Connection, habit: &str, from: &str, to: &str) -> Result<HabitHistory> {
    history(
        db,
        &req(json!({ "habitId": habit, "from": from, "to": to })),
        monday_noon() + 30 * DAY,
    )
}

fn context<'a>(
    rule: Rule,
    counts: &'a BTreeMap<Date, i64>,
    today: &str,
    pauses: &'a Pauses,
) -> Context<'a> {
    Context {
        rule,
        counts,
        today: d(today),
        start: d("2027-01-04"),
        pauses,
    }
}

#[test]
fn frequency_evaluation_daily_weekdays_and_weekly() {
    let none = Pauses::default();
    // Chosen weekdays: Monday, Wednesday, Friday.
    let mwf = Rule {
        frequency: Frequency::Days,
        target_count: 1,
        weekdays: 0b0010101,
    };
    let counts: BTreeMap<Date, i64> = [
        (d("2027-01-04"), 1),
        (d("2027-01-06"), 1),
        (d("2027-01-07"), 1),
    ]
    .into();
    let ctx = context(mwf, &counts, "2027-01-11", &none);
    assert_eq!(ctx.day_status(d("2027-01-05")), DayStatus::Rest);
    assert_eq!(
        ctx.day_status(d("2027-01-07")),
        DayStatus::Done,
        "extra log on a rest day"
    );
    assert_eq!(ctx.day_status(d("2027-01-08")), DayStatus::Open);
    assert_eq!(ctx.day_status(d("2027-01-03")), DayStatus::Before);
    assert_eq!(ctx.day_status(d("2027-01-12")), DayStatus::Future);
    // Friday was open, so the streak is Monday (today, in progress) only… none.
    assert_eq!(ctx.streak().unwrap(), 0);
    assert!(ctx.due_on(d("2027-01-11")).unwrap());
    assert!(
        !ctx.due_on(d("2027-01-12")).unwrap(),
        "Tuesday is not asked"
    );

    // Daily: today still open never breaks the streak.
    let daily = Rule {
        frequency: Frequency::Daily,
        target_count: 1,
        weekdays: 127,
    };
    let counts: BTreeMap<Date, i64> = [
        (d("2027-01-04"), 1),
        (d("2027-01-05"), 1),
        (d("2027-01-06"), 1),
    ]
    .into();
    assert_eq!(
        context(daily, &counts, "2027-01-07", &none)
            .streak()
            .unwrap(),
        3
    );
    assert_eq!(
        context(daily, &counts, "2027-01-08", &none)
            .streak()
            .unwrap(),
        0
    );
    let paused = Pauses(vec![(d("2027-01-07"), d("2027-01-09"))]);
    assert_eq!(
        context(daily, &counts, "2027-01-10", &paused)
            .streak()
            .unwrap(),
        3
    );

    // Weekly target of 3: any days count; the current week never breaks it.
    let weekly = Rule {
        frequency: Frequency::Weekly,
        target_count: 3,
        weekdays: 127,
    };
    let counts: BTreeMap<Date, i64> = [
        (d("2027-01-04"), 1),
        (d("2027-01-06"), 1),
        (d("2027-01-10"), 1),
        (d("2027-01-12"), 1),
    ]
    .into();
    let ctx = context(weekly, &counts, "2027-01-13", &none);
    assert_eq!(ctx.week_count(d("2027-01-04")).unwrap(), 3);
    assert_eq!(ctx.day_status(d("2027-01-05")), DayStatus::Rest);
    assert_eq!(ctx.streak().unwrap(), 1);
    assert!(ctx.due_on(d("2027-01-13")).unwrap());
    let ctx = context(weekly, &counts, "2027-01-24", &none);
    assert_eq!(ctx.streak().unwrap(), 0, "a full week below target ends it");
    let paused = Pauses(vec![(d("2027-01-14"), d("2027-01-21"))]);
    let ctx = context(weekly, &counts, "2027-01-24", &paused);
    assert_eq!(ctx.streak().unwrap(), 1, "a week with a pause is skipped");
}

#[test]
fn evaluation_uses_the_habits_zone_across_a_dst_week() {
    let (_temp, _profile, mut db) = open();
    // New York springs forward on Sunday 2027-03-14 (a 23-hour day).
    let created = instant("2027-03-08", "09:00", NY);
    let weekly = habit_at(
        &mut db,
        json!({ "name": "Long walk", "frequency": "weekly", "targetCount": 2, "timezone": NY }),
        created,
    );
    // 23:30 on Sunday local is already Monday in UTC, but stays in this week.
    let sunday_late = instant("2027-03-14", "23:30", NY);
    let habit = log(&mut db, &weekly.id, "2027-03-14", sunday_late).habit;
    assert_eq!(habit.today, "2027-03-14");
    assert_eq!(habit.week[0].date, "2027-03-08");
    assert_eq!(habit.week[6].date, "2027-03-14");
    assert_eq!(habit.week_count, 1);
    assert!(habit.due_today);
    // Logging Monday 2027-03-15 at 00:30 local (after the 23-hour day)
    // starts a new week.
    let monday = instant("2027-03-15", "00:30", NY);
    assert_eq!(monday - sunday_late, HOUR);
    let next = log(&mut db, &weekly.id, "2027-03-15", monday).habit;
    assert_eq!(next.today, "2027-03-15");
    assert_eq!(next.week[0].date, "2027-03-15");
    assert_eq!(next.week_count, 1);
    // The UTC calendar would put both logs in the same day; the zone keeps them apart.
    assert_eq!(
        field(log_day(
            &mut db,
            req(json!({ "habitId": weekly.id, "localDate": "2027-03-16" })),
            monday
        )),
        "localDate"
    );
    assert_eq!(
        week_start(d("2027-03-14")).unwrap(),
        d("2027-03-08"),
        "Sunday closes its Monday week"
    );

    // A daily habit over the same week: seven local days, each evaluated once.
    let daily = habit_at(
        &mut db,
        json!({ "name": "Stretch", "timezone": NY }),
        created,
    );
    for day in 8..=14 {
        let date = format!("2027-03-{day:02}");
        log(&mut db, &daily.id, &date, instant(&date, "22:00", NY));
    }
    let history = history(
        &db,
        &req(json!({ "habitId": daily.id, "from": "2027-03-08", "to": "2027-03-14" })),
        sunday_late,
    )
    .unwrap();
    assert!(history.days.iter().all(|day| day.status == DayStatus::Done));
    assert_eq!((history.weeks[0].asked, history.weeks[0].reached), (7, 7));
}

// ---- Reminders ----

fn habit_reminders(db: &Connection) -> i64 {
    count(
        db,
        "SELECT count(*) FROM reminders WHERE note = 'Habit reminder'",
    )
}

fn pending_dates(db: &Connection) -> Vec<String> {
    let mut statement = db
        .prepare(
            "SELECT local_date FROM reminders WHERE state IN ('scheduled', 'snoozed')
             ORDER BY local_date",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<String>>>()
        .unwrap();
    rows
}

#[test]
fn reminders_roll_forward_idempotently() {
    let (_temp, _profile, mut db) = open();
    // Monday 07:00 UTC, reminder at 08:00.
    let morning = instant("2027-01-04", "07:00", UTC);
    let created = create_habit(
        &mut db,
        req(
            json!({ "id": id(), "name": "Journal", "frequency": "daily", "timezone": UTC,
            "reminderTime": "08:00" }),
        ),
        morning,
    )
    .unwrap();
    assert!(created.reminders_changed);
    let habit = created.habit;
    assert_eq!(habit.next_reminder_on.as_deref(), Some("2027-01-04"));
    assert_eq!(pending_dates(&db), ["2027-01-04"]);
    // Restarts (repeated roll-forwards) never duplicate.
    for _ in 0..3 {
        assert!(!remind::sync_all(&mut db, morning + 60_000).unwrap());
    }
    assert_eq!(habit_reminders(&db), 1);

    // Logging today removes today's pending reminder and schedules tomorrow.
    let logged = log(&mut db, &habit.id, "2027-01-04", morning + 1);
    assert!(logged.reminders_changed);
    assert_eq!(pending_dates(&db), ["2027-01-05"]);
    let fire_at: i64 = db
        .query_row(
            "SELECT fire_at FROM reminders WHERE local_date = '2027-01-05'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(fire_at, instant("2027-01-05", "08:00", UTC));
    assert!(!remind::sync_all(&mut db, morning + 2).unwrap());

    // Unlogging brings today back (a new reminder for the same day).
    unlog_day(
        &mut db,
        req(json!({ "habitId": habit.id, "localDate": "2027-01-04" })),
        morning + 3,
    )
    .unwrap();
    assert_eq!(pending_dates(&db), ["2027-01-04"]);

    // After 08:00 passes and the reminder is delivered, the next roll
    // forward schedules tomorrow; the delivered one stays in history.
    let after = instant("2027-01-04", "08:01", UTC);
    reminders::tick(&mut db, after).unwrap();
    assert!(remind::sync_all(&mut db, after).unwrap());
    assert_eq!(pending_dates(&db), ["2027-01-05"]);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM reminders WHERE state = 'delivered'"
        ),
        1
    );

    // A create interrupted after its link row committed is retried with the
    // same reminder id; a reminder the user deleted is not recreated.
    let link_id: String = db
        .query_row("SELECT reminder_id FROM habit_reminders", [], |row| {
            row.get(0)
        })
        .unwrap();
    db.execute("DELETE FROM reminders WHERE id = ?1", [&link_id])
        .unwrap();
    db.execute("UPDATE habit_reminders SET confirmed_at = NULL", [])
        .unwrap();
    assert!(remind::sync_all(&mut db, after).unwrap());
    assert!(reminders::get(&db, &link_id).unwrap().is_some());
    reminders::delete(&mut db, &link_id).unwrap();
    assert!(!remind::sync_all(&mut db, after).unwrap());
    assert!(pending_dates(&db).is_empty());

    // Changing the time replaces the pending reminder; pausing removes it.
    let current = require_habit(&db, &habit.id, after).unwrap();
    let edited = edit_habit(
        &mut db,
        habit_edit(&current, json!({ "reminderTime": "21:15" })),
        after,
    )
    .unwrap()
    .habit;
    assert_eq!(pending_dates(&db), ["2027-01-04"]);
    let paused = pause(&mut db, &edited, true, after + 1);
    assert!(pending_dates(&db).is_empty());
    assert_eq!(paused.next_reminder_on, None);
    let resumed = pause(&mut db, &paused, false, after + 2);
    assert_eq!(pending_dates(&db), ["2027-01-04"]);
    // Turning the reminder off removes the pending one.
    edit_habit(
        &mut db,
        habit_edit(&resumed, json!({ "reminderTime": null })),
        after + 3,
    )
    .unwrap();
    assert!(pending_dates(&db).is_empty());
    assert!(!remind::sync_all(&mut db, after + 4).unwrap());
}

#[test]
fn weekly_and_weekday_reminders_skip_days_not_asked() {
    let (_temp, _profile, mut db) = open();
    let monday = instant("2027-01-04", "07:00", UTC);
    // Mondays and Thursdays.
    let gym = create_habit(
        &mut db,
        req(
            json!({ "id": id(), "name": "Gym", "frequency": "days", "weekdays": 0b0001001,
            "timezone": UTC, "reminderTime": "06:00" }),
        ),
        monday,
    )
    .unwrap()
    .habit;
    // 06:00 Monday passed: next is Thursday.
    assert_eq!(gym.next_reminder_on.as_deref(), Some("2027-01-07"));
    // Weekly target met: next reminder waits for next week.
    let walk = create_habit(
        &mut db,
        req(
            json!({ "id": id(), "name": "Walk", "frequency": "weekly", "targetCount": 1,
            "timezone": UTC, "reminderTime": "18:00" }),
        ),
        monday,
    )
    .unwrap()
    .habit;
    assert_eq!(walk.next_reminder_on.as_deref(), Some("2027-01-04"));
    let walk = log(&mut db, &walk.id, "2027-01-04", monday + 1).habit;
    assert_eq!(walk.next_reminder_on.as_deref(), Some("2027-01-11"));
    assert_eq!(pending_dates(&db), ["2027-01-07", "2027-01-11"]);
}

// ---- Backup ----

#[test]
fn backups_cover_goal_and_habit_tables() {
    let (_temp, profile, mut db) = open();
    let goal = goal(&mut db, json!({ "progressMode": "linked" }));
    let read = habit(&mut db, json!({ "reminderTime": "20:00" }));
    set_goal_link(
        &mut db,
        req(json!({ "goalId": goal.id, "targetType": "habit", "targetId": read.id, "linked": true })),
        monday_noon(),
    )
    .unwrap();
    log(&mut db, &read.id, "2027-01-04", monday_noon());
    let read = require_habit(&db, &read.id, monday_noon()).unwrap();
    pause(&mut db, &read, true, monday_noon() + 1);
    let before = overview(&db, monday_noon() + 2).unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    db.execute_batch(
        "DELETE FROM goal_habits; DELETE FROM habit_occurrences; DELETE FROM habit_pauses;
         DELETE FROM habit_reminders; DELETE FROM habits; DELETE FROM goals;",
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    validate_schema(&db).unwrap();
    assert_eq!(overview(&db, monday_noon() + 2).unwrap(), before);
    assert_eq!(before.habits[0].logged_days, 1);
    assert_eq!(before.habits[0].pauses.len(), 1);
}

// ---- Wire contract ----

fn key_paths(value: &Value, prefix: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let path = format!("{prefix}.{key}");
                out.push(path.clone());
                key_paths(inner, &path, out);
            }
        }
        Value::Array(items) => {
            if let Some(first) = items.first() {
                key_paths(first, &format!("{prefix}[]"), out);
            }
        }
        _ => {}
    }
}

fn same_keys(actual: &Value, fixture: &Value) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    key_paths(actual, "", &mut a);
    key_paths(fixture, "", &mut b);
    a.sort();
    b.sort();
    assert_eq!(a, b);
}

#[test]
fn serialized_records_match_the_shared_fixture() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/goals.json")).unwrap();
    let (_temp, _profile, mut db) = open();
    let project = projects::create(
        &mut db,
        req(json!({ "id": id(), "boardId": id(), "name": "Plan" })),
        monday_noon(),
    )
    .unwrap()
    .0;
    let goal = goal(&mut db, json!({ "progressMode": "linked" }));
    let run = habit(
        &mut db,
        json!({ "showStreak": true, "reminderTime": "20:00" }),
    );
    log(&mut db, &run.id, "2027-01-04", monday_noon());
    let run = require_habit(&db, &run.id, monday_noon()).unwrap();
    let run = pause(&mut db, &run, true, monday_noon() + 1);
    pause(&mut db, &run, false, monday_noon() + 2);
    for (kind, target) in [("project", &project.project.id), ("habit", &run.id)] {
        set_goal_link(
            &mut db,
            req(json!({ "goalId": goal.id, "targetType": kind, "targetId": target, "linked": true })),
            monday_noon(),
        )
        .unwrap();
    }
    let goal = require_goal(&db, &goal.id).unwrap();
    let run = require_habit(&db, &run.id, monday_noon() + 3).unwrap();
    same_keys(&serde_json::to_value(&goal).unwrap(), &fixtures["goal"]);
    same_keys(&serde_json::to_value(&run).unwrap(), &fixtures["habit"]);
    let history = history(
        &db,
        &req(json!({ "habitId": run.id, "from": "2027-01-01", "to": "2027-01-10" })),
        monday_noon(),
    )
    .unwrap();
    same_keys(
        &serde_json::to_value(&history).unwrap(),
        &fixtures["history"],
    );
}

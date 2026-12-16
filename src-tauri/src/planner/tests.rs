use rusqlite::Connection;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::{
    db::Profile,
    schedule::{self, BlockEdit, BlockKind, NewBlock, Placement},
    tasks,
};

const NOW: i64 = 1_800_000_000_000;
const TZ: &str = "America/New_York";
const MIN: i64 = 60_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn setup() -> (tempfile::TempDir, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let connection = profile.open().unwrap();
    (temp, connection)
}

fn task(db: &mut Connection, fields: serde_json::Value) -> tasks::Task {
    let mut value = json!({ "id": id(), "title": "Synthetic task" });
    value
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    tasks::create(
        db,
        serde_json::from_value::<tasks::CreateTask>(value).unwrap(),
        NOW,
    )
    .unwrap()
    .0
}

fn block(
    db: &mut Connection,
    task_id: Option<&str>,
    date: &str,
    start: &str,
    minutes: u32,
) -> TimeBlock {
    schedule::create(
        db,
        NewBlock {
            id: id(),
            title: task_id.is_none().then(|| "Gym".into()),
            task_id: task_id.map(str::to_owned),
            area_id: None,
            kind: if task_id.is_some() {
                BlockKind::Task
            } else {
                BlockKind::Personal
            },
            placement: Placement {
                date: date.into(),
                start_time: start.into(),
                duration_minutes: minutes,
                time_zone: TZ.into(),
            },
            notes: String::new(),
        },
        NOW,
    )
    .unwrap()
    .block
}

fn query(date: &str) -> DayQuery {
    DayQuery {
        date: date.into(),
        time_zone: TZ.into(),
    }
}

fn set_window(db: &mut Connection, date: &str, start: u32, end: u32) -> DailyPlan {
    let current = plan(db, date).unwrap();
    save_plan(
        db,
        PlanUpdate {
            date: date.into(),
            expected_revision: current.revision,
            available_start_minute: start,
            available_end_minute: end,
            notes: String::new(),
            priorities: current.priorities,
        },
        NOW,
    )
    .unwrap()
    .0
}

/// Instant of a local wall time on a date in New York.
fn at(date: &str, wall: &str) -> i64 {
    let zone = time::zone(TZ, "tz").unwrap();
    time::to_instant(
        time::date(date, "d").unwrap(),
        time::wall_time(wall, "t").unwrap(),
        &zone,
    )
    .unwrap()
}

#[test]
fn plans_default_save_with_revisions_and_validate_priorities() {
    let (_temp, mut db) = setup();
    let empty = plan(&db, "2027-01-13").unwrap();
    assert_eq!(empty.revision, 0);
    assert_eq!(
        (empty.available_start_minute, empty.available_end_minute),
        (540, 1080)
    );

    let a = task(&mut db, json!({ "plannedDate": "2027-01-13" }));
    let b = task(&mut db, json!({}));
    let update = |revision, priorities: Vec<String>| PlanUpdate {
        date: "2027-01-13".into(),
        expected_revision: revision,
        available_start_minute: 480,
        available_end_minute: 1440,
        notes: "Exam week".into(),
        priorities,
    };
    let (saved, changed) =
        save_plan(&mut db, update(0, vec![a.id.clone(), b.id.clone()]), NOW).unwrap();
    assert!(changed);
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.priorities, vec![a.id.clone(), b.id.clone()]);
    assert_eq!(saved.available_end_minute, 1440);

    // A retry of the same content changes nothing; a stale revision conflicts.
    let (_, changed) =
        save_plan(&mut db, update(1, vec![a.id.clone(), b.id.clone()]), NOW).unwrap();
    assert!(!changed);
    assert_eq!(
        save_plan(&mut db, update(0, vec![]), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    let (reordered, _) =
        save_plan(&mut db, update(1, vec![b.id.clone(), a.id.clone()]), NOW).unwrap();
    assert_eq!(reordered.revision, 2);
    assert_eq!(reordered.priorities, vec![b.id.clone(), a.id.clone()]);

    let invalid = |priorities: Vec<String>, start, end| PlanUpdate {
        date: "2027-01-13".into(),
        expected_revision: 2,
        available_start_minute: start,
        available_end_minute: end,
        notes: String::new(),
        priorities,
    };
    let field = |result: Result<(DailyPlan, bool)>| result.unwrap_err().field;
    assert_eq!(
        field(save_plan(
            &mut db,
            invalid(vec![a.id.clone(), a.id.clone()], 480, 600),
            NOW
        )),
        Some("priorities")
    );
    assert_eq!(
        field(save_plan(
            &mut db,
            invalid((0..6).map(|_| id()).collect(), 480, 600),
            NOW
        )),
        Some("priorities")
    );
    assert_eq!(
        field(save_plan(&mut db, invalid(vec![id()], 480, 600), NOW)),
        Some("priorities"),
        "unknown task"
    );
    assert_eq!(
        field(save_plan(&mut db, invalid(vec![], 600, 600), NOW)),
        Some("availableEndMinute")
    );
    assert_eq!(
        field(save_plan(&mut db, invalid(vec![], 1440, 1440), NOW)),
        Some("availableStartMinute")
    );

    // A completed task may stay a priority but cannot be added as a new one.
    tasks::set_status(
        &mut db,
        tasks::StatusChange {
            id: b.id.clone(),
            status: tasks::Status::Completed,
            operation_id: id(),
        },
        NOW,
    )
    .unwrap();
    let kept = save_plan(&mut db, invalid(vec![b.id.clone()], 480, 600), NOW).unwrap();
    assert_eq!(kept.0.priorities, vec![b.id.clone()]);
    let c = task(&mut db, json!({}));
    tasks::set_status(
        &mut db,
        tasks::StatusChange {
            id: c.id.clone(),
            status: tasks::Status::Completed,
            operation_id: id(),
        },
        NOW,
    )
    .unwrap();
    let mut later = invalid(vec![b.id.clone(), c.id.clone()], 480, 600);
    later.expected_revision = 3;
    assert_eq!(field(save_plan(&mut db, later, NOW)), Some("priorities"));
}

#[test]
fn dst_days_have_23_and_25_hours_and_windows_follow_real_time() {
    let (_temp, mut db) = setup();
    for (date, hours, window) in [
        ("2027-03-14", 23, 120), // spring forward: 01:00–04:00 is two real hours
        ("2027-11-07", 25, 240), // fall back: 01:00–04:00 is four real hours
        ("2027-01-13", 24, 180),
    ] {
        set_window(&mut db, date, 60, 240);
        let day = overview(&db, &query(date), NOW).unwrap();
        assert_eq!(day.totals.day_minutes, hours * 60, "{date}");
        assert_eq!(day.totals.available_minutes, window, "{date}");
        set_window(&mut db, date, 0, 1440);
        let full = overview(&db, &query(date), NOW).unwrap();
        assert_eq!(full.totals.available_minutes, hours * 60, "{date}");
    }

    // A block from 23:00 to 01:00 counts only its part inside each day.
    block(&mut db, None, "2027-03-13", "23:00", 120);
    assert_eq!(
        overview(&db, &query("2027-03-13"), NOW)
            .unwrap()
            .totals
            .planned_minutes,
        60
    );
    assert_eq!(
        overview(&db, &query("2027-03-14"), NOW)
            .unwrap()
            .totals
            .planned_minutes,
        60
    );
    assert_eq!(
        overview(
            &db,
            &DayQuery {
                date: "2027-03-14".into(),
                time_zone: "Nowhere/City".into()
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("timeZone")
    );
}

#[test]
fn tray_groups_unscheduled_work_by_area_and_never_moves_it() {
    let (_temp, mut db) = setup();
    let date = "2027-01-13";
    let area = tasks::create_area(
        &mut db,
        serde_json::from_value(json!({ "id": id(), "name": "Classes", "color": "classes" }))
            .unwrap(),
        NOW,
    )
    .unwrap()
    .0;
    let list = tasks::create_list(
        &mut db,
        serde_json::from_value(json!({ "id": id(), "areaId": area.id, "name": "COMP 301" }))
            .unwrap(),
        NOW,
    )
    .unwrap()
    .0;
    let planned = task(
        &mut db,
        json!({ "title": "Planned", "plannedDate": date, "listId": list.id }),
    );
    let carried = task(
        &mut db,
        json!({ "title": "Carried", "plannedDate": "2027-01-11" }),
    );
    let overdue = task(
        &mut db,
        json!({ "title": "Overdue", "dueDate": "2027-01-12" }),
    );
    let soon = task(&mut db, json!({ "title": "Soon", "dueDate": "2027-01-16" }));
    task(&mut db, json!({ "title": "Far", "dueDate": "2027-01-30" }));
    task(
        &mut db,
        json!({ "title": "Later", "plannedDate": "2027-01-14", "dueDate": "2027-01-14" }),
    );
    task(&mut db, json!({ "title": "Someday", "someday": true }));
    let scheduled = task(&mut db, json!({ "title": "Scheduled", "dueDate": date }));
    block(&mut db, Some(&scheduled.id), date, "10:00", 60);

    let day = overview(&db, &query(date), NOW).unwrap();
    let reasons: Vec<(String, TrayReason)> = day
        .tray
        .iter()
        .flat_map(|group| group.tasks.iter())
        .map(|task| (task.title.clone(), task.reason))
        .collect();
    assert_eq!(reasons.len(), 4, "{reasons:?}");
    assert!(reasons.contains(&("Planned".into(), TrayReason::Planned)));
    assert!(reasons.contains(&("Carried".into(), TrayReason::Carried)));
    assert!(reasons.contains(&("Overdue".into(), TrayReason::Overdue)));
    assert!(reasons.contains(&("Soon".into(), TrayReason::DueSoon)));
    let personal = day
        .tray
        .iter()
        .find(|group| group.area_id == "00000000-0000-4000-8000-000000000001")
        .unwrap();
    assert_eq!(personal.tasks.len(), 3);
    let classes = day
        .tray
        .iter()
        .find(|group| group.area_id == area.id)
        .unwrap();
    assert_eq!(classes.color.as_deref(), Some("classes"));
    assert_eq!(classes.tasks[0].id, planned.id);

    // Reading the planner changes nothing.
    for original in [&carried, &overdue, &soon] {
        let after = tasks::require(&db, &original.id).unwrap();
        assert_eq!(after.planned_date, original.planned_date);
        assert_eq!(after.revision, original.revision);
    }
}

#[test]
fn overload_compares_committed_time_with_available_time_and_suggests_moves() {
    let (_temp, mut db) = setup();
    let date = "2027-01-13";
    set_window(&mut db, date, 9 * 60, 11 * 60); // 120 minutes available
    let due_today = task(&mut db, json!({ "title": "Due today", "dueDate": date }));
    let flexible = task(&mut db, json!({ "title": "Flexible" }));
    block(&mut db, Some(&due_today.id), date, "09:00", 60);
    let flexible_block = block(&mut db, Some(&flexible.id), date, "10:00", 30);
    let skipped = block(&mut db, None, date, "10:30", 60);
    let skipped = schedule::edit(
        &mut db,
        BlockEdit {
            id: skipped.id.clone(),
            expected_revision: skipped.revision,
            title: skipped.title.clone(),
            area_id: None,
            kind: skipped.kind,
            notes: String::new(),
            status: schedule::BlockStatus::Skipped,
        },
        NOW,
    )
    .unwrap();
    assert_eq!(skipped.block.status, schedule::BlockStatus::Skipped);

    let fits = overview(&db, &query(date), NOW).unwrap();
    assert_eq!(
        fits.totals.planned_minutes, 90,
        "skipped blocks are not planned time"
    );
    assert_eq!(fits.totals.free_minutes, 30);
    assert!(!fits.totals.overloaded);
    assert!(fits.suggestions.is_empty());

    let estimated = task(
        &mut db,
        json!({ "title": "Estimated", "plannedDate": date, "estimateMinutes": 45, "priority": 3 }),
    );
    task(
        &mut db,
        json!({ "title": "Unestimated", "plannedDate": date }),
    );
    let over = overview(&db, &query(date), NOW).unwrap();
    assert_eq!(over.totals.unscheduled_minutes, 45);
    assert_eq!(over.totals.unestimated_tasks, 1);
    assert_eq!(over.totals.committed_minutes, 135);
    assert_eq!(over.totals.free_minutes, -15);
    assert!(over.totals.overloaded);
    // Without deadlines both are candidates; the one without a priority is
    // suggested first and covers the excess.
    assert_eq!(over.suggestions.len(), 1);
    assert_eq!(over.suggestions[0].task_id, flexible.id);
    assert!(over
        .suggestions
        .iter()
        .all(|suggestion| suggestion.task_id != due_today.id));

    // Shrinking the window to 30 minutes suggests everything movable, never
    // work that is due today.
    set_window(&mut db, date, 9 * 60, 9 * 60 + 30);
    let packed = overview(&db, &query(date), NOW).unwrap();
    let ids: Vec<&str> = packed
        .suggestions
        .iter()
        .map(|s| s.task_id.as_str())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&flexible.id.as_str()));
    assert!(ids.contains(&estimated.id.as_str()));
    assert_eq!(
        packed
            .suggestions
            .iter()
            .find(|s| s.task_id == flexible.id)
            .unwrap()
            .block_id
            .as_deref(),
        Some(flexible_block.id.as_str())
    );
}

fn start_session(
    db: &mut Connection,
    block_id: Option<&str>,
    mode: FocusMode,
    minutes: u32,
    now: i64,
) -> Result<FocusResult> {
    start_focus(
        db,
        FocusStart {
            id: id(),
            task_id: None,
            block_id: block_id.map(str::to_owned),
            title: None,
            mode,
            planned_minutes: minutes,
            time_zone: TZ.into(),
        },
        now,
    )
}

fn act(
    db: &mut Connection,
    session: &str,
    action: FocusAction,
    operation: &str,
    now: i64,
) -> Result<FocusResult> {
    change_focus(
        db,
        FocusChange {
            id: session.into(),
            operation_id: operation.into(),
            action,
            note: None,
        },
        now,
    )
}

#[test]
fn focus_sessions_follow_the_state_machine_and_retries_are_idempotent() {
    let (_temp, mut db) = setup();
    let t0 = at("2027-01-13", "10:00");
    let work = task(
        &mut db,
        json!({ "title": "Finish HW6", "plannedDate": "2027-01-13" }),
    );
    let session_block = block(&mut db, Some(&work.id), "2027-01-13", "10:00", 60);
    let start = FocusStart {
        id: id(),
        task_id: None,
        block_id: Some(session_block.id.clone()),
        title: None,
        mode: FocusMode::Pomodoro,
        planned_minutes: 25,
        time_zone: TZ.into(),
    };
    let session_id = start.id.clone();
    let started = start_focus(&mut db, start, t0).unwrap();
    assert!(started.changed);
    assert_eq!(started.session.state, FocusState::Running);
    assert_eq!(
        started.session.task_id.as_deref(),
        Some(work.id.as_str()),
        "task from block"
    );
    assert_eq!(started.session.title, "Finish HW6");
    assert_eq!(started.session.local_date, "2027-01-13");

    // Retrying the start returns the same session; another start conflicts.
    let retry = start_focus(
        &mut db,
        FocusStart {
            id: session_id.clone(),
            task_id: None,
            block_id: Some(session_block.id.clone()),
            title: None,
            mode: FocusMode::Pomodoro,
            planned_minutes: 25,
            time_zone: TZ.into(),
        },
        t0 + MIN,
    )
    .unwrap();
    assert!(!retry.changed);
    let second = start_session(&mut db, None, FocusMode::DeepWork, 50, t0 + MIN).unwrap_err();
    assert_eq!(
        (second.code, second.field),
        (ErrorCode::Conflict, Some("activeSession"))
    );

    // Pause at +10, retried pause, a second pause request, resume at +15.
    let pause = id();
    let paused = act(
        &mut db,
        &session_id,
        FocusAction::Pause,
        &pause,
        t0 + 10 * MIN,
    )
    .unwrap();
    assert!(paused.changed);
    assert_eq!(paused.session.state, FocusState::Paused);
    assert_eq!(paused.session.actual_minutes, 10);
    let again = act(
        &mut db,
        &session_id,
        FocusAction::Pause,
        &pause,
        t0 + 12 * MIN,
    )
    .unwrap();
    assert!(!again.changed);
    assert_eq!(again.session.revision, paused.session.revision);
    assert!(
        !act(
            &mut db,
            &session_id,
            FocusAction::Pause,
            &id(),
            t0 + 12 * MIN
        )
        .unwrap()
        .changed
    );
    assert_eq!(
        act(
            &mut db,
            &session_id,
            FocusAction::Resume,
            &pause,
            t0 + 12 * MIN
        )
        .unwrap_err()
        .field,
        Some("operationId"),
        "an operation id cannot be reused for another action"
    );
    let resumed = act(
        &mut db,
        &session_id,
        FocusAction::Resume,
        &id(),
        t0 + 15 * MIN,
    )
    .unwrap();
    assert_eq!(resumed.session.paused_ms, 5 * MIN);
    assert_eq!(resumed.session.state, FocusState::Running);

    // The timer runs out; finishing an hour later caps the end at 25 focused minutes.
    let finish = id();
    let done = act(
        &mut db,
        &session_id,
        FocusAction::Finish,
        &finish,
        t0 + 90 * MIN,
    )
    .unwrap();
    assert_eq!(done.session.state, FocusState::Completed);
    assert_eq!(done.session.actual_minutes, 25);
    assert_eq!(done.session.ended_at, Some(t0 + 30 * MIN));
    assert!(
        !act(
            &mut db,
            &session_id,
            FocusAction::Finish,
            &finish,
            t0 + 91 * MIN
        )
        .unwrap()
        .changed
    );
    assert_eq!(
        act(
            &mut db,
            &session_id,
            FocusAction::Resume,
            &id(),
            t0 + 91 * MIN
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let events: i64 = db
        .query_row(
            "SELECT count(*) FROM focus_session_events WHERE session_id = ?1",
            [&session_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(events, 4, "start, pause, resume, finish");

    // A stop while paused counts the open pause as paused time.
    let next = start_session(&mut db, None, FocusMode::DeepWork, 50, t0 + 100 * MIN).unwrap();
    act(
        &mut db,
        &next.session.id,
        FocusAction::Pause,
        &id(),
        t0 + 120 * MIN,
    )
    .unwrap();
    let stopped = change_focus(
        &mut db,
        FocusChange {
            id: next.session.id.clone(),
            operation_id: id(),
            action: FocusAction::Stop,
            note: Some("Outlined section 2".into()),
        },
        t0 + 130 * MIN,
    )
    .unwrap();
    assert_eq!(stopped.session.actual_minutes, 20);
    assert_eq!(stopped.session.paused_ms, 10 * MIN);
    assert_eq!(stopped.session.note, "Outlined section 2");

    // Skipped and break sessions are recorded but not counted as actual work.
    let skipped = start_session(&mut db, None, FocusMode::Pomodoro, 25, t0 + 140 * MIN).unwrap();
    act(
        &mut db,
        &skipped.session.id,
        FocusAction::Skip,
        &id(),
        t0 + 145 * MIN,
    )
    .unwrap();
    let rest = start_session(&mut db, None, FocusMode::ShortBreak, 5, t0 + 150 * MIN).unwrap();
    act(
        &mut db,
        &rest.session.id,
        FocusAction::Finish,
        &id(),
        t0 + 155 * MIN,
    )
    .unwrap();

    let day = overview(&db, &query("2027-01-13"), t0 + 200 * MIN).unwrap();
    assert!(day.focus.active.is_none());
    assert_eq!(day.focus.sessions.len(), 4);
    // 25 (pomodoro on the block) + 20 (deep work); skips and breaks excluded.
    assert_eq!(day.totals.actual_minutes, 45);

    // Invalid starts.
    assert_eq!(
        start_session(&mut db, None, FocusMode::Pomodoro, 0, t0)
            .unwrap_err()
            .field,
        Some("plannedMinutes")
    );
    assert_eq!(
        start_session(&mut db, Some(&id()), FocusMode::Pomodoro, 25, t0)
            .unwrap_err()
            .field,
        Some("blockId")
    );
    assert_eq!(
        act(&mut db, &id(), FocusAction::Pause, &id(), t0)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

#[test]
fn the_database_allows_only_one_active_focus_session() {
    let (_temp, mut db) = setup();
    start_session(&mut db, None, FocusMode::Pomodoro, 25, NOW).unwrap();
    let inserted = db.execute(
        "INSERT INTO focus_sessions (id, title, mode, planned_minutes, state, started_at,
             local_date, time_zone, created_at, updated_at)
         VALUES (?1, 'Second', 'pomodoro', 25, 'running', ?2, '2027-01-15', 'UTC', ?2, ?2)",
        rusqlite::params![id(), NOW],
    );
    assert!(inserted.is_err());
}

#[test]
fn breakdown_attributes_planned_and_actual_time_to_areas() {
    let (_temp, mut db) = setup();
    let date = "2027-01-13";
    let area = tasks::create_area(
        &mut db,
        serde_json::from_value(json!({ "id": id(), "name": "Projects", "color": "projects" }))
            .unwrap(),
        NOW,
    )
    .unwrap()
    .0;
    let list = tasks::create_list(
        &mut db,
        serde_json::from_value(json!({ "id": id(), "areaId": area.id, "name": "Siamux" })).unwrap(),
        NOW,
    )
    .unwrap()
    .0;
    let project = task(&mut db, json!({ "title": "Siamux", "listId": list.id }));
    let project_block = block(&mut db, Some(&project.id), date, "13:00", 120);
    let gym = block(&mut db, None, date, "17:00", 60);
    schedule::edit(
        &mut db,
        BlockEdit {
            id: gym.id.clone(),
            expected_revision: gym.revision,
            title: gym.title.clone(),
            area_id: None,
            kind: gym.kind,
            notes: String::new(),
            status: schedule::BlockStatus::Done,
        },
        NOW,
    )
    .unwrap();
    let t0 = at(date, "13:00");
    let session = start_session(
        &mut db,
        Some(&project_block.id),
        FocusMode::DeepWork,
        50,
        t0,
    )
    .unwrap();
    act(
        &mut db,
        &session.session.id,
        FocusAction::Stop,
        &id(),
        t0 + 40 * MIN,
    )
    .unwrap();

    let day = overview(&db, &query(date), t0 + 60 * MIN).unwrap();
    let projects = day
        .breakdown
        .iter()
        .find(|item| item.area_id.as_deref() == Some(area.id.as_str()))
        .unwrap();
    assert_eq!(
        (projects.planned_minutes, projects.actual_minutes),
        (120, 40)
    );
    assert_eq!(projects.color.as_deref(), Some("projects"));
    let other = day
        .breakdown
        .iter()
        .find(|item| item.area_id.is_none())
        .unwrap();
    assert_eq!(
        (other.planned_minutes, other.actual_minutes),
        (60, 60),
        "done block counts"
    );
    assert_eq!(day.totals.actual_minutes, 100);
}

fn decision(
    candidate: &ReviewCandidate,
    choice: ReviewChoice,
    roll_to: Option<&str>,
) -> ReviewDecision {
    ReviewDecision {
        task_id: candidate.task_id.clone(),
        expected_revision: candidate.revision,
        choice,
        roll_to: roll_to.map(str::to_owned),
    }
}

#[test]
fn end_of_day_review_preserves_unfinished_work() {
    // M2 acceptance gate 5.
    let (_temp, mut db) = setup();
    let date = "2027-01-13";
    let roll = task(
        &mut db,
        json!({ "title": "Roll me", "plannedDate": date, "dueDate": "2027-01-15" }),
    );
    let keep = task(&mut db, json!({ "title": "Keep me", "plannedDate": date }));
    let unplan = task(
        &mut db,
        json!({ "title": "Unplan me", "plannedDate": date, "dueDate": "2027-02-01" }),
    );
    let finished = task(&mut db, json!({ "title": "Finished", "plannedDate": date }));
    block(&mut db, Some(&roll.id), date, "09:00", 90);
    let t_done = at(date, "15:00");
    tasks::set_status(
        &mut db,
        tasks::StatusChange {
            id: finished.id.clone(),
            status: tasks::Status::Completed,
            operation_id: id(),
        },
        t_done,
    )
    .unwrap();

    let day = overview(&db, &query(date), at(date, "21:00")).unwrap();
    let unfinished = &day.review.unfinished;
    assert_eq!(unfinished.len(), 3);
    assert_eq!(day.review.completed.len(), 1);
    let find = |task_id: &str| unfinished.iter().find(|c| c.task_id == task_id).unwrap();
    assert_eq!(find(&roll.id).planned_minutes, 90);

    let submit = |id: &str, decisions: Vec<ReviewDecision>| ReviewSubmit {
        id: id.into(),
        date: date.into(),
        time_zone: TZ.into(),
        reflection: "Good focus in the morning.".into(),
        decisions,
    };
    // Every unfinished task needs an explicit choice; nothing is dropped.
    let partial = submit_review(
        &mut db,
        submit(
            &id(),
            vec![decision(
                find(&roll.id),
                ReviewChoice::Roll,
                Some("2027-01-14"),
            )],
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(partial.code, ErrorCode::Conflict);
    let backwards = submit_review(
        &mut db,
        submit(
            &id(),
            vec![decision(find(&roll.id), ReviewChoice::Roll, Some(date))],
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(backwards.field, Some("rollTo"));
    let missing_date = submit_review(
        &mut db,
        submit(
            &id(),
            vec![decision(find(&roll.id), ReviewChoice::Roll, None)],
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(missing_date.field, Some("rollTo"));
    let stale = submit_review(
        &mut db,
        submit(
            &id(),
            vec![
                ReviewDecision {
                    expected_revision: find(&roll.id).revision + 1,
                    ..decision(find(&roll.id), ReviewChoice::Roll, Some("2027-01-14"))
                },
                decision(find(&keep.id), ReviewChoice::Keep, None),
                decision(find(&unplan.id), ReviewChoice::Unplan, None),
            ],
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    // Failed submits changed nothing.
    assert_eq!(
        tasks::require(&db, &roll.id)
            .unwrap()
            .planned_date
            .as_deref(),
        Some(date)
    );
    assert!(review_history(&db, date).unwrap().is_empty());

    let review_id = id();
    let decisions = || {
        vec![
            decision(find(&roll.id), ReviewChoice::Roll, Some("2027-01-14")),
            decision(find(&keep.id), ReviewChoice::Keep, None),
            decision(find(&unplan.id), ReviewChoice::Unplan, None),
        ]
    };
    let saved = submit_review(&mut db, submit(&review_id, decisions()), NOW).unwrap();
    assert!(saved.changed && saved.tasks_changed);
    assert_eq!(saved.review.planned_minutes, 90);
    let outcomes: Vec<(ReviewOutcome, Option<&str>)> = saved
        .review
        .items
        .iter()
        .map(|item| (item.outcome, item.rolled_to.as_deref()))
        .collect();
    assert_eq!(
        outcomes,
        vec![
            (ReviewOutcome::Rolled, Some("2027-01-14")),
            (ReviewOutcome::Kept, None),
            (ReviewOutcome::Unplanned, None),
            (ReviewOutcome::Done, None),
        ]
    );

    // Unfinished work still exists, open, with its due date unchanged.
    let rolled = tasks::require(&db, &roll.id).unwrap();
    assert_eq!(rolled.status, tasks::Status::Open);
    assert_eq!(rolled.planned_date.as_deref(), Some("2027-01-14"));
    assert_eq!(rolled.due_date.as_deref(), Some("2027-01-15"));
    let kept = tasks::require(&db, &keep.id).unwrap();
    assert_eq!(kept.planned_date.as_deref(), Some(date));
    assert_eq!(kept.revision, keep.revision, "keep changes nothing");
    let unplanned = tasks::require(&db, &unplan.id).unwrap();
    assert_eq!(unplanned.status, tasks::Status::Open);
    assert_eq!(unplanned.planned_date, None);
    assert_eq!(unplanned.due_date.as_deref(), Some("2027-02-01"));

    // A retried submit applies nothing twice.
    let retry = submit_review(&mut db, submit(&review_id, decisions()), NOW + 1).unwrap();
    assert!(!retry.changed);
    assert_eq!(
        tasks::require(&db, &roll.id).unwrap().revision,
        rolled.revision
    );

    // The rolled task is offered on its new day; the kept one stays here.
    let tomorrow = overview(&db, &query("2027-01-14"), NOW).unwrap();
    assert!(tomorrow
        .tray
        .iter()
        .flat_map(|group| &group.tasks)
        .any(|task| task.id == roll.id && task.reason == TrayReason::Planned));
    let again = overview(&db, &query(date), NOW).unwrap();
    assert_eq!(again.review.unfinished.len(), 1);
    assert_eq!(again.review.unfinished[0].task_id, keep.id);

    // A second review keeps the first in history.
    let second = submit_review(
        &mut db,
        submit(
            &id(),
            vec![decision(
                &again.review.unfinished[0],
                ReviewChoice::Roll,
                Some("2027-01-20"),
            )],
        ),
        NOW + 2,
    )
    .unwrap();
    assert!(second.changed);
    let history = review_history(&db, date).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, second.review.id);

    // Deleting a task keeps the review's record of it.
    tasks::archive(
        &mut db,
        tasks::Archive {
            id: unplan.id.clone(),
            expected_revision: unplanned.revision,
        },
        NOW,
    )
    .unwrap();
    tasks::delete_many(
        &mut db,
        serde_json::from_value(json!({ "ids": [unplan.id] })).unwrap(),
        NOW,
    )
    .unwrap();
    let first = review_history(&db, date).unwrap().pop().unwrap();
    let item = first
        .items
        .iter()
        .find(|item| item.task_title == "Unplan me")
        .unwrap();
    assert_eq!(item.task_id, None);
    assert_eq!(item.outcome, ReviewOutcome::Unplanned);
}

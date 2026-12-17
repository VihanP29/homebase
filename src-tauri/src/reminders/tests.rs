use rusqlite::Connection;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::db::Profile;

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

fn instant(date: &str, wall: &str) -> i64 {
    let zone = time::zone(TZ, "tz").unwrap();
    time::to_instant(
        time::date(date, "d").unwrap(),
        time::wall_time(wall, "t").unwrap(),
        &zone,
    )
    .unwrap()
}

fn at(date: &str, wall: &str) -> FireTime {
    FireTime {
        date: date.into(),
        time: wall.into(),
        time_zone: TZ.into(),
    }
}

fn new(title: &str, date: &str, wall: &str) -> NewReminder {
    NewReminder {
        id: id(),
        title: Some(title.into()),
        note: String::new(),
        at: at(date, wall),
        task_id: None,
        time_block_id: None,
        calendar_event_id: None,
    }
}

#[test]
fn creates_reminders_idempotently_and_resolves_local_time() {
    let (_temp, mut db) = setup();
    let now = instant("2027-03-13", "12:00");
    let request = new("Take out recycling", "2027-03-14", "02:30");
    let request_id = request.id.clone();
    let created = create(&mut db, request, now).unwrap();
    assert!(created.changed);
    let reminder = created.reminder;
    // 02:30 does not exist on the DST day: it moves forward to 03:30.
    assert_eq!(reminder.local_time, "03:30");
    assert_eq!(reminder.fire_at, instant("2027-03-14", "03:30"));
    assert_eq!(reminder.state, ReminderState::Scheduled);
    assert_eq!(reminder.due_at, Some(reminder.fire_at));

    let mut retry = new("Take out recycling", "2027-03-14", "02:30");
    retry.id = request_id.clone();
    assert!(!create(&mut db, retry, now + 1).unwrap().changed);
    let mut different = new("Take out recycling", "2027-03-14", "05:00");
    different.id = request_id;
    assert_eq!(
        create(&mut db, different, now).unwrap_err().code,
        ErrorCode::Conflict
    );

    let field =
        |db: &mut Connection, request: NewReminder| create(db, request, now).unwrap_err().field;
    assert_eq!(
        field(&mut db, new("Past", "2027-03-13", "11:00")),
        Some("time")
    );
    assert_eq!(
        field(&mut db, new(" ", "2027-03-14", "11:00")),
        Some("title")
    );
    assert_eq!(
        field(&mut db, new("x", "2027-03-14", "24:00")),
        Some("time")
    );
    let mut zone = new("x", "2027-03-14", "11:00");
    zone.at.time_zone = "Nowhere/City".into();
    assert_eq!(field(&mut db, zone), Some("timeZone"));
    let mut two = new("x", "2027-03-14", "11:00");
    two.task_id = Some(id());
    two.calendar_event_id = Some(id());
    assert_eq!(field(&mut db, two), Some("link"));
    let mut missing = new("x", "2027-03-14", "11:00");
    missing.task_id = Some(id());
    assert_eq!(field(&mut db, missing), Some("taskId"));
    let mut no_event = new("x", "2027-03-14", "11:00");
    no_event.calendar_event_id = Some(id());
    assert_eq!(field(&mut db, no_event), Some("calendarEventId"));
}

#[test]
fn linked_reminders_take_the_task_title_and_survive_task_deletion() {
    let (_temp, mut db) = setup();
    let now = instant("2027-01-13", "08:00");
    let task: tasks::NewTask = serde_json::from_value(json!({
        "id": id(), "title": "Submit HW6",
    }))
    .unwrap();
    let (task, _) = tasks::create(&mut db, task, now).unwrap();
    let mut request = new("unused", "2027-01-13", "17:00");
    request.title = None;
    request.task_id = Some(task.id.clone());
    let reminder = create(&mut db, request, now).unwrap().reminder;
    assert_eq!(reminder.title, "Submit HW6");
    assert_eq!(for_task(&db, &task.id).unwrap().len(), 1);

    tasks::archive_many(
        &mut db,
        tasks::ArchiveTasks {
            ids: vec![task.id.clone()],
        },
        now,
    )
    .unwrap();
    tasks::delete_many(
        &mut db,
        tasks::DeleteTasks {
            ids: vec![task.id.clone()],
        },
        now,
    )
    .unwrap();
    let kept = get(&db, &reminder.id).unwrap().unwrap();
    assert_eq!(kept.task_id, None);
    assert_eq!(kept.title, "Submit HW6");
    assert_eq!(kept.state, ReminderState::Scheduled);
}

#[test]
fn tick_delivers_once_and_logs_each_due_instant() {
    let (_temp, mut db) = setup();
    let now = instant("2027-01-13", "08:00");
    let reminder = create(&mut db, new("Stretch", "2027-01-13", "09:00"), now)
        .unwrap()
        .reminder;
    let early = tick(&mut db, now).unwrap();
    assert!(!early.changed());
    assert_eq!(early.next_due, Some(reminder.fire_at));
    assert_eq!(next_wake(early.next_due, now), 60_000);

    let fired = tick(&mut db, reminder.fire_at + 1_000).unwrap();
    assert_eq!(fired.delivered.len(), 1);
    assert!(fired.notifications_enabled);
    assert_eq!(fired.delivered[0].due_at, reminder.fire_at);
    assert_eq!(fired.delivered[0].reminder.state, ReminderState::Delivered);
    assert_eq!(fired.next_due, None);
    // A second pass finds nothing: delivery happens once.
    assert!(!tick(&mut db, reminder.fire_at + 2_000).unwrap().changed());

    // Snooze, then the snoozed instant is delivered and logged separately.
    let current = get(&db, &reminder.id).unwrap().unwrap();
    let snooze_at = reminder.fire_at + 5_000;
    let snoozed = snooze(
        &mut db,
        Snooze {
            id: reminder.id.clone(),
            expected_revision: current.revision,
            minutes: 10,
        },
        snooze_at,
    )
    .unwrap()
    .reminder;
    assert_eq!(snoozed.state, ReminderState::Snoozed);
    assert_eq!(snoozed.due_at, Some(snooze_at + 600_000));
    let again = tick(&mut db, snooze_at + 600_000).unwrap();
    assert_eq!(again.delivered.len(), 1);
    record_failure(&mut db, &reminder.id, snooze_at + 600_000).unwrap();
    let log = deliveries(&db, &reminder.id).unwrap();
    assert_eq!(
        log.iter().map(|entry| entry.outcome).collect::<Vec<_>>(),
        vec![Outcome::Delivered, Outcome::Failed]
    );
}

#[test]
fn launch_reconciliation_marks_missed_and_requires_acknowledgement() {
    let (_temp, mut db) = setup();
    let now = instant("2027-01-13", "08:00");
    let first = create(&mut db, new("Morning pills", "2027-01-13", "09:00"), now)
        .unwrap()
        .reminder;
    let second = create(&mut db, new("Water plants", "2027-01-13", "10:00"), now)
        .unwrap()
        .reminder;
    let recent = create(&mut db, new("Leave for class", "2027-01-13", "12:58"), now)
        .unwrap()
        .reminder;
    let later = create(&mut db, new("Evening walk", "2027-01-13", "19:00"), now)
        .unwrap()
        .reminder;
    // Homebase was closed until 13:00.
    let launch = instant("2027-01-13", "13:00");
    let reconciled = tick(&mut db, launch).unwrap();
    let missed: Vec<&str> = reconciled
        .missed
        .iter()
        .map(|fired| fired.reminder.id.as_str())
        .collect();
    assert_eq!(missed, [first.id.as_str(), second.id.as_str()]);
    // Two minutes late is within the grace period: still delivered.
    assert_eq!(reconciled.delivered[0].reminder.id, recent.id);
    assert_eq!(reconciled.next_due, Some(later.fire_at));
    // One notification for the due reminder, one summary for both missed.
    let shown = notices(&reconciled.delivered, &reconciled.missed, true);
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1].title, "2 reminders missed");

    // Missed reminders stay listed first until explicitly acknowledged.
    let listed = list(&db).unwrap();
    assert_eq!(listed[0].state, ReminderState::Missed);
    assert_eq!(listed[1].state, ReminderState::Missed);
    assert_eq!(listed[2].state, ReminderState::Delivered);
    assert_eq!(listed[3].id, later.id);
    assert_eq!(acknowledge_missed(&mut db, launch).unwrap(), 2);
    assert_eq!(list(&db).unwrap().len(), 2);
    assert_eq!(
        get(&db, &first.id).unwrap().unwrap().state,
        ReminderState::Dismissed
    );
}

#[test]
fn edits_dismissals_and_preferences_check_revisions() {
    let (_temp, mut db) = setup();
    let now = instant("2027-01-13", "08:00");
    let reminder = create(&mut db, new("Call home", "2027-01-13", "18:00"), now)
        .unwrap()
        .reminder;
    let renamed = edit(
        &mut db,
        ReminderEdit {
            id: reminder.id.clone(),
            expected_revision: reminder.revision,
            title: "Call home tonight".into(),
            note: "Ask about the weekend".into(),
            at: at("2027-01-13", "18:00"),
        },
        now,
    )
    .unwrap();
    assert!(renamed.changed);
    assert_eq!(renamed.reminder.fire_at, reminder.fire_at);
    let stale = edit(
        &mut db,
        ReminderEdit {
            id: reminder.id.clone(),
            expected_revision: reminder.revision,
            title: "x".into(),
            note: String::new(),
            at: at("2027-01-13", "18:00"),
        },
        now,
    );
    assert_eq!(stale.unwrap_err().code, ErrorCode::Conflict);

    let dismissed = dismiss(
        &mut db,
        Dismiss {
            id: reminder.id.clone(),
            expected_revision: renamed.reminder.revision,
        },
        now,
    )
    .unwrap()
    .reminder;
    assert_eq!(dismissed.state, ReminderState::Dismissed);
    assert_eq!(dismissed.due_at, None);
    // A retried dismiss is a no-op, and a dismissed reminder can't snooze.
    assert!(
        !dismiss(
            &mut db,
            Dismiss {
                id: reminder.id.clone(),
                expected_revision: renamed.reminder.revision,
            },
            now,
        )
        .unwrap()
        .changed
    );
    let snoozed = snooze(
        &mut db,
        Snooze {
            id: reminder.id.clone(),
            expected_revision: dismissed.revision,
            minutes: 5,
        },
        now,
    );
    assert_eq!(snoozed.unwrap_err().field, Some("state"));
    // Rescheduling a dismissed reminder brings it back.
    let back = edit(
        &mut db,
        ReminderEdit {
            id: reminder.id.clone(),
            expected_revision: dismissed.revision,
            title: "Call home tonight".into(),
            note: String::new(),
            at: at("2027-01-14", "18:00"),
        },
        now,
    )
    .unwrap()
    .reminder;
    assert_eq!(back.state, ReminderState::Scheduled);
    assert_eq!(back.dismissed_at, None);
    assert_eq!(
        snooze(
            &mut db,
            Snooze {
                id: reminder.id.clone(),
                expected_revision: back.revision,
                minutes: 0,
            },
            now,
        )
        .unwrap_err()
        .field,
        Some("minutes")
    );
    assert!(delete(&mut db, &reminder.id).unwrap());
    assert!(!delete(&mut db, &reminder.id).unwrap());

    // Turning notifications off still moves reminders to delivered.
    let prefs = preferences(&db).unwrap();
    assert!(prefs.notifications_enabled);
    let (off, changed) = update_preferences(
        &mut db,
        PreferencesUpdate {
            notifications_enabled: false,
            expected_revision: prefs.revision,
        },
    )
    .unwrap();
    assert!(changed && !off.notifications_enabled);
    assert_eq!(
        update_preferences(
            &mut db,
            PreferencesUpdate {
                notifications_enabled: true,
                expected_revision: prefs.revision,
            },
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let quiet = create(&mut db, new("Quiet", "2027-01-13", "09:00"), now)
        .unwrap()
        .reminder;
    let pass = tick(&mut db, quiet.fire_at).unwrap();
    assert!(!pass.notifications_enabled);
    assert!(notices(&pass.delivered, &pass.missed, pass.notifications_enabled).is_empty());
    assert_eq!(
        deliveries(&db, &quiet.id).unwrap()[0].outcome,
        Outcome::Suppressed
    );
}

#[test]
fn block_linked_reminders_use_the_block_title() {
    let (_temp, mut db) = setup();
    let now = instant("2027-01-13", "08:00");
    let block = crate::schedule::create(
        &mut db,
        serde_json::from_value(json!({
            "id": id(), "title": "Gym", "kind": "personal", "date": "2027-01-13",
            "startTime": "17:00", "durationMinutes": 60, "timeZone": TZ,
        }))
        .unwrap(),
        now,
    )
    .unwrap()
    .block;
    let mut request = new("unused", "2027-01-13", "16:45");
    request.title = None;
    request.time_block_id = Some(block.id.clone());
    let reminder = create(&mut db, request, now).unwrap().reminder;
    assert_eq!(reminder.title, "Gym");
    assert_eq!(reminder.time_block_id.as_deref(), Some(block.id.as_str()));
    crate::schedule::delete(&mut db, &block.id).unwrap();
    assert_eq!(get(&db, &reminder.id).unwrap().unwrap().time_block_id, None);
}

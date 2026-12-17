//! M2 acceptance gate (ROADMAP), at the library level. Synthetic data only.
//! The Planner, Calendar and Home widgets read time blocks through
//! `schedule::list` and `planner::overview`, which are exercised here.

use homebase::{
    calendar,
    db::Profile,
    planner::{self, DayQuery},
    recurrence, reminders,
    schedule::{self, BlockKind, NewBlock, Placement, RangeQuery, Reschedule},
    tasks::{self, Status, StatusChange},
};
use serde_json::json;
use uuid::Uuid;

const TZ: &str = "America/New_York";
/// Wednesday 2027-01-13, 15:00 in New York.
const NOW: i64 = 1_799_870_400_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn at(date: &str, start: &str, minutes: u32) -> Placement {
    Placement {
        date: date.into(),
        start_time: start.into(),
        duration_minutes: minutes,
        time_zone: TZ.into(),
    }
}

fn fetch(db: &rusqlite::Connection, id: &str) -> Result<tasks::Task, ()> {
    tasks::overview(db)
        .unwrap()
        .tasks
        .into_iter()
        .find(|t| t.id == id)
        .ok_or(())
}

fn day(date: &str) -> DayQuery {
    DayQuery {
        date: date.into(),
        time_zone: TZ.into(),
    }
}

#[test]
fn schedule_plan_recur_and_review() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();

    // 1. A task due Friday, scheduled Wednesday, keeps its due date.
    let task = tasks::create(
        &mut db,
        decode::<tasks::NewTask>(
            json!({ "id": id(), "title": "Finish HW6", "dueDate": "2027-01-15" }),
        ),
        NOW,
    )
    .unwrap()
    .0;
    let block = schedule::create(
        &mut db,
        NewBlock {
            id: id(),
            title: None,
            task_id: Some(task.id.clone()),
            area_id: None,
            kind: BlockKind::Task,
            placement: at("2027-01-13", "10:00", 90),
            notes: String::new(),
        },
        NOW,
    )
    .unwrap();
    let planned = fetch(&db, &task.id).unwrap();
    assert_eq!(planned.due_date.as_deref(), Some("2027-01-15"));
    assert_eq!(planned.planned_date.as_deref(), Some("2027-01-13"));

    // 2. One block record feeds the Planner day, the Calendar week range and
    // Home (the same range query); moving it updates all of them.
    let week = RangeQuery {
        from: "2027-01-10".into(),
        to: "2027-01-17".into(),
        time_zone: TZ.into(),
    };
    assert_eq!(
        planner::overview(&db, &day("2027-01-13"), NOW)
            .unwrap()
            .totals
            .planned_minutes,
        90
    );
    let moved = schedule::reschedule(
        &mut db,
        Reschedule {
            id: block.block.id.clone(),
            expected_revision: block.block.revision,
            placement: at("2027-01-13", "14:00", 60),
        },
        NOW + 1,
    )
    .unwrap();
    let calendar = schedule::list(&db, &week).unwrap();
    assert_eq!(calendar.len(), 1);
    assert_eq!(calendar[0].start_time, "14:00");
    assert_eq!(calendar[0], moved.block);
    assert_eq!(
        planner::overview(&db, &day("2027-01-13"), NOW)
            .unwrap()
            .totals
            .planned_minutes,
        60
    );

    // Overlap is a warning, not a rejection.
    let gym = schedule::create(
        &mut db,
        NewBlock {
            id: id(),
            title: Some("Gym".into()),
            task_id: None,
            area_id: None,
            kind: BlockKind::Personal,
            placement: at("2027-01-13", "14:30", 60),
            notes: String::new(),
        },
        NOW,
    )
    .unwrap();
    assert_eq!(gym.conflicts, vec![moved.block.id.clone()]);

    // 3. Completing a recurring occurrence does not affect later ones.
    let series = recurrence::create(
        &mut db,
        decode(json!({
            "id": id(),
            "template": { "title": "Review lecture notes", "listId": task.list_id },
            "rule": { "frequency": "daily", "startDate": "2027-01-13" },
            "anchor": "due",
            "timeZone": TZ,
        })),
        NOW,
    )
    .unwrap();
    let before = recurrence::occurrences(&db, &series.series.id, 50).unwrap();
    assert!(before.len() >= 2, "a bounded window of occurrences exists");
    let first = before
        .iter()
        .find(|o| o.occurrence_date == "2027-01-13")
        .unwrap()
        .task_id
        .clone()
        .unwrap();
    tasks::set_status(
        &mut db,
        StatusChange {
            id: first.clone(),
            status: Status::Completed,
            operation_id: id(),
        },
        NOW + 2,
    )
    .unwrap();
    recurrence::materialize_all(&mut db, NOW + 3).unwrap();
    let after = recurrence::occurrences(&db, &series.series.id, 50).unwrap();
    for occurrence in after
        .iter()
        .filter(|o| o.occurrence_date.as_str() > "2027-01-13")
    {
        let other = fetch(&db, occurrence.task_id.as_ref().unwrap()).unwrap();
        assert_eq!(other.status, Status::Open, "{}", occurrence.occurrence_date);
        assert_eq!(
            other.due_date.as_deref(),
            Some(occurrence.occurrence_date.as_str())
        );
    }
    assert_eq!(fetch(&db, &first).unwrap().status, Status::Completed);

    // 4. The end-of-day review preserves unfinished work: every unfinished
    // task needs an explicit choice, rolling moves only the planned date.
    let review_day = planner::overview(&db, &day("2027-01-13"), NOW)
        .unwrap()
        .review;
    let unfinished = review_day
        .unfinished
        .iter()
        .find(|c| c.task_id == task.id)
        .expect("the scheduled task is unfinished");
    let incomplete = planner::submit_review(
        &mut db,
        decode(json!({ "id": id(), "date": "2027-01-13", "timeZone": TZ, "decisions": [] })),
        NOW + 4,
    );
    if !review_day.unfinished.is_empty() {
        assert!(
            incomplete.is_err(),
            "a review cannot silently drop unfinished work"
        );
    }
    let decisions: Vec<_> = review_day
        .unfinished
        .iter()
        .map(|c| {
            if c.task_id == task.id {
                json!({ "taskId": c.task_id, "expectedRevision": c.revision, "choice": "roll", "rollTo": "2027-01-14" })
            } else {
                json!({ "taskId": c.task_id, "expectedRevision": c.revision, "choice": "keep" })
            }
        })
        .collect();
    let submitted = planner::submit_review(
        &mut db,
        decode(json!({ "id": id(), "date": "2027-01-13", "timeZone": TZ, "decisions": decisions })),
        NOW + 5,
    )
    .unwrap();
    assert!(submitted.changed);
    let rolled = fetch(&db, &unfinished.task_id).unwrap();
    assert_eq!(rolled.status, Status::Open);
    assert_eq!(rolled.planned_date.as_deref(), Some("2027-01-14"));
    assert_eq!(rolled.due_date.as_deref(), Some("2027-01-15"));
    let history = planner::review_history(&db, "2027-01-13").unwrap();
    assert_eq!(history.len(), 1);
    // Every unfinished task is recorded with its outcome (completed work too).
    for candidate in &review_day.unfinished {
        assert!(history[0]
            .items
            .iter()
            .any(|item| item.task_id.as_deref() == Some(candidate.task_id.as_str())));
    }

    // 5. Calendar events share the week with blocks; a reminder can link an
    // event and survives the event's deletion, unlinked.
    let lecture = calendar::create(
        &mut db,
        decode(json!({
            "id": id(), "title": "COMP 301 Lecture",
            "timing": { "allDay": false, "startDate": "2027-01-14", "startTime": "09:00",
                        "endDate": "2027-01-14", "endTime": "10:15", "timeZone": TZ },
        })),
        NOW,
    )
    .unwrap()
    .event;
    let calendar_week = calendar::list(
        &db,
        &decode(json!({ "from": "2027-01-10", "to": "2027-01-17", "timeZone": TZ })),
    )
    .unwrap();
    assert_eq!(calendar_week.occurrences.len(), 1);
    let reminder = reminders::create(
        &mut db,
        decode(json!({
            "id": id(), "date": "2027-01-14", "time": "08:45", "timeZone": TZ,
            "calendarEventId": lecture.id,
        })),
        NOW,
    )
    .unwrap()
    .reminder;
    assert_eq!(reminder.title, "COMP 301 Lecture");
    calendar::delete(
        &mut db,
        decode(json!({ "id": lecture.id, "expectedRevision": lecture.revision })),
        NOW + 6,
    )
    .unwrap();
    let kept = reminders::get(&db, &reminder.id).unwrap().unwrap();
    assert_eq!(kept.calendar_event_id, None);

    // Restart: everything persists.
    drop(db);
    drop(profile);
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    assert_eq!(schedule::list(&db, &week).unwrap().len(), 2);
    assert_eq!(planner::review_history(&db, "2027-01-13").unwrap().len(), 1);
}

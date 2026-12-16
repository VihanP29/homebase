//! M1 acceptance gate (ROADMAP): capture a categorized task, route it to a
//! list, see it in two task surfaces, complete it once, restart, back up and
//! restore. Synthetic data only. The UI widgets are client-side filters over
//! the same `tasks::overview` query exercised here.

use homebase::{
    capture::{self, ConvertRequest, NewCapture, Target},
    db::Profile,
    layout, recovery, search,
    tasks::{self, NewArea, NewList, Status, StatusChange},
};
use serde_json::json;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;
const TODAY: &str = "2027-01-15";

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap()
}

#[test]
fn capture_route_complete_restart_and_restore() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();

    // A user-defined area and list (categorization).
    let (area, _) = tasks::create_area(
        &mut db,
        NewArea {
            id: id(),
            name: "School".into(),
            color: None,
        },
        NOW,
    )
    .unwrap();
    let (list, _) = tasks::create_list(
        &mut db,
        NewList {
            id: id(),
            area_id: area.id.clone(),
            name: "COMP 301".into(),
        },
        NOW,
    )
    .unwrap();

    // Global capture (as sent by the Quick Capture window), tagged.
    let captured = capture::inbox::capture(
        &mut db,
        decode::<NewCapture>(json!({
            "id": id(), "text": "Finish HW6 design", "source": "quick_capture", "tags": ["Homework"],
        })),
        NOW + 1,
    )
    .unwrap();
    assert!(captured.created && captured.duplicate.is_none());

    // Route it to the list; a retry with the same operation returns the same task.
    let operation = id();
    let request = || {
        decode::<ConvertRequest>(json!({
            "target": "task", "listId": list.id,
            "items": [{ "itemId": captured.item.id, "operationId": operation }],
        }))
    };
    let first = capture::convert::convert(&mut db, request(), NOW + 2).unwrap();
    let retry = capture::convert::convert(&mut db, request(), NOW + 3).unwrap();
    assert_eq!(first.conversions, retry.conversions);
    assert_eq!(first.conversions[0].target_type, Target::Task);
    let task_id = first.conversions[0].task_id.clone().unwrap();

    // Plan it for today with a priority so it belongs to two widgets
    // (Today focus and Priority tasks) that read the same record.
    let task = tasks::overview(&db)
        .unwrap()
        .tasks
        .into_iter()
        .find(|task| task.id == task_id)
        .unwrap();
    assert_eq!(task.list_id, list.id);
    assert_eq!(task.tags.len(), 1, "capture tags carry over");
    let edit: tasks::TaskEdit = decode(json!({
        "id": task.id, "expectedRevision": task.revision, "listId": list.id,
        "title": task.title, "notes": "", "priority": 1, "dueDate": "2027-01-20",
        "plannedDate": TODAY, "parentTaskId": null, "estimateMinutes": null,
        "someday": false, "stage": "todo", "tags": ["Homework"],
    }));
    tasks::edit(&mut db, edit, NOW + 4).unwrap();
    let overview = tasks::overview(&db).unwrap();
    let shared: Vec<_> = overview.tasks.iter().filter(|t| t.id == task_id).collect();
    assert_eq!(shared.len(), 1, "one canonical task for every surface");
    let today_focus = overview
        .tasks
        .iter()
        .any(|t| t.planned_date.as_deref() == Some(TODAY) && t.status == Status::Open);
    let priority = overview
        .tasks
        .iter()
        .any(|t| t.priority.is_some() && t.status == Status::Open);
    assert!(today_focus && priority);
    assert_eq!(
        search::search(&db, &decode(json!({ "query": "hw6" })))
            .unwrap()
            .len(),
        1
    );

    // Complete it from one widget, then a stale second widget retries.
    let complete = |op: String| StatusChange {
        id: task_id.clone(),
        status: Status::Completed,
        operation_id: op,
    };
    assert!(
        tasks::set_status(&mut db, complete(id()), NOW + 5)
            .unwrap()
            .1
    );
    assert!(
        !tasks::set_status(&mut db, complete(id()), NOW + 6)
            .unwrap()
            .1
    );
    let transitions: i64 = db
        .query_row(
            "SELECT count(*) FROM task_transitions WHERE task_id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(transitions, 1);

    // The persisted dashboard exists alongside the tasks.
    let layout_before = layout::active(&db).unwrap();

    // Restart: state persists.
    drop(db);
    drop(profile);
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    let reopened = tasks::overview(&db).unwrap();
    let done = reopened.tasks.iter().find(|t| t.id == task_id).unwrap();
    assert_eq!(done.status, Status::Completed);

    // Back up, make a later change, restore: the backup's state returns.
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    let mut db = db;
    tasks::set_status(
        &mut db,
        StatusChange {
            id: task_id.clone(),
            status: Status::Open,
            operation_id: id(),
        },
        NOW + 7,
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    let restored = tasks::overview(&db).unwrap();
    let task = restored.tasks.iter().find(|t| t.id == task_id).unwrap();
    assert_eq!(task.status, Status::Completed);
    assert_eq!(task.list_id, list.id);
    assert_eq!(layout::active(&db).unwrap(), layout_before);
    search::verify(&db).unwrap();
}

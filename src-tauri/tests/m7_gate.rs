//! Release gate for the offline capture → task → plan → review → recovery path.
use homebase::{
    capture::{self, attachments, ConvertRequest, NewCapture},
    db::Profile,
    planner, portable_export, recovery, reviews, schedule, search, settings, tasks, timeline,
};
use serde_json::{json, Value};
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;
const DATE: &str = "2027-01-15";

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn decode<T: serde::de::DeserializeOwned>(data: Value) -> T {
    serde_json::from_value(data).unwrap()
}

#[test]
fn offline_capture_through_review_survives_restart_restore_and_scoped_export() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    settings::update(
        &mut db,
        settings::SettingsUpdate {
            expected_revision: 0,
            theme: settings::Theme::Dark,
            record_activity: true,
        },
    )
    .unwrap();

    let document = id();
    let bytes = b"Offline synthetic checklist";
    attachments::store(&mut db, &document, "checklist.txt", bytes, NOW).unwrap();
    let capture = capture::inbox::capture(&mut db, decode::<NewCapture>(json!({
        "id": id(), "text": "Assemble synthetic kit", "source": "quick_capture", "attachmentId":document,
    })), NOW).unwrap().item;
    let operation = id();
    let convert = || {
        decode::<ConvertRequest>(json!({
            "target": "task", "items": [{ "itemId":capture.id, "operationId": operation }],
        }))
    };
    let converted = capture::convert::convert(&mut db, convert(), NOW + 1).unwrap();
    let task = converted.conversions[0].task_id.as_deref().unwrap();
    assert_eq!(
        capture::convert::convert(&mut db, convert(), NOW + 2)
            .unwrap()
            .conversions,
        converted.conversions
    );

    schedule::create(
        &mut db,
        decode(json!({
            "id": id(), "kind": "task", "taskId":task,
            "date":DATE,"startTime":"10:00","durationMinutes":25,"timeZone":"UTC"
        })),
        NOW + 3,
    )
    .unwrap();
    let planned =
        planner::overview(&db, &decode(json!({"date":DATE,"timeZone":"UTC"})), NOW + 3).unwrap();
    assert_eq!(planned.totals.planned_minutes, 25);
    tasks::set_status(
        &mut db,
        decode(json!({
            "id":task,"status":"completed","operationId":id()
        })),
        NOW + 4,
    )
    .unwrap();
    let lost_reply = tasks::set_status(
        &mut db,
        decode(json!({
            "id":task,"status":"completed","operationId":id()
        })),
        NOW + 5,
    )
    .unwrap();
    assert!(!lost_reply.1);

    let day = timeline::timeline(
        &db,
        &decode(json!({"from":DATE,"to":DATE,"timeZone":"UTC"})),
    )
    .unwrap();
    let history = serde_json::to_string(&day).unwrap();
    assert!(history.contains("task.completed") && history.contains("Assemble synthetic kit"));
    let review = reviews::start(
        &mut db,
        decode(json!({"id":id(),"timeZone":"UTC"})),
        NOW + 6,
    )
    .unwrap()
    .review;
    reviews::complete(
        &mut db,
        decode(json!({
            "id": review.id, "expectedRevision":review.revision,"includeReflection":false
        })),
        NOW + 7,
    )
    .unwrap();
    let reviewed = reviews::snapshot(&db, &review.id).unwrap().unwrap();
    assert_eq!(reviewed.week.stats.tasks_completed, 1);
    let backup = recovery::create_backup(&db, profile.root()).unwrap();

    let change = tasks::set_status(
        &mut db,
        decode(json!({"id":task,"status":"open","operationId":id()})),
        NOW + 8,
    )
    .unwrap();
    assert!(change.1);
    drop(db);
    drop(profile);
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let mut db = profile.open().unwrap();
    assert_eq!(
        reviews::snapshot(&db, &review.id).unwrap().unwrap(),
        reviewed
    );
    assert_eq!(attachments::read(&db, &document).unwrap().1, bytes);
    search::verify(&db).unwrap();

    let selection = portable_export::Selection {
        scopes: vec![portable_export::Scope::Tasks],
        include_attachments: true,
    };
    let expected_preview = portable_export::preview(&db, &selection).unwrap();
    let exports = profile.root().join("exports");
    let exported = portable_export::write(
        &mut db,
        &exports,
        &portable_export::ExportRequest {
            selection,
            expected_preview,
            confirmed: true,
            include_sensitive: true,
        },
        NOW + 9,
    )
    .unwrap();
    assert_eq!(exported.records, 2);
    assert_eq!(
        std::fs::read(
            exports
                .join(exported.directory)
                .join("files")
                .join(document)
        )
        .unwrap(),
        bytes
    );
}

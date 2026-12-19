//! M5 acceptance gate (ROADMAP), at the library level. Synthetic data only.
//!
//! 1. Earlier permitted events appear in the timeline; a kind turned off is
//!    not recorded.
//! 2. No private journal text leaks (bodies, and private entries' titles):
//!    not in global search, the timeline,
//!    activity metadata, the journal widget status or timeline exports.
//!
//! 3. A completed Weekly Reset keeps a stable snapshot after later changes.
//! 4. Skipped review sections are left out.
//! 5. Pausing a habit keeps its history; paused days are never missed.

use homebase::{
    db::Profile,
    goals, journal, resources, reviews, search,
    settings::{self, SettingsUpdate, Theme},
    tasks, timeline,
};
use rusqlite::Connection;
use serde_json::json;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000; // 2027-01-15 UTC
const DAY: &str = "2027-01-15";
const SECRET: &str = "pelican-midnight-confession";

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn events(db: &Connection, kind: &str) -> i64 {
    db.query_row(
        "SELECT count(*) FROM activity_events WHERE event_type = ?1",
        [kind],
        |row| row.get(0),
    )
    .unwrap()
}

fn timeline_json(db: &Connection) -> String {
    let view = timeline::timeline(
        db,
        &decode(json!({ "from": DAY, "to": DAY, "timeZone": "UTC" })),
    )
    .unwrap();
    serde_json::to_string(&view).unwrap()
}

#[test]
fn timeline_records_permitted_events_and_journal_text_never_leaks() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::System,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();

    // 1. Permitted events reach the timeline.
    let task = tasks::create(
        &mut db,
        decode::<tasks::NewTask>(json!({ "id": id(), "title": "Submit lab report" })),
        NOW,
    )
    .unwrap()
    .0;
    tasks::set_status(
        &mut db,
        decode(json!({ "id": task.id, "status": "completed", "operationId": id() })),
        NOW + 1,
    )
    .unwrap();
    resources::create(
        &mut db,
        decode(
            json!({ "id": id(), "title": "Raft explained", "url": "https://video.example/raft" }),
        ),
        NOW + 2,
    )
    .unwrap();
    assert_eq!(events(&db, "task.completed"), 1);
    assert_eq!(events(&db, "resource.saved"), 1);
    let shown = timeline_json(&db);
    assert!(shown.contains("Submit lab report"), "{shown}");
    assert!(shown.contains("Raft explained"), "{shown}");

    // A kind the user turns off is not recorded; others still are.
    let policy = timeline::read_policy(&db).unwrap();
    timeline::update_policy(
        &mut db,
        decode(json!({ "expectedRevision": policy.revision,
                       "kinds": [{ "eventType": "resource.saved", "recording": false }] })),
        NOW + 3,
    )
    .unwrap();
    resources::create(
        &mut db,
        decode(json!({ "id": id(), "title": "Paxos made simple", "url": "https://paper.example/paxos" })),
        NOW + 4,
    )
    .unwrap();
    assert_eq!(events(&db, "resource.saved"), 1, "turned-off kind recorded");
    let second = tasks::create(
        &mut db,
        decode::<tasks::NewTask>(json!({ "id": id(), "title": "Email the TA" })),
        NOW + 5,
    )
    .unwrap()
    .0;
    tasks::set_status(
        &mut db,
        decode(json!({ "id": second.id, "status": "completed", "operationId": id() })),
        NOW + 6,
    )
    .unwrap();
    assert_eq!(events(&db, "task.completed"), 2);

    // 2. Private and standard journal entries never expose their text.
    for privacy in ["private", "standard"] {
        journal::create(
            &mut db,
            decode(json!({ "id": id(), "localDate": DAY, "entryType": "reflection",
                           // A standard entry's title is the user's choice to share (ADR-050).
                           "title": if privacy == "private" { format!("{SECRET} title") } else { "Shared plans".into() },
                           "body": format!("{SECRET} body"), "privacy": privacy })),
            NOW + 10,
        )
        .unwrap();
    }
    assert_eq!(events(&db, "journal.entry_created"), 2);
    let metadata: String = db
        .query_row(
            "SELECT group_concat(metadata_json, '') FROM activity_events",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!metadata.contains(SECRET));
    for query in [SECRET, "pelican", "confession", "title"] {
        let hits = search::search(&db, &decode(json!({ "query": query }))).unwrap();
        let text = serde_json::to_string(&hits).unwrap();
        assert!(!text.contains(SECRET), "search {query}: {text}");
    }
    let shown = timeline_json(&db);
    assert!(!shown.contains(SECRET), "{shown}");
    assert!(shown.contains("Journal entry"));
    let status = journal::status(&db, &decode(json!({ "date": DAY }))).unwrap();
    assert!(!serde_json::to_string(&status).unwrap().contains(SECRET));
    for format in ["json", "csv"] {
        let exported = timeline::export(
            &db,
            &decode(
                json!({ "from": DAY, "to": DAY, "timeZone": "UTC", "format": format,
                           "includeHidden": true, "confirmed": true }),
            ),
            NOW + 20,
        )
        .unwrap();
        assert!(!exported.text.contains(SECRET), "{format}");
        assert!(exported.count >= 4, "{format}: {}", exported.text);
    }
    // The Journal's own private search still finds it.
    let own = journal::search(&db, &decode(json!({ "query": "pelican" }))).unwrap();
    assert_eq!(own.len(), 2);
}

#[test]
fn pausing_a_habit_keeps_its_history() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    // Monday 2027-01-04, noon UTC.
    let monday = 1_799_064_000_000;
    let day = 86_400_000;
    let habit = goals::create_habit(
        &mut db,
        decode(json!({ "id": id(), "name": "Stretch", "frequency": "daily", "timezone": "UTC" })),
        monday,
    )
    .unwrap()
    .habit;
    for (offset, date) in ["2027-01-04", "2027-01-05"].iter().enumerate() {
        goals::log_day(
            &mut db,
            decode(json!({ "habitId": habit.id, "localDate": date })),
            monday + offset as i64 * day,
        )
        .unwrap();
    }
    let current = goals::require_habit(&db, &habit.id, monday + day).unwrap();
    let paused = goals::set_habit_paused(
        &mut db,
        decode(json!({ "id": habit.id, "expectedRevision": current.revision, "paused": true })),
        monday + 2 * day,
    )
    .unwrap()
    .habit;
    // Logging while paused is refused, and nothing is lost.
    assert!(goals::log_day(
        &mut db,
        decode(json!({ "habitId": habit.id, "localDate": "2027-01-06" })),
        monday + 2 * day,
    )
    .is_err());
    assert_eq!(paused.logged_days, 2);
    let resumed = goals::set_habit_paused(
        &mut db,
        decode(json!({ "id": habit.id, "expectedRevision": paused.revision, "paused": false })),
        monday + 4 * day,
    )
    .unwrap()
    .habit;
    assert_eq!(resumed.logged_days, 2);
    assert_eq!(resumed.pauses.len(), 1, "the pause is kept as history");

    let history = goals::history(
        &db,
        &decode(json!({ "habitId": habit.id, "from": "2027-01-04", "to": "2027-01-08" })),
        monday + 4 * day,
    )
    .unwrap();
    let days = serde_json::to_value(&history.days).unwrap();
    let status: Vec<&str> = days
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["status"].as_str().unwrap())
        .collect();
    assert_eq!(&status[..2], ["done", "done"]);
    assert_eq!(&status[2..5], ["paused", "paused", "paused"], "{status:?}");
    assert_eq!(history.logged_days, 2);
}

#[test]
fn weekly_reset_snapshot_is_stable_and_skipped_sections_stay_out() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let task = tasks::create(
        &mut db,
        decode::<tasks::NewTask>(json!({ "id": id(), "title": "Write design doc" })),
        NOW - 86_400_000,
    )
    .unwrap()
    .0;
    let review = reviews::start(
        &mut db,
        decode(json!({ "id": id(), "timeZone": "UTC" })),
        NOW,
    )
    .unwrap()
    .review;
    let (review, _) = reviews::edit(
        &mut db,
        decode(json!({
            "id": review.id, "expectedRevision": review.revision,
            "reflection": SECRET,
            "skippedSections": ["learning", "inbox"],
            "priorities": [{ "id": id(), "targetType": "task", "targetId": task.id }],
            "highlights": [{ "id": id(), "text": "Kept up with gym", "sourceKey": null }],
        })),
        NOW,
    )
    .unwrap();
    let (done, _) = reviews::complete(
        &mut db,
        decode(
            json!({ "id": review.id, "expectedRevision": review.revision,
                       "includeReflection": false }),
        ),
        NOW + 1,
    )
    .unwrap();
    let frozen = |db: &Connection| -> String {
        db.query_row(
            "SELECT snapshot_json FROM weekly_reviews WHERE id = ?1",
            [&done.id],
            |row| row.get(0),
        )
        .unwrap()
    };
    let before = frozen(&db);
    assert!(before.contains("Write design doc") && before.contains("Kept up with gym"));
    assert!(!before.contains(SECRET), "reflection was not included");

    // 4. Skipped sections are recorded and carry no content.
    let snapshot =
        serde_json::to_value(reviews::snapshot(&db, &done.id).unwrap().unwrap()).unwrap();
    assert_eq!(snapshot["skippedSections"], json!(["learning", "inbox"]));
    assert!(snapshot["week"]["learning"].is_null() && snapshot["week"]["inbox"].is_null());
    assert!(!snapshot["week"]["responsibilities"].is_null());

    // 3. Later changes leave the snapshot untouched, and it cannot be rewritten.
    tasks::set_status(
        &mut db,
        decode(json!({ "id": task.id, "status": "completed", "operationId": id() })),
        NOW + 2,
    )
    .unwrap();
    tasks::create(
        &mut db,
        decode::<tasks::NewTask>(json!({ "id": id(), "title": "Brand new work" })),
        NOW + 3,
    )
    .unwrap();
    assert!(db
        .execute(
            "UPDATE weekly_reviews SET snapshot_json = '{}' WHERE id = ?1",
            [&done.id]
        )
        .is_err());
    assert_eq!(frozen(&db), before);
    let again = serde_json::to_value(reviews::snapshot(&db, &done.id).unwrap().unwrap()).unwrap();
    assert_eq!(again, snapshot);
}

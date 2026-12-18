//! M4 acceptance gate (ROADMAP), at the library level. Synthetic data only.
//!
//! 1. Save a video once and link it to a project and a learning topic, with
//!    no duplicate resource however many times it is saved or linked.
//! 2. Record a learning session and resume it from where it stopped.
//! 3. A 30-minute free-time window only offers what fits, and a dismissal
//!    survives a restart.
//! 4. Explore items never carry deadlines, even when turned into a task.

use homebase::{
    db::Profile,
    explore, learning, projects,
    recommend::{
        self, EntityRef, EntityType, FeedbackInput, FeedbackKind, FreeTimeContext, SuggestMode,
        SuggestQuery, Surface, TimeWindow,
    },
    resources, tasks,
};
use rusqlite::Connection;
use serde_json::json;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;
const VIDEO: &str = "https://video.example/raft-explained";

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn half_hour(db: &Connection) -> Vec<recommend::Suggestion> {
    let set = recommend::suggest(
        db,
        &SuggestQuery {
            context: FreeTimeContext::new(TimeWindow::Short),
            seed: 7,
            skipped: Vec::new(),
            mode: SuggestMode::Best,
        },
        NOW,
    )
    .unwrap();
    set.primary.into_iter().chain(set.others).collect()
}

#[test]
fn library_learning_free_time_and_explore_work_together() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();

    // 1. One video, saved twice, linked to a project and a topic.
    let project_id = id();
    projects::create(
        &mut db,
        decode(json!({ "id": project_id, "boardId": id(), "name": "Siamux", "description": "Durable dispatch" })),
        NOW,
    )
    .unwrap();
    let saved = resources::create(
        &mut db,
        decode(
            json!({ "id": id(), "title": "Raft explained", "url": VIDEO, "projectId": project_id }),
        ),
        NOW,
    )
    .unwrap();
    assert!(saved.created && saved.linked);
    let video = saved.resource.id.clone();
    let again = resources::create(
        &mut db,
        decode(json!({ "id": id(), "title": "Raft (again)", "url": "https://VIDEO.example:443/raft-explained#t=30" })),
        NOW + 1,
    )
    .unwrap();
    assert!(again.duplicate && !again.created);
    assert_eq!(again.resource.id, video);
    // Saving it to Explore reuses the Library resource too.
    let watch = explore::create(
        &mut db,
        decode(
            json!({ "id": id(), "title": "Watch the Raft talk", "category": "video", "url": VIDEO, "libraryResourceId": id(),
                       "estimatedMinutes": 25 }),
        ),
        NOW + 2,
    )
    .unwrap();
    assert!(watch.library_duplicate);
    assert_eq!(watch.item.resource_id.as_deref(), Some(video.as_str()));

    let topic = learning::create(
        &mut db,
        decode(json!({ "id": id(), "title": "Distributed consensus" })),
        NOW + 3,
    )
    .unwrap()
    .0
    .topic
    .id;
    for attempt in 0..2 {
        let linked = learning::link_resource(
            &mut db,
            decode(json!({ "topicId": topic, "resourceId": video, "linked": true })),
            NOW + 4,
        )
        .unwrap();
        assert_eq!(linked, attempt == 0, "second link is a no-op");
        learning::link_project(
            &mut db,
            decode(json!({ "topicId": topic, "projectId": project_id, "linked": true })),
            NOW + 4,
        )
        .unwrap();
    }
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM topic_resources"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM project_topics"), 1);
    let detail = learning::detail(&db, &topic).unwrap();
    assert_eq!((detail.resources.len(), detail.projects.len()), (1, 1));
    let on_project = learning::project_topics(&db, &project_id).unwrap();
    assert_eq!(on_project.len(), 1);

    // 2. A session that stops, then resumes from where it stopped.
    let first: learning::Session = learning::start_session(
        &mut db,
        decode(json!({ "id": id(), "topicId": topic, "resume": false })),
        NOW + 10,
    )
    .unwrap()
    .0;
    learning::finish_session(
        &mut db,
        decode(json!({ "id": first.id, "expectedRevision": first.revision,
                       "nextStep": "Resume at log compaction" })),
        NOW + 10 + 40 * 60_000,
    )
    .unwrap();
    let resumed = learning::start_session(
        &mut db,
        decode(json!({ "id": id(), "topicId": topic, "resume": true })),
        NOW + 2 * 60 * 60_000,
    )
    .unwrap()
    .0;
    assert_eq!(resumed.resumed_from_id.as_deref(), Some(first.id.as_str()));
    assert_eq!(resumed.starting_point, "Resume at log compaction");
    assert!(learning::detail(&db, &topic)
        .unwrap()
        .summary
        .topic
        .last_session_at
        .is_some());

    // 3. Free time: a 30-minute window and a dismissal across restart.
    let walk = explore::create(
        &mut db,
        decode(
            json!({ "id": id(), "title": "Walk the riverside path", "category": "place",
                       "estimatedMinutes": 20 }),
        ),
        NOW + 20,
    )
    .unwrap()
    .item
    .id;
    explore::create(
        &mut db,
        decode(
            json!({ "id": id(), "title": "Watch a three-hour epic", "category": "movie_tv",
                       "estimatedMinutes": 180 }),
        ),
        NOW + 21,
    )
    .unwrap();
    let offered = half_hour(&db);
    let titles: Vec<&str> = offered.iter().map(|s| s.title.as_str()).collect();
    assert!(titles.contains(&"Walk the riverside path"), "{titles:?}");
    assert!(!titles.contains(&"Watch a three-hour epic"), "{titles:?}");
    assert!(offered.iter().all(|s| s.minutes.is_none_or(|m| m <= 30)));
    recommend::record_feedback(
        &mut db,
        FeedbackInput {
            id: id(),
            entity: EntityRef::new(EntityType::ExploreItem, walk.clone()),
            kind: FeedbackKind::Hidden,
            surface: Surface::FreeTime,
            snooze_days: None,
        },
        NOW + 22,
    )
    .unwrap();
    drop(db);
    drop(profile);
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let after: Vec<String> = half_hour(&db).into_iter().map(|s| s.title).collect();
    assert!(
        !after.iter().any(|t| t == "Walk the riverside path"),
        "{after:?}"
    );
    assert_eq!(recommend::hidden(&db).unwrap().len(), 1);

    // 4. Explore has no deadlines, and a task made from it gets none.
    let due_columns = count(
        &db,
        "SELECT count(*) FROM pragma_table_info('explore_items')
         WHERE name LIKE '%due%' OR name LIKE '%deadline%'",
    );
    assert_eq!(due_columns, 0);
    let item = explore::require(&db, &watch.item.id).unwrap();
    let task_id = id();
    explore::convert(
        &mut db,
        decode(
            json!({ "id": item.id, "operationId": id(), "confirmed": true,
                       "target": { "type": "task", "taskId": task_id } }),
        ),
        NOW + 30,
    )
    .unwrap();
    let task = tasks::overview(&db)
        .unwrap()
        .tasks
        .into_iter()
        .find(|task| task.id == task_id)
        .expect("task created");
    assert_eq!((task.due_date, task.planned_date), (None, None));
    assert!(
        explore::get(&db, &item.id).unwrap().is_some(),
        "item is kept"
    );
}

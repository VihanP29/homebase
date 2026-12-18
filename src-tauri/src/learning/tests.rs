use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::{
    capture::{
        inbox::{self as captures, NewCapture, Source},
        test_support::{count, id, open, record_activity, NOW},
        Privacy,
    },
    resources::{self, NewResource},
    ErrorCode,
};

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn topic(db: &mut Connection, title: &str) -> TopicSummary {
    create(db, req(json!({ "id": id(), "title": title })), NOW)
        .unwrap()
        .0
}

fn reload(db: &Connection, id: &str) -> TopicSummary {
    detail(db, id).unwrap().summary
}

fn project(db: &Connection, name: &str) -> String {
    let (board, project) = (id(), id());
    db.execute(
        "INSERT INTO boards (id, title, kind, created_at, updated_at) VALUES (?1, ?2, 'project', ?3, ?3)",
        params![board, name, NOW],
    )
    .unwrap();
    db.execute(
        "INSERT INTO projects (id, name, board_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![project, name, board, NOW],
    )
    .unwrap();
    project
}

fn resource(db: &mut Connection, url: &str) -> String {
    resources::create(
        db,
        NewResource {
            id: id(),
            url: Some(url.into()),
            attachment_id: None,
            title: Some("Synthetic video".into()),
            notes: None,
            content_type: None,
            tags: Vec::new(),
            project_id: None,
        },
        NOW,
    )
    .unwrap()
    .resource
    .id
}

fn capture(db: &mut Connection, text: Option<&str>, url: Option<&str>, privacy: Privacy) -> String {
    captures::capture(
        db,
        NewCapture {
            id: id(),
            text: text.map(Into::into),
            url: url.map(Into::into),
            attachment_id: None,
            source: Source::Inbox,
            privacy,
            tags: Vec::new(),
            convert: None,
        },
        NOW,
    )
    .unwrap()
    .item
    .id
}

fn code<T: std::fmt::Debug>(result: crate::Result<T>) -> (ErrorCode, Option<&'static str>) {
    let error = result.unwrap_err();
    (error.code, error.field)
}

fn set(db: &mut Connection, topic: &TopicSummary, state: &str) -> TopicSummary {
    set_state(
        db,
        req(json!({ "id": topic.topic.id, "expectedRevision": topic.topic.revision, "state": state })),
        NOW + 1,
    )
    .unwrap()
    .0
}

fn start(db: &mut Connection, topic: &str, resume: bool, at: i64) -> Session {
    start_session(
        db,
        req(json!({ "id": id(), "topicId": topic, "resume": resume })),
        at,
    )
    .unwrap()
    .0
}

fn finish(db: &mut Connection, session: &Session, fields: Value, at: i64) -> Session {
    let mut request = json!({ "id": session.id, "expectedRevision": session.revision });
    if let (Value::Object(request), Value::Object(fields)) = (&mut request, fields) {
        request.extend(fields);
    }
    finish_session(db, req(request), at).unwrap().0
}

// ---- Topics ----

#[test]
fn topics_create_idempotently_and_validate() {
    let (_temp, _profile, mut db) = open();
    let topic_id = id();
    let new = || json!({ "id": topic_id, "title": "  Database storage internals ", "category": "Systems" });
    let (first, created) = create(&mut db, req(new()), NOW).unwrap();
    assert!(created);
    assert_eq!(first.topic.title, "Database storage internals");
    assert_eq!(first.topic.state, TopicState::Curious);
    assert_eq!(first.topic.queue_position, None);
    let (retry, created) = create(&mut db, req(new()), NOW + 5).unwrap();
    assert!(!created);
    assert_eq!(retry, first);
    // The same id with different content never adopts the record.
    assert_eq!(
        code(create(
            &mut db,
            req(json!({ "id": topic_id, "title": "Other" })),
            NOW
        ))
        .0,
        ErrorCode::Conflict
    );
    for (bad, field) in [
        (json!({ "id": id(), "title": " " }), "title"),
        (json!({ "id": id(), "title": "x".repeat(201) }), "title"),
        (
            json!({ "id": id(), "title": "T", "interestLevel": 6 }),
            "interestLevel",
        ),
        (
            json!({ "id": id(), "title": "T", "estimatedMinutes": 0 }),
            "estimatedMinutes",
        ),
        (
            json!({ "id": id(), "title": "T", "areaId": id() }),
            "areaId",
        ),
        (json!({ "id": "nope", "title": "T" }), "id"),
    ] {
        assert_eq!(
            code(create(&mut db, req(bad), NOW)),
            (ErrorCode::Validation, Some(field))
        );
    }
    assert_eq!(count(&db, "SELECT count(*) FROM learning_topics"), 1);
    // Search picks the topic up through the 017 triggers.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM search_documents WHERE entity_type = 'learning_topic'"
        ),
        1
    );
}

#[test]
fn edits_check_revisions_and_archived_topics_are_read_only() {
    let (_temp, _profile, mut db) = open();
    let topic = topic(&mut db, "Go concurrency");
    let edit_req = |revision: i64, title: &str| {
        req::<TopicEdit>(json!({
            "id": topic.topic.id, "expectedRevision": revision, "title": title,
            "description": "Goroutines and channels", "motivation": "Write faster services",
            "category": "Programming", "understanding": "Basics of channels", "nextStep": "Read about select",
            "interestLevel": 4, "estimatedMinutes": 120, "areaId": null
        }))
    };
    let (edited, changed) = edit(&mut db, edit_req(0, "Go concurrency"), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!(edited.topic.revision, 1);
    assert_eq!(edited.topic.next_step, "Read about select");
    assert_eq!(edited.topic.interest_level, Some(4));
    // A stale revision is a conflict and changes nothing.
    assert_eq!(
        code(edit(&mut db, edit_req(0, "Renamed"), NOW + 2)).0,
        ErrorCode::Conflict
    );
    // An identical edit is a no-op without a revision bump.
    let (same, changed) = edit(&mut db, edit_req(1, "Go concurrency"), NOW + 3).unwrap();
    assert!(!changed);
    assert_eq!(same.topic.revision, 1);

    let (archived, changed) = set_archived(
        &mut db,
        req(json!({ "id": topic.topic.id, "expectedRevision": 1, "archived": true })),
        NOW + 4,
    )
    .unwrap();
    assert!(changed);
    assert!(archived.topic.archived_at.is_some());
    assert_eq!(
        code(edit(&mut db, edit_req(2, "Renamed"), NOW + 5)),
        (ErrorCode::Validation, Some("id"))
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM search_documents WHERE entity_type = 'learning_topic'"
        ),
        0
    );
    let (restored, changed) = set_archived(
        &mut db,
        req(json!({ "id": topic.topic.id, "expectedRevision": 2, "archived": false })),
        NOW + 6,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(restored.topic.archived_at, None);
    assert_eq!(restored.topic.next_step, "Read about select");
    // Restoring again is a no-op.
    assert!(
        !set_archived(
            &mut db,
            req(json!({ "id": topic.topic.id, "expectedRevision": 3, "archived": false })),
            NOW + 7,
        )
        .unwrap()
        .1
    );
}

#[test]
fn every_state_is_reachable_and_queue_follows_queued_and_completed() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let mut current = topic(&mut db, "Vector databases");
    for state in [
        "queued",
        "exploring",
        "in_progress",
        "revisit_later",
        "curious",
        "completed",
    ] {
        current = set(&mut db, &current, state);
        assert_eq!(
            serde_json::to_value(current.topic.state).unwrap(),
            json!(state)
        );
        match state {
            // Queued joins the queue; later states keep it until completed.
            "queued" | "exploring" | "in_progress" | "revisit_later" | "curious" => {
                assert!(current.topic.queue_position.is_some(), "{state}")
            }
            _ => assert_eq!(current.topic.queue_position, None),
        }
    }
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'learning.topic_completed'"
        ),
        1
    );
    // Setting the same state is a no-op even with a stale revision.
    let (_, changed) = set_state(
        &mut db,
        req(json!({ "id": current.topic.id, "expectedRevision": 0, "state": "completed" })),
        NOW,
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(
        code(set_state(
            &mut db,
            req(json!({ "id": current.topic.id, "expectedRevision": 0, "state": "curious" })),
            NOW,
        ))
        .0,
        ErrorCode::Conflict
    );
    assert!(serde_json::from_value::<StateChange>(
        json!({ "id": current.topic.id, "expectedRevision": 0, "state": "mastered" })
    )
    .is_err());
}

#[test]
fn queue_orders_by_position_and_refuses_stale_reorders() {
    let (_temp, _profile, mut db) = open();
    let a = topic(&mut db, "A");
    let b = topic(&mut db, "B");
    let c = topic(&mut db, "C");
    for t in [&b, &a, &c] {
        assert!(
            set_queued(&mut db, req(json!({ "id": t.topic.id, "queued": true })))
                .unwrap()
                .1
        );
    }
    // Queuing twice changes nothing.
    assert!(
        !set_queued(&mut db, req(json!({ "id": a.topic.id, "queued": true })))
            .unwrap()
            .1
    );
    let queue = overview(&db).unwrap().queue;
    assert_eq!(
        queue,
        vec![b.topic.id.clone(), a.topic.id.clone(), c.topic.id.clone()]
    );
    // Queue position never bumps the revision (it is ordering, not content).
    assert_eq!(reload(&db, &a.topic.id).topic.revision, 0);

    let wanted = vec![c.topic.id.clone(), b.topic.id.clone(), a.topic.id.clone()];
    let (reordered, changed) = reorder_queue(&mut db, req(json!({ "ids": wanted }))).unwrap();
    assert!(changed);
    assert_eq!(reordered, wanted);
    assert_eq!(overview(&db).unwrap().queue, wanted);
    // A reorder that misses, repeats or adds a topic is a conflict.
    for ids in [
        json!([c.topic.id, b.topic.id]),
        json!([c.topic.id, b.topic.id, b.topic.id]),
        json!([c.topic.id, b.topic.id, a.topic.id, id()]),
    ] {
        assert_eq!(
            code(reorder_queue(&mut db, req(json!({ "ids": ids })))).0,
            ErrorCode::Conflict
        );
    }
    // Removing keeps the others in order; re-adding goes to the end.
    set_queued(&mut db, req(json!({ "id": c.topic.id, "queued": false }))).unwrap();
    set_queued(&mut db, req(json!({ "id": c.topic.id, "queued": true }))).unwrap();
    assert_eq!(
        overview(&db).unwrap().queue,
        vec![b.topic.id.clone(), a.topic.id.clone(), c.topic.id.clone()]
    );
    // Archiving leaves the queue.
    set_archived(
        &mut db,
        req(json!({ "id": b.topic.id, "expectedRevision": 0, "archived": true })),
        NOW,
    )
    .unwrap();
    assert_eq!(
        overview(&db).unwrap().queue,
        vec![a.topic.id.clone(), c.topic.id.clone()]
    );
    assert_eq!(
        code(set_queued(
            &mut db,
            req(json!({ "id": b.topic.id, "queued": true }))
        )),
        (ErrorCode::Validation, Some("id"))
    );
}

#[test]
fn queue_and_continue_rules_are_pure_and_stable() {
    let base = |n: u8| Topic {
        id: format!("00000000-0000-4000-8000-0000000000{n:02}"),
        title: format!("Topic {n}"),
        description: String::new(),
        motivation: String::new(),
        category: String::new(),
        state: TopicState::Curious,
        understanding: String::new(),
        next_step: String::new(),
        interest_level: None,
        estimated_minutes: None,
        board_id: None,
        area_id: None,
        queue_position: None,
        last_session_at: None,
        sort_order: 0,
        created_at: i64::from(n),
        updated_at: i64::from(n),
        archived_at: None,
        revision: 0,
    };
    let topics = vec![
        Topic {
            queue_position: Some(2),
            ..base(1)
        },
        Topic {
            queue_position: Some(1),
            ..base(2)
        },
        Topic {
            queue_position: Some(1),
            ..base(3)
        },
        Topic {
            queue_position: Some(0),
            archived_at: Some(1),
            ..base(4)
        },
        Topic {
            last_session_at: Some(50),
            state: TopicState::InProgress,
            ..base(5)
        },
        Topic {
            last_session_at: Some(90),
            ..base(6)
        },
        Topic {
            last_session_at: Some(99),
            state: TopicState::Completed,
            ..base(7)
        },
        Topic {
            state: TopicState::Exploring,
            updated_at: 70,
            ..base(8)
        },
    ];
    assert_eq!(
        queue_order(&topics),
        vec![base(2).id, base(3).id, base(1).id]
    );
    assert_eq!(
        continue_order(&topics),
        vec![base(6).id, base(5).id, base(8).id]
    );
    assert_eq!(session_minutes(0, 29_999), 0);
    assert_eq!(session_minutes(0, 30_000), 1);
    assert_eq!(session_minutes(0, 45 * 60_000), 45);
    assert_eq!(session_minutes(10, 0), 0);
    let path = vec![base(7).id, base(4).id, base(5).id, base(6).id];
    assert_eq!(path_next(&path, &topics), Some(base(5).id));
    assert_eq!(path_next(&path[..2], &topics), None);
}

// ---- Links ----

#[test]
fn prerequisite_cycles_are_refused_and_related_links_are_symmetric() {
    let (_temp, _profile, mut db) = open();
    let [a, b, c] = ["Algebra", "Calculus", "Physics"].map(|t| topic(&mut db, t).topic.id);
    let link = |db: &mut Connection, topic: &str, other: &str, kind: &str, linked: bool| {
        link_topic(
            db,
            req(json!({ "topicId": topic, "otherId": other, "kind": kind, "linked": linked })),
            NOW,
        )
    };
    // Physics builds on Calculus, Calculus on Algebra.
    assert!(link(&mut db, &c, &b, "prerequisite", true).unwrap());
    assert!(link(&mut db, &b, &a, "prerequisite", true).unwrap());
    assert!(!link(&mut db, &b, &a, "prerequisite", true).unwrap());
    // Algebra cannot build on Physics or Calculus, nor on itself.
    for other in [&c, &b, &a] {
        assert_eq!(
            code(link(&mut db, &a, other, "prerequisite", true)),
            (ErrorCode::Validation, Some("otherId"))
        );
    }
    assert_eq!(count(&db, "SELECT count(*) FROM learning_prerequisites"), 2);
    let calculus = detail(&db, &b).unwrap();
    assert_eq!(
        calculus
            .prerequisites
            .iter()
            .map(|t| &t.id)
            .collect::<Vec<_>>(),
        vec![&a]
    );
    assert_eq!(
        calculus
            .dependents
            .iter()
            .map(|t| &t.id)
            .collect::<Vec<_>>(),
        vec![&c]
    );
    // Unlinking removes the cycle risk.
    assert!(link(&mut db, &c, &b, "prerequisite", false).unwrap());
    assert!(link(&mut db, &b, &c, "prerequisite", true).unwrap());

    // Related links are one row per pair, seen from both sides.
    assert!(link(&mut db, &a, &c, "related", true).unwrap());
    assert!(!link(&mut db, &c, &a, "related", true).unwrap());
    assert_eq!(count(&db, "SELECT count(*) FROM learning_related"), 1);
    assert_eq!(detail(&db, &a).unwrap().related[0].id, c);
    assert_eq!(detail(&db, &c).unwrap().related[0].id, a);
    assert!(link(&mut db, &c, &a, "related", false).unwrap());
    assert_eq!(count(&db, "SELECT count(*) FROM learning_related"), 0);
    assert!(reaches(
        &[("x".into(), "y".into()), ("y".into(), "z".into())],
        "x",
        "z"
    ));
    assert!(!reaches(&[("x".into(), "y".into())], "y", "x"));
}

#[test]
fn project_and_resource_links_never_duplicate() {
    let (_temp, _profile, mut db) = open();
    let topic = topic(&mut db, "Database internals");
    let project = project(&db, "Storage engine");
    let video = resource(&mut db, "https://video.example/btree");
    let project_link = |db: &mut Connection, linked: bool| {
        link_project(
            db,
            req(json!({ "topicId": topic.topic.id, "projectId": project, "linked": linked })),
            NOW,
        )
    };
    let resource_link = |db: &mut Connection, linked: bool| {
        link_resource(
            db,
            req(json!({ "topicId": topic.topic.id, "resourceId": video, "linked": linked })),
            NOW,
        )
    };
    assert!(project_link(&mut db, true).unwrap());
    assert!(!project_link(&mut db, true).unwrap());
    assert!(resource_link(&mut db, true).unwrap());
    assert!(!resource_link(&mut db, true).unwrap());
    // The same video in a project (Library side) does not duplicate it.
    db.execute(
        "INSERT INTO project_resources (project_id, resource_id, created_at) VALUES (?1, ?2, ?3)",
        params![project, video, NOW],
    )
    .unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM project_topics"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM topic_resources"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 1);
    let found = detail(&db, &topic.topic.id).unwrap();
    assert_eq!(found.summary.resource_count, 1);
    assert_eq!(found.summary.project_count, 1);
    assert_eq!(found.projects[0].name, "Storage engine");
    assert_eq!(found.resources[0].title, "Synthetic video");
    assert_eq!(project_topics(&db, &project).unwrap()[0].id, topic.topic.id);
    assert!(project_link(&mut db, false).unwrap());
    assert!(!project_link(&mut db, false).unwrap());
    assert!(project_topics(&db, &project).unwrap().is_empty());
    // Missing targets are refused.
    assert_eq!(
        code(link_project(
            &mut db,
            req(json!({ "topicId": topic.topic.id, "projectId": id(), "linked": true })),
            NOW,
        )),
        (ErrorCode::Validation, Some("projectId"))
    );
    assert_eq!(
        code(link_resource(
            &mut db,
            req(json!({ "topicId": topic.topic.id, "resourceId": id(), "linked": true })),
            NOW,
        )),
        (ErrorCode::Validation, Some("resourceId"))
    );
    assert_eq!(
        code(link_resource(
            &mut db,
            req(json!({ "topicId": id(), "resourceId": video, "linked": true })),
            NOW,
        )),
        (ErrorCode::Validation, Some("topicId"))
    );
}

#[test]
fn notes_are_canonical_and_linked() {
    let (_temp, _profile, mut db) = open();
    let topic = topic(&mut db, "Operating systems memory");
    let note = id();
    let capture = || json!({ "id": note, "topicId": topic.topic.id, "text": "Pages are 4 KiB\nTLB caches them" });
    assert!(capture_note(&mut db, req(capture()), NOW).unwrap());
    assert!(!capture_note(&mut db, req(capture()), NOW).unwrap());
    let notes = detail(&db, &topic.topic.id).unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].title, "Pages are 4 KiB");
    assert_eq!(count(&db, "SELECT count(*) FROM notes"), 1);
    // Unlinking keeps the note itself.
    assert!(link_note(
        &mut db,
        req(json!({ "topicId": topic.topic.id, "noteId": note, "linked": false })),
        NOW
    )
    .unwrap());
    assert_eq!(count(&db, "SELECT count(*) FROM notes"), 1);
    assert!(link_note(
        &mut db,
        req(json!({ "topicId": topic.topic.id, "noteId": note, "linked": true })),
        NOW
    )
    .unwrap());
    assert_eq!(
        code(capture_note(
            &mut db,
            req(json!({ "id": id(), "topicId": topic.topic.id, "text": " " })),
            NOW
        )),
        (ErrorCode::Validation, Some("text"))
    );
}

// ---- Items ----

#[test]
fn questions_exercises_and_milestones_track_done_without_deadlines() {
    let (_temp, _profile, mut db) = open();
    let topic = topic(&mut db, "B-trees");
    let question_id = id();
    let new = || json!({ "id": question_id, "topicId": topic.topic.id, "kind": "question", "text": "Why do B-trees minimize disk reads?" });
    let (question, created) = create_item(&mut db, req(new()), NOW).unwrap();
    assert!(created);
    assert!(!create_item(&mut db, req(new()), NOW).unwrap().1);
    create_item(&mut db, req(json!({ "id": id(), "topicId": topic.topic.id, "kind": "exercise", "text": "Implement a page cache", "details": "Optional practice" })), NOW).unwrap();
    create_item(&mut db, req(json!({ "id": id(), "topicId": topic.topic.id, "kind": "milestone", "text": "Read chapter 3" })), NOW).unwrap();
    // Items have no due date field at all.
    assert!(serde_json::from_value::<NewItem>(json!({ "id": id(), "topicId": topic.topic.id, "kind": "exercise", "text": "x", "dueDate": "2027-01-01" })).is_err());

    let (answered, changed) = edit_item(
        &mut db,
        req(json!({ "id": question.id, "expectedRevision": 0, "text": question.text, "details": "Wide nodes, shallow trees", "done": true })),
        NOW + 10,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(answered.done_at, Some(NOW + 10));
    assert_eq!(
        code(edit_item(&mut db, req(json!({ "id": question.id, "expectedRevision": 0, "text": "x", "details": "", "done": false })), NOW)).0,
        ErrorCode::Conflict
    );
    let summary = reload(&db, &topic.topic.id);
    assert_eq!((summary.open_questions, summary.answered_questions), (0, 1));
    assert_eq!((summary.exercises_done, summary.exercises_total), (0, 1));
    assert_eq!(
        (summary.milestones_reached, summary.milestones_total),
        (0, 1)
    );
    let items = detail(&db, &topic.topic.id).unwrap().items;
    assert_eq!(
        items.iter().map(|i| i.kind).collect::<Vec<_>>(),
        vec![ItemKind::Question, ItemKind::Exercise, ItemKind::Milestone]
    );

    assert!(delete_item(
        &mut db,
        req(json!({ "id": question.id, "expectedRevision": 1 }))
    )
    .unwrap());
    assert!(!delete_item(
        &mut db,
        req(json!({ "id": question.id, "expectedRevision": 1 }))
    )
    .unwrap());
    assert_eq!(
        code(create_item(
            &mut db,
            req(json!({ "id": id(), "topicId": topic.topic.id, "kind": "question", "text": "" })),
            NOW
        )),
        (ErrorCode::Validation, Some("text"))
    );
}

// ---- Knowledge board ----

#[test]
fn knowledge_board_is_a_space_root_archived_and_restored_with_its_topic() {
    let (_temp, _profile, mut db) = open();
    let topic = topic(&mut db, "Distributed systems");
    let board = id();
    let request = || json!({ "topicId": topic.topic.id, "boardId": board });
    let (with_board, created) = create_knowledge_board(&mut db, req(request()), NOW).unwrap();
    assert!(created);
    assert_eq!(with_board.topic.board_id.as_deref(), Some(board.as_str()));
    assert!(
        !create_knowledge_board(&mut db, req(request()), NOW)
            .unwrap()
            .1
    );
    assert_eq!(
        code(create_knowledge_board(
            &mut db,
            req(json!({ "topicId": topic.topic.id, "boardId": id() })),
            NOW
        ))
        .0,
        ErrorCode::Conflict
    );
    let (kind, parent, title): (String, Option<String>, String) = db
        .query_row(
            "SELECT kind, parent_board_id, title FROM boards WHERE id = ?1",
            [&board],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (kind.as_str(), parent, title.as_str()),
        ("space", None, "Distributed systems")
    );
    // Another topic cannot take an owned board.
    let other = self::topic(&mut db, "Consensus");
    assert_eq!(
        code(create_knowledge_board(
            &mut db,
            req(json!({ "topicId": other.topic.id, "boardId": board })),
            NOW
        ))
        .0,
        ErrorCode::Conflict
    );
    // The board can show the topic as a card (017 board_items kind).
    db.execute(
        "INSERT INTO board_items (id, board_id, kind, learning_topic_id, x, y, width, height, created_at, updated_at)
         VALUES (?1, ?2, 'learning_topic', ?3, 0, 0, 240, 120, ?4, ?4)",
        params![id(), board, other.topic.id, NOW],
    )
    .unwrap();

    set_archived(
        &mut db,
        req(json!({ "id": topic.topic.id, "expectedRevision": 0, "archived": true })),
        NOW + 1,
    )
    .unwrap();
    let archived: Option<i64> = db
        .query_row(
            "SELECT archived_at FROM boards WHERE id = ?1",
            [&board],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(archived, Some(NOW + 1));
    set_archived(
        &mut db,
        req(json!({ "id": topic.topic.id, "expectedRevision": 1, "archived": false })),
        NOW + 2,
    )
    .unwrap();
    let restored: Option<i64> = db
        .query_row(
            "SELECT archived_at FROM boards WHERE id = ?1",
            [&board],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(restored, None);
    assert_eq!(count(&db, "SELECT count(*) FROM board_items"), 1);
    // Renaming the topic renames the board it named.
    let current = reload(&db, &topic.topic.id);
    edit(
        &mut db,
        req(json!({ "id": topic.topic.id, "expectedRevision": current.topic.revision, "title": "Distributed storage",
            "description": "", "motivation": "", "category": "", "understanding": "", "nextStep": "",
            "interestLevel": null, "estimatedMinutes": null, "areaId": null })),
        NOW + 3,
    )
    .unwrap();
    let title: String = db
        .query_row("SELECT title FROM boards WHERE id = ?1", [&board], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(title, "Distributed storage");
}

// ---- Sessions ----

#[test]
fn only_one_session_is_open_and_start_is_idempotent() {
    let (_temp, _profile, mut db) = open();
    let a = topic(&mut db, "Rust lifetimes");
    let b = topic(&mut db, "Type theory");
    let session_id = id();
    let request = || json!({ "id": session_id, "topicId": a.topic.id });
    let (open_session, created) = start_session(&mut db, req(request()), NOW).unwrap();
    assert!(created);
    assert_eq!(open_session.ended_at, None);
    let (retry, created) = start_session(&mut db, req(request()), NOW + 9).unwrap();
    assert!(!created);
    assert_eq!(retry, open_session);
    assert_eq!(
        code(start_session(
            &mut db,
            req(json!({ "id": id(), "topicId": b.topic.id })),
            NOW
        )),
        (ErrorCode::Validation, Some("openSession"))
    );
    // The database enforces it too.
    assert!(db
        .execute(
            "INSERT INTO learning_sessions (id, topic_id, started_at, created_at, updated_at) VALUES (?1, ?2, 1, 1, 1)",
            params![id(), b.topic.id],
        )
        .is_err());
    assert_eq!(overview(&db).unwrap().open_session.unwrap().id, session_id);
    // An open session's topic cannot be archived until it is finished.
    assert_eq!(
        code(set_archived(
            &mut db,
            req(json!({ "id": a.topic.id, "expectedRevision": 0, "archived": true })),
            NOW
        )),
        (ErrorCode::Validation, Some("openSession"))
    );
    finish(&mut db, &open_session, json!({}), NOW + 60_000);
    assert!(overview(&db).unwrap().open_session.is_none());
    start(&mut db, &b.topic.id, false, NOW + 120_000);
}

#[test]
fn finishing_updates_next_step_and_last_session_atomically_and_records_activity() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let main = topic(&mut db, "Database storage internals");
    let other = topic(&mut db, "Index structures");
    let video = resource(&mut db, "https://video.example/pages");
    let session = start(&mut db, &main.topic.id, false, NOW);
    // Saving while open keeps the topic untouched.
    let (saved, changed) = save_session(
        &mut db,
        req(json!({ "id": session.id, "expectedRevision": 0, "notes": "Pages and slots" })),
        NOW + 1000,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(saved.ended_at, None);
    assert_eq!(reload(&db, &main.topic.id).topic.last_session_at, None);
    assert_eq!(
        code(finish_session(
            &mut db,
            req(json!({ "id": session.id, "expectedRevision": 0 })),
            NOW
        ))
        .0,
        ErrorCode::Conflict
    );

    let done = finish(
        &mut db,
        &saved,
        json!({
            "notes": "Pages and slots", "insights": "Clustered indexes store rows in order",
            "questionsRemaining": "How does a page split?", "nextStep": "Compare clustered and secondary indexes",
            "topicIds": [other.topic.id], "resourceIds": [video]
        }),
        NOW + 45 * 60_000,
    );
    assert_eq!(done.ended_at, Some(NOW + 45 * 60_000));
    assert_eq!(done.minutes, Some(45));
    assert_eq!(done.topic_ids, vec![other.topic.id.clone()]);
    assert_eq!(done.resource_ids, vec![video.clone()]);
    let topic = reload(&db, &main.topic.id);
    assert_eq!(
        topic.topic.next_step,
        "Compare clustered and secondary indexes"
    );
    assert_eq!(topic.topic.last_session_at, Some(NOW + 45 * 60_000));
    assert_eq!(topic.topic.revision, 1);
    assert_eq!(topic.session_count, 1);
    assert_eq!(topic.latest_session.as_ref().unwrap().minutes, 45);
    // A covered topic moves forward too, and lists the session in its history.
    assert_eq!(
        reload(&db, &other.topic.id).topic.last_session_at,
        Some(NOW + 45 * 60_000)
    );
    assert_eq!(
        detail(&db, &other.topic.id).unwrap().sessions[0].id,
        session.id
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'learning.session_completed'"
        ),
        1
    );
    // A retried finish (lost reply) changes nothing and records nothing.
    let (again, changed) = finish_session(
        &mut db,
        req(json!({ "id": session.id, "expectedRevision": 1 })),
        NOW + 99 * 60_000,
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(again, done);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'learning.session_completed'"
        ),
        1
    );
    // A finished session cannot be discarded.
    assert_eq!(
        code(discard_session(
            &mut db,
            req(json!({ "id": session.id, "expectedRevision": done.revision }))
        )),
        (ErrorCode::Validation, Some("id"))
    );
    // An empty next step keeps the topic's.
    let second = start(&mut db, &main.topic.id, false, NOW + 60 * 60_000);
    finish(
        &mut db,
        &second,
        json!({ "nextStep": "" }),
        NOW + 70 * 60_000,
    );
    assert_eq!(
        reload(&db, &main.topic.id).topic.next_step,
        "Compare clustered and secondary indexes"
    );
}

#[test]
fn a_failed_finish_rolls_back_every_change() {
    let (_temp, _profile, mut db) = open();
    let main = topic(&mut db, "Compilers");
    let session = start(&mut db, &main.topic.id, false, NOW);
    // An unknown covered topic fails after validation of text fields.
    assert_eq!(
        code(finish_session(
            &mut db,
            req(
                json!({ "id": session.id, "expectedRevision": 0, "nextStep": "Parse expressions", "topicIds": [id()] })
            ),
            NOW + 60_000,
        )),
        (ErrorCode::Validation, Some("topicIds"))
    );
    let topic = reload(&db, &main.topic.id);
    assert_eq!(
        (topic.topic.next_step.as_str(), topic.topic.last_session_at),
        ("", None)
    );
    assert!(overview(&db).unwrap().open_session.is_some());
    assert_eq!(
        code(finish_session(
            &mut db,
            req(json!({ "id": session.id, "expectedRevision": 0, "topicIds": [main.topic.id] })),
            NOW,
        )),
        (ErrorCode::Validation, Some("topicIds"))
    );
    assert_eq!(
        code(finish_session(
            &mut db,
            req(json!({ "id": session.id, "expectedRevision": 0, "nextStep": "x".repeat(1001) })),
            NOW,
        )),
        (ErrorCode::Validation, Some("nextStep"))
    );
}

#[test]
fn resume_starts_from_the_previous_stopping_point() {
    let (_temp, _profile, mut db) = open();
    let main = topic(&mut db, "Database storage internals");
    // Without history, a resume starts from the topic's next step.
    let current = reload(&db, &main.topic.id);
    edit(
        &mut db,
        req(json!({ "id": main.topic.id, "expectedRevision": current.topic.revision, "title": "Database storage internals",
            "description": "", "motivation": "", "category": "", "understanding": "", "nextStep": "Read about pages",
            "interestLevel": null, "estimatedMinutes": null, "areaId": null })),
        NOW,
    )
    .unwrap();
    let first = start(&mut db, &main.topic.id, true, NOW);
    assert_eq!(first.resumed_from_id, None);
    assert_eq!(first.starting_point, "Read about pages");
    assert_eq!(first.next_step, "Read about pages");
    finish(
        &mut db,
        &first,
        json!({ "nextStep": "Resume at clustered vs secondary indexes" }),
        NOW + 30 * 60_000,
    );

    let resumed = start(&mut db, &main.topic.id, true, NOW + 60 * 60_000);
    assert_eq!(resumed.resumed_from_id.as_deref(), Some(first.id.as_str()));
    assert_eq!(
        resumed.starting_point,
        "Resume at clustered vs secondary indexes"
    );
    // Editing the earlier session later never rewrites where this one began.
    let earlier = detail(&db, &main.topic.id)
        .unwrap()
        .sessions
        .into_iter()
        .find(|s| s.id == first.id)
        .unwrap();
    save_session(
        &mut db,
        req(json!({ "id": first.id, "expectedRevision": earlier.revision, "nextStep": "Changed" })),
        NOW,
    )
    .unwrap();
    let history = detail(&db, &main.topic.id).unwrap().sessions;
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, resumed.id);
    assert_eq!(
        history[0].starting_point,
        "Resume at clustered vs secondary indexes"
    );
    // Discarding the open session removes only it.
    assert!(discard_session(
        &mut db,
        req(json!({ "id": resumed.id, "expectedRevision": 0 }))
    )
    .unwrap());
    assert!(!discard_session(
        &mut db,
        req(json!({ "id": resumed.id, "expectedRevision": 0 }))
    )
    .unwrap());
    assert_eq!(count(&db, "SELECT count(*) FROM learning_sessions"), 1);
}

#[test]
fn overview_lists_continue_learning_and_queue_resources() {
    let (_temp, _profile, mut db) = open();
    let queued = topic(&mut db, "Queued topic");
    let active = topic(&mut db, "Active topic");
    let video = resource(&mut db, "https://video.example/queue");
    set(&mut db, &queued, "queued");
    link_resource(
        &mut db,
        req(json!({ "topicId": queued.topic.id, "resourceId": video, "linked": true })),
        NOW,
    )
    .unwrap();
    let session = start(&mut db, &active.topic.id, false, NOW);
    finish(&mut db, &session, json!({}), NOW + 600_000);
    let view = overview(&db).unwrap();
    assert_eq!(view.queue, vec![queued.topic.id.clone()]);
    assert_eq!(view.continue_learning, vec![active.topic.id.clone()]);
    assert_eq!(view.queue_resources.len(), 1);
    assert_eq!(view.queue_resources[0].resource_id, video);
    assert!(!view.settings.show_progress);
    // Done resources leave the queue's resource list.
    db.execute(
        "UPDATE resources SET reading_status = 'done' WHERE id = ?1",
        [&video],
    )
    .unwrap();
    assert!(overview(&db).unwrap().queue_resources.is_empty());
}

// ---- Paths and settings ----

#[test]
fn paths_keep_order_derive_the_next_topic_and_archive() {
    let (_temp, _profile, mut db) = open();
    let [a, b, c] =
        ["Linear algebra", "Probability", "Machine learning"].map(|t| topic(&mut db, t));
    let path_id = id();
    let new = || json!({ "id": path_id, "title": "ML foundations", "topicIds": [a.topic.id, b.topic.id, c.topic.id] });
    let (path, created) = create_path(&mut db, req(new()), NOW).unwrap();
    assert!(created);
    assert_eq!(
        path.topic_ids,
        vec![a.topic.id.clone(), b.topic.id.clone(), c.topic.id.clone()]
    );
    assert_eq!(path.next_topic_id.as_deref(), Some(a.topic.id.as_str()));
    assert!(!create_path(&mut db, req(new()), NOW).unwrap().1);
    set(&mut db, &a, "completed");
    let path = overview(&db).unwrap().paths.remove(0);
    assert_eq!(path.next_topic_id.as_deref(), Some(b.topic.id.as_str()));

    let (edited, changed) = edit_path(
        &mut db,
        req(json!({ "id": path_id, "expectedRevision": 0, "title": "ML foundations", "description": "In order",
            "topicIds": [c.topic.id, b.topic.id] })),
        NOW,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(
        edited.topic_ids,
        vec![c.topic.id.clone(), b.topic.id.clone()]
    );
    assert_eq!(edited.next_topic_id.as_deref(), Some(c.topic.id.as_str()));
    for bad in [json!([c.topic.id, c.topic.id]), json!([id()])] {
        assert_eq!(
            code(edit_path(
                &mut db,
                req(
                    json!({ "id": path_id, "expectedRevision": 1, "title": "T", "description": "", "topicIds": bad })
                ),
                NOW
            )),
            (ErrorCode::Validation, Some("topicIds"))
        );
    }
    assert_eq!(
        code(edit_path(&mut db, req(json!({ "id": path_id, "expectedRevision": 0, "title": "T", "description": "", "topicIds": [] })), NOW)).0,
        ErrorCode::Conflict
    );
    assert_eq!(detail(&db, &b.topic.id).unwrap().paths[0].id, path_id);
    let (archived, _) = set_path_archived(
        &mut db,
        req(json!({ "id": path_id, "expectedRevision": 1, "archived": true })),
        NOW,
    )
    .unwrap();
    assert!(archived.archived_at.is_some());
    assert_eq!(
        code(edit_path(
            &mut db,
            req(
                json!({ "id": path_id, "expectedRevision": 2, "title": "T", "description": "", "topicIds": [] })
            ),
            NOW
        )),
        (ErrorCode::Validation, Some("id"))
    );
    let (restored, _) = set_path_archived(
        &mut db,
        req(json!({ "id": path_id, "expectedRevision": 2, "archived": false })),
        NOW,
    )
    .unwrap();
    assert_eq!(restored.topic_ids.len(), 2);
}

#[test]
fn progress_display_is_opt_in() {
    let (_temp, _profile, mut db) = open();
    assert!(!settings(&db).unwrap().show_progress);
    let (on, changed) = edit_settings(
        &mut db,
        req(json!({ "expectedRevision": 0, "showProgress": true })),
    )
    .unwrap();
    assert!(changed);
    assert!(on.show_progress);
    assert_eq!(
        code(edit_settings(
            &mut db,
            req(json!({ "expectedRevision": 0, "showProgress": false }))
        ))
        .0,
        ErrorCode::Conflict
    );
    assert!(
        !edit_settings(
            &mut db,
            req(json!({ "expectedRevision": 0, "showProgress": true }))
        )
        .unwrap()
        .1
    );
}

// ---- Inbox ----

#[test]
fn inbox_conversion_creates_a_topic_once_and_keeps_the_capture() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let item = capture(
        &mut db,
        Some("Learn how CRDTs merge\nStart with the Shapiro paper"),
        Some("https://papers.example/crdt"),
        Privacy::Standard,
    );
    let (operation, topic_id) = (id(), id());
    let request = || json!({ "itemId": item, "operationId": operation, "topicId": topic_id, "state": "queued" });
    let first = convert_inbox_item(&mut db, req(request()), NOW).unwrap();
    assert!(first.created);
    let topic = first.topic.clone().unwrap();
    assert_eq!(topic.topic.title, "Learn how CRDTs merge");
    assert_eq!(topic.topic.description, "Start with the Shapiro paper");
    assert_eq!(topic.topic.state, TopicState::Queued);
    assert!(topic.topic.queue_position.is_some());
    // The URL became a linked Library resource.
    assert_eq!(topic.resource_count, 1);
    // The capture is kept, marked converted.
    let (state, raw): (String, String) = db
        .query_row(
            "SELECT state, raw_text FROM inbox_items WHERE id = ?1",
            [&item],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, "converted");
    assert!(raw.starts_with("Learn how CRDTs merge"));
    assert_eq!(
        topic_for_item(&db, &item).unwrap().as_deref(),
        Some(topic_id.as_str())
    );
    // A retry returns the same conversion; another conversion is refused.
    let retry = convert_inbox_item(&mut db, req(request()), NOW + 1).unwrap();
    assert!(!retry.created);
    assert_eq!(retry.topic_id, first.topic_id);
    assert_eq!(
        code(convert_inbox_item(
            &mut db,
            req(json!({ "itemId": item, "operationId": id(), "topicId": id() })),
            NOW
        ))
        .0,
        ErrorCode::Conflict
    );
    assert_eq!(count(&db, "SELECT count(*) FROM learning_topics"), 1);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'inbox.converted'"
        ),
        1
    );
}

#[test]
fn private_captures_need_a_title_and_never_leak_text() {
    let (_temp, _profile, mut db) = open();
    let item = capture(
        &mut db,
        Some("Therapy notes about learning anxiety"),
        None,
        Privacy::Private,
    );
    assert_eq!(
        code(convert_inbox_item(
            &mut db,
            req(json!({ "itemId": item, "operationId": id(), "topicId": id() })),
            NOW
        )),
        (ErrorCode::Validation, Some("title"))
    );
    assert_eq!(count(&db, "SELECT count(*) FROM learning_topics"), 0);
    let done = convert_inbox_item(
        &mut db,
        req(json!({ "itemId": item, "operationId": id(), "topicId": id(), "title": "Study habits" })),
        NOW,
    )
    .unwrap();
    let topic = done.topic.unwrap();
    assert_eq!(topic.topic.title, "Study habits");
    assert_eq!(topic.topic.description, "");
}

#[test]
fn schema_validates_and_deleting_a_topic_cascades_its_details() {
    let (_temp, _profile, mut db) = open();
    validate_schema(&db).unwrap();
    let main = topic(&mut db, "Temporary");
    create_item(
        &mut db,
        req(json!({ "id": id(), "topicId": main.topic.id, "kind": "question", "text": "Q" })),
        NOW,
    )
    .unwrap();
    let session = start(&mut db, &main.topic.id, false, NOW);
    finish(&mut db, &session, json!({}), NOW + 1);
    db.execute(
        "DELETE FROM learning_topics WHERE id = ?1",
        [&main.topic.id],
    )
    .unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM learning_items"), 0);
    assert_eq!(count(&db, "SELECT count(*) FROM learning_sessions"), 0);
    crate::db::validate_integrity(&db).unwrap();
}

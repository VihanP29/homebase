use rusqlite::{params, Connection};
use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::{capture, db::Profile, tasks::Status, workspace::EntityType};

const NOW: i64 = 1_800_000_000_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn setup() -> (tempfile::TempDir, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let connection = profile.open().unwrap();
    (temp, connection)
}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn space(db: &mut Connection, title: &str) -> String {
    let board = id();
    create(db, decode(json!({ "id": board, "title": title })), NOW).unwrap();
    board
}

fn sub_board(db: &mut Connection, parent: &str, title: &str) -> (String, String) {
    let (board, card) = (id(), id());
    create(
        db,
        decode(json!({
            "id": board, "title": title, "parentBoardId": parent,
            "card": { "itemId": card, "x": 0, "y": 0 },
        })),
        NOW,
    )
    .unwrap();
    (board, card)
}

/// A project with its root board, as Agent H creates them.
fn project(db: &mut Connection, name: &str) -> (String, String) {
    let (project, board) = (id(), id());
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
    (project, board)
}

fn task(db: &mut Connection, title: &str) -> String {
    let new: tasks::NewTask = decode(json!({ "id": id(), "title": title }));
    tasks::create(db, new, NOW).unwrap().0.id
}

fn place(db: &mut Connection, board: &str, kind: &str, target: &str) -> Item {
    create_item(
        db,
        decode(json!({
            "id": id(), "boardId": board, "kind": kind, "targetId": target,
            "x": 0, "y": 0, "width": 240, "height": 80,
        })),
        NOW,
    )
    .unwrap()
    .0
}

fn content_item(db: &mut Connection, board: &str, kind: &str, content: Value) -> Item {
    create_item(
        db,
        decode(json!({
            "id": id(), "boardId": board, "kind": kind, "content": content,
            "x": 0, "y": 0, "width": 240, "height": 120,
        })),
        NOW,
    )
    .unwrap()
    .0
}

fn item(db: &Connection, item_id: &str) -> Item {
    items::get(db, item_id).unwrap().unwrap()
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn places_every_reference_kind_and_reads_display_data() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let (project_id, _) = project(&mut db, "Siamux");
    let milestone = id();
    db.execute(
        "INSERT INTO milestones (id, project_id, title, due_date, created_at, updated_at)
         VALUES (?1, ?2, 'Lease recovery', '2027-01-15', ?3, ?3)",
        params![milestone, project_id, NOW],
    )
    .unwrap();
    let resource = id();
    db.execute(
        "INSERT INTO resources (id, kind, title, url, normalized_url, notes, created_at, updated_at)
         VALUES (?1, 'link', 'Database internals', 'https://User@Example.com:8080/db?x', 'https://example.com/db', 'Chapter 3', ?2, ?2)",
        params![resource, NOW],
    )
    .unwrap();
    let attachment = id();
    db.execute(
        "INSERT INTO attachments (id, relative_path, original_name, mime_type, byte_size, sha256, created_at)
         VALUES (?1, ?1, 'diagram.png', 'image/png', 10, ?2, ?3)",
        params![attachment, "a".repeat(64), NOW],
    )
    .unwrap();
    let inbox = id();
    db.execute(
        "INSERT INTO inbox_items (id, raw_text, source, captured_at, updated_at) VALUES (?1, 'Read the Raft paper', 'inbox', ?2, ?2)",
        params![inbox, NOW],
    )
    .unwrap();
    let note = capture::notes::create(
        &mut db,
        decode(json!({ "id": id(), "title": "Retro", "body": "Went well" })),
        NOW,
    )
    .unwrap()
    .0
    .id;
    let private = capture::notes::create(
        &mut db,
        decode(json!({ "id": id(), "body": "secret", "privacy": "private" })),
        NOW,
    )
    .unwrap()
    .0
    .id;
    let other = space(&mut db, "Elsewhere");
    let task_id = task(&mut db, "Write notes");

    let placements = [
        ("task", task_id.as_str()),
        ("note", note.as_str()),
        ("note", private.as_str()),
        ("milestone", milestone.as_str()),
        ("resource", resource.as_str()),
        ("attachment", attachment.as_str()),
        ("board", other.as_str()),
        ("project", project_id.as_str()),
        ("inbox_item", inbox.as_str()),
    ];
    for (kind, target) in placements {
        let placed = place(&mut db, &board, kind, target);
        assert_eq!(placed.state, TargetState::Ok, "{kind}");
        assert_eq!(placed.target_id.as_deref(), Some(target));
        assert!(placed.entity.is_some(), "{kind}");
    }
    let board_view = view(&db, &board).unwrap();
    assert_eq!(board_view.items.len(), placements.len());
    let entity = |index: usize| board_view.items[index].entity.clone().unwrap();
    assert!(
        matches!(entity(0), EntityView::Task { title, status: Status::Open, .. } if title == "Write notes")
    );
    assert!(
        matches!(entity(2), EntityView::Note { title, excerpt, private: true, .. } if title == "Private note" && excerpt.is_empty())
    );
    assert!(
        matches!(entity(3), EntityView::Milestone { project_name, .. } if project_name == "Siamux")
    );
    assert!(
        matches!(entity(4), EntityView::Resource { host: Some(host), notes, .. } if host == "example.com" && notes == "Chapter 3")
    );
    assert!(
        matches!(entity(5), EntityView::Attachment { mime_type, .. } if mime_type == "image/png")
    );
    assert!(matches!(entity(6), EntityView::Board { card_count: 0, .. }));
    assert!(
        matches!(entity(8), EntityView::InboxItem { text, state, .. } if text == "Read the Raft paper" && state == "inbox")
    );
    // Each placement increments z so later cards stack on top.
    let zs: Vec<i64> = board_view.items.iter().map(|item| item.z).collect();
    assert!(zs.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn m4_cards_show_topics_explore_items_and_collections() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Interests");
    let (topic, item, collection, resource) = (id(), id(), id(), id());
    db.execute_batch(&format!(
        "INSERT INTO learning_topics (id, title, state, next_step, created_at, updated_at)
             VALUES ('{topic}', 'Compilers', 'exploring', 'Read chapter 2', {NOW}, {NOW});
         INSERT INTO explore_items (id, title, category, created_at, updated_at)
             VALUES ('{item}', 'Somi Cafe', 'restaurant', {NOW}, {NOW});
         INSERT INTO resource_collections (id, title, created_at, updated_at)
             VALUES ('{collection}', 'Systems reading', {NOW}, {NOW});
         INSERT INTO resources (id, kind, title, url, normalized_url, created_at, updated_at)
             VALUES ('{resource}', 'link', 'Raft', 'https://raft.github.io/', 'https://raft.github.io/', {NOW}, {NOW});
         INSERT INTO collection_resources (collection_id, resource_id, created_at)
             VALUES ('{collection}', '{resource}', {NOW});"
    ))
    .unwrap();
    for (kind, target) in [
        ("learning_topic", topic.as_str()),
        ("explore_item", item.as_str()),
        ("collection", collection.as_str()),
    ] {
        let placed = place(&mut db, &board, kind, target);
        assert_eq!(placed.state, TargetState::Ok, "{kind}");
        assert_eq!(placed.target_id.as_deref(), Some(target), "{kind}");
    }
    let items = view(&db, &board).unwrap().items;
    assert!(
        matches!(&items[0].entity, Some(EntityView::LearningTopic { title, state, next_step, .. })
            if title == "Compilers" && state == "exploring" && next_step == "Read chapter 2")
    );
    assert!(
        matches!(&items[1].entity, Some(EntityView::ExploreItem { category, state, .. })
            if category == "restaurant" && state == "saved")
    );
    assert!(matches!(
        &items[2].entity,
        Some(EntityView::Collection {
            resource_count: 1,
            ..
        })
    ));
    // Archiving the topic greys its card; deleting the item leaves a missing card.
    db.execute(
        "UPDATE learning_topics SET archived_at = ?1 WHERE id = ?2",
        params![NOW, topic],
    )
    .unwrap();
    db.execute("DELETE FROM explore_items WHERE id = ?1", [&item])
        .unwrap();
    let items = view(&db, &board).unwrap().items;
    assert_eq!(items[0].state, TargetState::Archived);
    assert_eq!(items[1].state, TargetState::Missing);
}

#[test]
fn missing_targets_are_refused_and_deleted_targets_stay_as_missing_cards() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let error = create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": board, "kind": "milestone", "targetId": id(),
            "x": 0, "y": 0, "width": 240, "height": 80,
        })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("entityId"));
    // A board cannot hold itself; a reference kind needs a target.
    let error = create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": board, "kind": "board", "targetId": board,
            "x": 0, "y": 0, "width": 240, "height": 80,
        })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("entityId"));
    let error = create_item(
        &mut db,
        decode(json!({ "id": id(), "boardId": board, "kind": "task", "x": 0, "y": 0, "width": 240, "height": 80 })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("kind"));

    let task_id = task(&mut db, "Archive me");
    let card = place(&mut db, &board, "task", &task_id);
    let revision = tasks::get(&db, &task_id).unwrap().unwrap().revision;
    tasks::archive(
        &mut db,
        decode(json!({ "id": task_id, "expectedRevision": revision })),
        NOW,
    )
    .unwrap();
    assert_eq!(item(&db, &card.id).state, TargetState::Archived);
    db.execute("DELETE FROM tasks WHERE id = ?1", [&task_id])
        .unwrap();
    let missing = item(&db, &card.id);
    assert_eq!(missing.state, TargetState::Missing);
    assert_eq!(
        (missing.kind, missing.target_id, missing.entity),
        (ItemKind::Task, None, None)
    );
}

#[test]
fn a_task_placed_twice_completes_everywhere_and_removal_keeps_it() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let (other, _) = sub_board(&mut db, &board, "Details");
    let task_id = task(&mut db, "Measure queue latency");
    let first = place(&mut db, &board, "task", &task_id);
    let second = place(&mut db, &other, "task", &task_id);
    let operation = id();
    let (done, changes) = set_task_status(
        &mut db,
        decode(json!({ "taskId": task_id, "status": "completed", "operationId": operation })),
        NOW + 1,
    )
    .unwrap();
    assert_eq!(done.status, Status::Completed);
    assert!(changes.tasks && changes.boards);
    // A retried completion changes nothing.
    let (_, changes) = set_task_status(
        &mut db,
        decode(json!({ "taskId": task_id, "status": "completed", "operationId": operation })),
        NOW + 2,
    )
    .unwrap();
    assert_eq!(changes, Changes::NONE);
    for card in [&first, &second] {
        assert!(matches!(
            item(&db, &card.id).entity,
            Some(EntityView::Task {
                status: Status::Completed,
                ..
            })
        ));
    }
    remove_items(
        &mut db,
        decode(json!({ "boardId": board, "items": [{ "id": first.id, "expectedRevision": first.revision }] })),
        NOW,
    )
    .unwrap();
    assert!(items::get(&db, &first.id).unwrap().is_none());
    assert!(
        tasks::get(&db, &task_id).unwrap().is_some(),
        "the task survives"
    );
    assert!(items::get(&db, &second.id).unwrap().is_some());
    // Removal is retry-safe.
    let again = remove_items(
        &mut db,
        decode(json!({ "boardId": board, "items": [{ "id": first.id, "expectedRevision": first.revision }] })),
        NOW,
    )
    .unwrap();
    assert_eq!(again, Changes::NONE);
}

#[test]
fn tasks_and_notes_created_on_a_board_are_canonical_and_idempotent() {
    let (_temp, mut db) = setup();
    let (project_id, root) = project(&mut db, "Siamux");
    let (child, _) = sub_board(&mut db, &root, "Reliability");
    let request = json!({
        "id": id(), "boardId": child, "kind": "task", "x": 16, "y": 32, "width": 240, "height": 64,
        "newTask": { "id": id(), "title": "Add failure-injection test", "priority": 1 },
    });
    let (card, changes) = create_item(&mut db, decode(request.clone()), NOW).unwrap();
    assert!(changes.tasks && changes.boards);
    let task_id = card.target_id.clone().unwrap();
    let project_of_task: Option<String> = db
        .query_row(
            "SELECT project_id FROM tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        project_of_task,
        Some(project_id),
        "sub-board tasks belong to the project"
    );
    assert!(tasks::overview(&db)
        .unwrap()
        .tasks
        .iter()
        .any(|task| task.id == task_id));
    let (retry, changes) = create_item(&mut db, decode(request), NOW).unwrap();
    assert_eq!((retry.id, changes), (card.id.clone(), Changes::NONE));
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);
    // The same placement id for different content is a conflict.
    let conflict = create_item(
        &mut db,
        decode(json!({
            "id": card.id, "boardId": child, "kind": "label", "content": { "text": "x", "style": "text" },
            "x": 0, "y": 0, "width": 240, "height": 64,
        })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(conflict.code, ErrorCode::Conflict);

    // In a custom space a new task has no project.
    let ideas = space(&mut db, "Ideas");
    let (card, _) = create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": ideas, "kind": "task", "x": 0, "y": 0, "width": 240, "height": 64,
            "newTask": { "id": id(), "title": "Loose idea" },
        })),
        NOW,
    )
    .unwrap();
    let project_of_task: Option<String> = db
        .query_row(
            "SELECT project_id FROM tasks WHERE id = ?1",
            [card.target_id.unwrap()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(project_of_task, None);

    let (note_card, changes) = create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": ideas, "kind": "note", "x": 0, "y": 0, "width": 240, "height": 160,
            "newNote": { "id": id(), "title": "Architecture note", "body": "Leases expire after 30 s." },
        })),
        NOW,
    )
    .unwrap();
    assert!(changes.capture);
    assert!(
        capture::notes::get(&db, note_card.target_id.as_deref().unwrap())
            .unwrap()
            .is_some()
    );
}

#[test]
fn content_kinds_validate_their_bounded_json() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let valid = [
        ("label", json!({ "text": "Overview", "style": "heading" })),
        (
            "code",
            json!({ "title": "handler", "language": "rust", "code": "fn main() {}" }),
        ),
        (
            "table",
            json!({ "title": "Latency", "columns": ["Queue", "p95"], "rows": [["jobs", "18 ms"]] }),
        ),
        (
            "shape",
            json!({ "text": "API", "shape": "diamond", "tone": "violet" }),
        ),
        ("column", json!({ "title": "Doing" })),
        ("group", json!({ "title": "Research" })),
        (
            "decision_log",
            json!({ "title": "Decisions", "entries": [
            { "id": id(), "title": "Lease tokens", "detail": "Only the current attempt commits.", "status": "accepted", "date": "2026-12-01" }
        ] }),
        ),
    ];
    for (kind, content) in &valid {
        let created = content_item(&mut db, &board, kind, content.clone());
        assert_eq!(created.state, TargetState::Content);
        assert_eq!(&created.content, content, "{kind} is stored canonically");
    }
    let invalid = [
        ("label", json!({ "text": "  ", "style": "text" })),
        ("label", json!({ "text": "x", "style": "text", "extra": 1 })),
        (
            "code",
            json!({ "title": "", "language": "rust", "code": "x".repeat(20_001) }),
        ),
        ("table", json!({ "title": "", "columns": [], "rows": [] })),
        (
            "table",
            json!({ "title": "", "columns": ["a", "b"], "rows": [["only one"]] }),
        ),
        (
            "shape",
            json!({ "text": "API", "shape": "star", "tone": "violet" }),
        ),
        (
            "decision_log",
            json!({ "title": "D", "entries": [{ "id": "nope", "title": "x", "status": "accepted" }] }),
        ),
        (
            "decision_log",
            json!({ "title": "D", "entries": [{ "id": id(), "title": "x", "status": "accepted", "date": "2026-02-30" }] }),
        ),
    ];
    for (kind, content) in invalid {
        let error = create_item(
            &mut db,
            decode(json!({
                "id": id(), "boardId": board, "kind": kind, "content": content,
                "x": 0, "y": 0, "width": 240, "height": 120,
            })),
            NOW,
        )
        .unwrap_err();
        assert_eq!(error.field, Some("content"), "{kind}");
    }
    // Geometry is bounded like the schema.
    let error = create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": board, "kind": "column", "content": { "title": "x" },
            "x": 0, "y": 0, "width": 10, "height": 120,
        })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("size"));
}

#[test]
fn batched_moves_commit_together_or_not_at_all() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let a = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "A", "style": "text" }),
    );
    let b = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "B", "style": "text" }),
    );
    let (moved, changes) = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [
            { "id": a.id, "expectedRevision": 0, "x": 160, "y": 48 },
            { "id": b.id, "expectedRevision": 0, "width": 320, "height": 96, "z": 99 },
        ] })),
        NOW + 1,
    )
    .unwrap();
    assert!(changes.boards);
    assert_eq!((moved[0].x, moved[0].y, moved[0].revision), (160, 48, 1));
    assert_eq!((moved[1].width, moved[1].height, moved[1].z), (320, 96, 99));
    // A stale revision anywhere rolls back the whole batch.
    let error = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [
            { "id": a.id, "expectedRevision": 1, "x": 999 },
            { "id": b.id, "expectedRevision": 0, "x": 999 },
        ] })),
        NOW + 2,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(item(&db, &a.id).x, 160, "first change rolled back");
    // Invalid geometry anywhere also rolls back.
    let error = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [
            { "id": a.id, "expectedRevision": 1, "x": 0 },
            { "id": b.id, "expectedRevision": 1, "x": 2_000_000 },
        ] })),
        NOW + 2,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("position"));
    assert_eq!(item(&db, &a.id).x, 160);
    // An unchanged batch records nothing; duplicates are refused.
    let (_, changes) = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": a.id, "expectedRevision": 1, "x": 160 }] })),
        NOW,
    )
    .unwrap();
    assert_eq!(changes, Changes::NONE);
    let error = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [
            { "id": a.id, "expectedRevision": 1 }, { "id": a.id, "expectedRevision": 1 },
        ] })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("changes"));
    // Items of another board cannot ride along.
    let other = space(&mut db, "Other");
    let c = content_item(
        &mut db,
        &other,
        "label",
        json!({ "text": "C", "style": "text" }),
    );
    let error = update_items(
        &mut db,
        decode(
            json!({ "boardId": board, "changes": [{ "id": c.id, "expectedRevision": 0, "x": 1 }] }),
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("changes"));
}

#[test]
fn coordinates_persist_across_reopening_the_profile() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let board = space(&mut db, "Ideas");
    let card = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "A", "style": "text" }),
    );
    update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": card.id, "expectedRevision": 0, "x": 320, "y": -64, "width": 400 }] })),
        NOW,
    )
    .unwrap();
    save_viewport(
        &mut db,
        &board,
        Viewport {
            x: -120.5,
            y: 40.0,
            zoom: 1.5,
        },
    )
    .unwrap();
    drop(db);
    let db = profile.open().unwrap();
    let reopened = view(&db, &board).unwrap();
    assert_eq!(
        (
            reopened.items[0].x,
            reopened.items[0].y,
            reopened.items[0].width
        ),
        (320, -64, 400)
    );
    assert_eq!(
        reopened.viewport,
        Viewport {
            x: -120.5,
            y: 40.0,
            zoom: 1.5
        }
    );
    assert_eq!(
        reopened.board.revision, 0,
        "viewport is view state, not an edit"
    );
}

#[test]
fn viewport_is_validated() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    for viewport in [
        Viewport {
            x: f64::NAN,
            y: 0.0,
            zoom: 1.0,
        },
        Viewport {
            x: 0.0,
            y: 0.0,
            zoom: 5.0,
        },
        Viewport {
            x: 0.0,
            y: 0.0,
            zoom: 0.01,
        },
    ] {
        assert_eq!(
            save_viewport(&mut db, &board, viewport).unwrap_err().field,
            Some("viewport")
        );
    }
    assert_eq!(
        save_viewport(
            &mut db,
            &id(),
            Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0
            }
        )
        .unwrap_err()
        .code,
        ErrorCode::NotFound
    );
}

#[test]
fn containers_hold_items_of_their_board_and_removal_ungroups_members() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let column = content_item(&mut db, &board, "column", json!({ "title": "To do" }));
    let group = content_item(&mut db, &board, "group", json!({ "title": "Research" }));
    let card = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "A", "style": "text" }),
    );
    let (moved, _) = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": card.id, "expectedRevision": 0, "parentItemId": column.id }] })),
        NOW,
    )
    .unwrap();
    assert_eq!(moved[0].parent_item_id.as_deref(), Some(column.id.as_str()));
    // Containers never nest, a card is not its own container, and a label is not a container.
    for (child, parent, revision) in [(&group.id, &column.id, 0), (&card.id, &card.id, 1)] {
        let error = update_items(
            &mut db,
            decode(json!({ "boardId": board, "changes": [{ "id": child, "expectedRevision": revision, "parentItemId": parent }] })),
            NOW,
        )
        .unwrap_err();
        assert_eq!(error.field, Some("parentItemId"));
    }
    let other = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "B", "style": "text" }),
    );
    let error = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": other.id, "expectedRevision": 0, "parentItemId": card.id }] })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("parentItemId"));
    // A container on another board is refused (and the schema refuses it too).
    let elsewhere = space(&mut db, "Elsewhere");
    let foreign = content_item(&mut db, &elsewhere, "group", json!({ "title": "Far" }));
    let error = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": other.id, "expectedRevision": 0, "parentItemId": foreign.id }] })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("parentItemId"));
    assert!(db
        .execute(
            "UPDATE board_items SET parent_item_id = ?1 WHERE id = ?2",
            params![foreign.id, other.id]
        )
        .is_err());
    // Leaving a container uses an explicit null.
    let (moved, _) = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": card.id, "expectedRevision": 1, "parentItemId": null }] })),
        NOW,
    )
    .unwrap();
    assert_eq!(moved[0].parent_item_id, None);
    update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": [{ "id": card.id, "expectedRevision": 2, "parentItemId": column.id }] })),
        NOW,
    )
    .unwrap();
    remove_items(
        &mut db,
        decode(json!({ "boardId": board, "items": [{ "id": column.id, "expectedRevision": 0 }] })),
        NOW,
    )
    .unwrap();
    let member = item(&db, &card.id);
    assert_eq!((member.parent_item_id, member.revision), (None, 4));
}

#[test]
fn connectors_join_items_of_one_board_and_go_with_their_placements() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    let a = content_item(
        &mut db,
        &board,
        "shape",
        json!({ "text": "API", "shape": "rectangle", "tone": "violet" }),
    );
    let b = content_item(
        &mut db,
        &board,
        "shape",
        json!({ "text": "DB", "shape": "rectangle", "tone": "blue" }),
    );
    let request = json!({ "id": id(), "boardId": board, "fromItemId": a.id, "toItemId": b.id, "label": " reads " });
    let (connector, changes) = create_connector(&mut db, decode(request.clone()), NOW).unwrap();
    assert!(changes.boards);
    assert_eq!(
        (connector.label.as_str(), connector.style),
        ("reads", ConnectorStyle::Arrow)
    );
    assert_eq!(
        create_connector(&mut db, decode(request), NOW).unwrap().1,
        Changes::NONE
    );
    let error = create_connector(
        &mut db,
        decode(json!({ "id": id(), "boardId": board, "fromItemId": a.id, "toItemId": a.id })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("toItemId"));
    let other = space(&mut db, "Other");
    let c = content_item(
        &mut db,
        &other,
        "label",
        json!({ "text": "C", "style": "text" }),
    );
    let error = create_connector(
        &mut db,
        decode(json!({ "id": id(), "boardId": board, "fromItemId": a.id, "toItemId": c.id })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("toItemId"));
    let (edited, _) = edit_connector(
        &mut db,
        decode(json!({ "id": connector.id, "expectedRevision": 0, "label": "writes", "style": "dashed" })),
        NOW,
    )
    .unwrap();
    assert_eq!((edited.revision, edited.style), (1, ConnectorStyle::Dashed));
    let stale = edit_connector(
        &mut db,
        decode(json!({ "id": connector.id, "expectedRevision": 0, "label": "x", "style": "line" })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    remove_items(
        &mut db,
        decode(json!({ "boardId": board, "items": [{ "id": b.id, "expectedRevision": 0 }] })),
        NOW,
    )
    .unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM board_connectors"), 0);
    let x = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "x", "style": "text" }),
    );
    let second = create_connector(
        &mut db,
        decode(json!({ "id": id(), "boardId": board, "fromItemId": a.id, "toItemId": x.id })),
        NOW,
    )
    .unwrap()
    .0;
    delete_connector(
        &mut db,
        decode(json!({ "id": second.id, "expectedRevision": 0 })),
    )
    .unwrap();
    assert_eq!(
        delete_connector(
            &mut db,
            decode(json!({ "id": second.id, "expectedRevision": 0 }))
        )
        .unwrap(),
        Changes::NONE
    );
}

#[test]
fn reparenting_refuses_cycles_depth_and_project_roots() {
    let (_temp, mut db) = setup();
    let root = space(&mut db, "Root");
    let (child, child_card) = sub_board(&mut db, &root, "Child");
    let (grandchild, _) = sub_board(&mut db, &child, "Grandchild");
    let revision = |db: &Connection, id: &str| summary(db, id).unwrap().unwrap().revision;
    for parent in [&grandchild, &child] {
        let current = revision(&db, &child);
        let error = move_board(
            &mut db,
            decode(
                json!({ "id": child, "expectedRevision": current, "parentBoardId": parent,
                "card": { "itemId": id(), "x": 0, "y": 0 } }),
            ),
            NOW,
        )
        .unwrap_err();
        assert_eq!(error.field, Some("parentBoardId"), "cycle");
    }
    // A chain of 31 boards: hanging a 2-deep subtree under its tip exceeds 32.
    let mut tip = space(&mut db, "Level 1");
    for level in 2..=31 {
        tip = sub_board(&mut db, &tip, &format!("Level {level}")).0;
    }
    let current = revision(&db, &child);
    let error = move_board(
        &mut db,
        decode(
            json!({ "id": child, "expectedRevision": current, "parentBoardId": tip,
            "card": { "itemId": id(), "x": 0, "y": 0 } }),
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("parentBoardId"), "depth");
    // Project roots stay roots.
    let (_, project_root) = project(&mut db, "Siamux");
    let error = move_board(
        &mut db,
        decode(
            json!({ "id": project_root, "expectedRevision": 0, "parentBoardId": root,
            "card": { "itemId": id(), "x": 0, "y": 0 } }),
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("id"));
    // A valid move: the subtree takes the project kind and the card follows.
    let current = revision(&db, &child);
    let (moved, _) = move_board(
        &mut db,
        decode(json!({ "id": child, "expectedRevision": current, "parentBoardId": project_root })),
        NOW,
    )
    .unwrap();
    assert_eq!(
        (moved.kind, moved.parent_board_id.as_deref()),
        (BoardKind::Project, Some(project_root.as_str()))
    );
    assert_eq!(
        summary(&db, &grandchild).unwrap().unwrap().kind,
        BoardKind::Project
    );
    assert_eq!(item(&db, &child_card).board_id, project_root);
    let crumbs: Vec<String> = view(&db, &grandchild)
        .unwrap()
        .crumbs
        .into_iter()
        .map(|crumb| crumb.title)
        .collect();
    assert_eq!(crumbs, ["Siamux", "Child", "Grandchild"]);
    // Becoming a custom space removes its card and keeps the board.
    let current = revision(&db, &child);
    let (moved, _) = move_board(
        &mut db,
        decode(json!({ "id": child, "expectedRevision": current, "parentBoardId": null })),
        NOW,
    )
    .unwrap();
    assert_eq!(
        (moved.kind, moved.parent_board_id),
        (BoardKind::Space, None)
    );
    assert!(items::get(&db, &child_card).unwrap().is_none());
    assert!(overview(&db)
        .unwrap()
        .spaces
        .iter()
        .any(|board| board.id == child));
}

#[test]
fn sub_board_creation_respects_depth_and_requires_a_card() {
    let (_temp, mut db) = setup();
    let root = space(&mut db, "Root");
    let error = create(
        &mut db,
        decode(json!({ "id": id(), "title": "Child", "parentBoardId": root })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("card"));
    let mut tip = root;
    for level in 2..=workspace::MAX_DEPTH {
        tip = sub_board(&mut db, &tip, &format!("Level {level}")).0;
    }
    let error = create(
        &mut db,
        decode(json!({ "id": id(), "title": "Too deep", "parentBoardId": tip, "card": { "itemId": id(), "x": 0, "y": 0 } })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("parentBoardId"));
    assert_eq!(view(&db, &tip).unwrap().crumbs.len(), workspace::MAX_DEPTH);
}

#[test]
fn board_edits_check_revisions_and_retries_are_idempotent() {
    let (_temp, mut db) = setup();
    let board = id();
    let request = json!({ "id": board, "title": "Ideas" });
    assert!(
        create(&mut db, decode(request.clone()), NOW)
            .unwrap()
            .1
            .boards
    );
    assert_eq!(
        create(&mut db, decode(request), NOW).unwrap().1,
        Changes::NONE
    );
    let (renamed, _) = rename(
        &mut db,
        decode(json!({ "id": board, "expectedRevision": 0, "title": " Reading " })),
        NOW,
    )
    .unwrap();
    assert_eq!((renamed.title.as_str(), renamed.revision), ("Reading", 1));
    let stale = rename(
        &mut db,
        decode(json!({ "id": board, "expectedRevision": 0, "title": "X" })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    let (pinned, _) = set_pinned(
        &mut db,
        decode(json!({ "id": board, "expectedRevision": 1, "pinned": true })),
        NOW,
    )
    .unwrap();
    assert!(pinned.pinned);
    let card = content_item(
        &mut db,
        &board,
        "label",
        json!({ "text": "A", "style": "text" }),
    );
    let (edited, _) = edit_item_content(
        &mut db,
        decode(json!({ "id": card.id, "expectedRevision": 0, "content": { "text": "B", "style": "heading" } })),
        NOW,
    )
    .unwrap();
    assert_eq!(edited.content, json!({ "text": "B", "style": "heading" }));
    let stale = edit_item_content(
        &mut db,
        decode(json!({ "id": card.id, "expectedRevision": 0, "content": { "text": "C", "style": "text" } })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    let stale = remove_items(
        &mut db,
        decode(json!({ "boardId": board, "items": [{ "id": card.id, "expectedRevision": 0 }] })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
}

#[test]
fn pinned_and_space_lists_reorder_independently() {
    let (_temp, mut db) = setup();
    let a = space(&mut db, "A");
    let b = space(&mut db, "B");
    let (_, project_board) = project(&mut db, "Siamux");
    for (board, revision) in [(&b, 0), (&project_board, 0), (&a, 0)] {
        set_pinned(
            &mut db,
            decode(json!({ "id": board, "expectedRevision": revision, "pinned": true })),
            NOW,
        )
        .unwrap();
    }
    let ids = |list: Vec<BoardSummary>| list.into_iter().map(|board| board.id).collect::<Vec<_>>();
    let current = overview(&db).unwrap();
    assert_eq!(
        ids(current.pinned),
        [b.clone(), project_board.clone(), a.clone()]
    );
    assert_eq!(ids(current.spaces), [a.clone(), b.clone()]);
    assert_eq!(ids(current.projects), [project_board.as_str()]);
    reorder(
        &mut db,
        decode(json!({ "list": "spaces", "ids": [b, a] })),
        NOW,
    )
    .unwrap();
    let current = overview(&db).unwrap();
    assert_eq!(ids(current.spaces), [b.clone(), a.clone()]);
    assert_eq!(
        ids(current.pinned),
        [b.clone(), project_board.clone(), a.clone()]
    );
    // An incomplete list is a conflict with the current list.
    let error = reorder(
        &mut db,
        decode(json!({ "list": "pinned", "ids": [a] })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
}

#[test]
fn archiving_a_board_archives_its_subtree_and_restores_it() {
    let (_temp, mut db) = setup();
    let root = space(&mut db, "Root");
    let (child, card) = sub_board(&mut db, &root, "Child");
    let (grandchild, _) = sub_board(&mut db, &child, "Grandchild");
    let (archived, _) = set_archived(
        &mut db,
        decode(json!({ "id": child, "expectedRevision": 0, "archived": true })),
        NOW + 5,
    )
    .unwrap();
    assert!(archived.archived_at.is_some());
    assert!(summary(&db, &grandchild)
        .unwrap()
        .unwrap()
        .archived_at
        .is_some());
    assert_eq!(
        item(&db, &card).state,
        TargetState::Archived,
        "the card stays as archived"
    );
    assert_eq!(
        overview(&db)
            .unwrap()
            .archived
            .iter()
            .map(|b| b.id.clone())
            .collect::<Vec<_>>(),
        [child.as_str()]
    );
    let error = create_item(
        &mut db,
        decode(
            json!({ "id": id(), "boardId": child, "kind": "column", "content": { "title": "x" },
            "x": 0, "y": 0, "width": 240, "height": 120 }),
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(
        error.code,
        ErrorCode::NotFound,
        "archived boards are read-only"
    );
    set_archived(
        &mut db,
        decode(json!({ "id": child, "expectedRevision": 1, "archived": false })),
        NOW + 6,
    )
    .unwrap();
    assert!(summary(&db, &grandchild)
        .unwrap()
        .unwrap()
        .archived_at
        .is_none());
    assert_eq!(item(&db, &card).state, TargetState::Ok);
    let (_, project_root) = project(&mut db, "Siamux");
    let error = set_archived(
        &mut db,
        decode(json!({ "id": project_root, "expectedRevision": 0, "archived": true })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("id"));
}

#[test]
fn nested_board_cards_count_the_child_board_cards() {
    let (_temp, mut db) = setup();
    let root = space(&mut db, "Root");
    let (child, card) = sub_board(&mut db, &root, "Reliability & recovery");
    for text in ["A", "B", "C"] {
        content_item(
            &mut db,
            &child,
            "label",
            json!({ "text": text, "style": "text" }),
        );
    }
    assert!(matches!(
        item(&db, &card).entity,
        Some(EntityView::Board { card_count: 3, .. })
    ));
    let summary = summary(&db, &child).unwrap().unwrap();
    assert_eq!(summary.card_count, 3);
    assert_eq!(super::summary(&db, &root).unwrap().unwrap().child_count, 1);
}

#[test]
fn templates_create_placements_only_and_run_once() {
    let (_temp, mut db) = setup();
    let (_, project_board) = project(&mut db, "Siamux");
    let operation = id();
    let request = json!({ "boardId": project_board, "template": "software_project", "operationId": operation });
    let (result, changes) = apply_template(&mut db, decode(request.clone()), NOW).unwrap();
    assert!(result.applied && changes.boards);
    let board_view = view(&db, &project_board).unwrap();
    let kinds: Vec<ItemKind> = board_view.items.iter().map(|item| item.kind).collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == ItemKind::Column)
            .count(),
        3
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == ItemKind::Board)
            .count(),
        4
    );
    assert!(kinds.contains(&ItemKind::DecisionLog));
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 0, "no demo tasks");
    // Sub-boards are real boards inside the project, grouped on the parent.
    let nested: Vec<&Item> = board_view
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::Board)
        .collect();
    assert!(nested.iter().all(|item| item.parent_item_id.is_some()));
    let architecture = nested[0].target_id.clone().unwrap();
    assert_eq!(
        summary(&db, &architecture).unwrap().unwrap().kind,
        BoardKind::Project
    );
    let inner = view(&db, &architecture).unwrap();
    assert_eq!(
        inner
            .items
            .iter()
            .filter(|item| item.kind == ItemKind::Shape)
            .count(),
        4
    );
    assert_eq!(inner.connectors.len(), 3);
    let before = count(&db, "SELECT count(*) FROM board_items");
    let (retry, changes) = apply_template(&mut db, decode(request), NOW).unwrap();
    assert!(!retry.applied);
    assert_eq!(changes, Changes::NONE);
    assert_eq!(count(&db, "SELECT count(*) FROM board_items"), before);
    // A second run is laid out to the right of existing cards.
    let right = board_view
        .items
        .iter()
        .map(|item| item.x + item.width)
        .max()
        .unwrap();
    apply_template(
        &mut db,
        decode(
            json!({ "boardId": project_board, "template": "architecture", "operationId": id() }),
        ),
        NOW,
    )
    .unwrap();
    let added_left = view(&db, &project_board)
        .unwrap()
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::Group)
        .map(|item| item.x)
        .max()
        .unwrap();
    assert!(added_left > right);
    // The same operation id cannot be reused for another template.
    let error = apply_template(
        &mut db,
        decode(json!({ "boardId": project_board, "template": "blank", "operationId": operation })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("operationId"));
    // A space created with a template applies it in the same transaction.
    let space_id = id();
    create(&mut db, decode(json!({ "id": space_id, "title": "Arch", "template": "architecture", "operationId": id() })), NOW).unwrap();
    assert_eq!(view(&db, &space_id).unwrap().connectors.len(), 3);
    let error = create(
        &mut db,
        decode(json!({ "id": id(), "title": "x", "template": "blank" })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.field, Some("operationId"));
}

#[test]
fn inbox_items_are_placed_and_converted_into_cards() {
    let (_temp, mut db) = setup();
    let (project_id, root) = project(&mut db, "Siamux");
    let inbox = id();
    db.execute(
        "INSERT INTO inbox_items (id, raw_text, source, captured_at, updated_at) VALUES (?1, 'Trace dispatch', 'inbox', ?2, ?2)",
        params![inbox, NOW],
    )
    .unwrap();
    let card = place(&mut db, &root, "inbox_item", &inbox);
    let request = json!({
        "boardId": root, "itemId": card.id, "inboxItemId": inbox, "target": "task",
        "operationId": id(), "x": 0, "y": 0, "width": 240, "height": 64,
    });
    let (converted, changes) =
        convert_inbox_to_card(&mut db, decode(request.clone()), NOW).unwrap();
    assert!(changes.tasks && changes.capture && changes.boards);
    assert_eq!(
        (converted.id.as_str(), converted.kind),
        (card.id.as_str(), ItemKind::Task)
    );
    let task_id = converted.target_id.clone().unwrap();
    assert!(
        matches!(&converted.entity, Some(EntityView::Task { title, .. }) if title == "Trace dispatch")
    );
    let linked: Option<String> = db
        .query_row(
            "SELECT project_id FROM tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(linked, Some(project_id));
    let state: String = db
        .query_row(
            "SELECT state FROM inbox_items WHERE id = ?1",
            [&inbox],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(state, "converted", "the capture is kept as provenance");
    let (retry, changes) = convert_inbox_to_card(&mut db, decode(request), NOW).unwrap();
    assert_eq!((retry.target_id, changes), (Some(task_id), Changes::NONE));
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);

    // Converting straight from the Inbox into a new note card.
    let second = id();
    db.execute(
        "INSERT INTO inbox_items (id, raw_text, source, captured_at, updated_at) VALUES (?1, 'Lease notes', 'inbox', ?2, ?2)",
        params![second, NOW],
    )
    .unwrap();
    let (note_card, _) = convert_inbox_to_card(
        &mut db,
        decode(json!({
            "boardId": root, "itemId": id(), "inboxItemId": second, "target": "note",
            "operationId": id(), "x": 300, "y": 0, "width": 240, "height": 160,
        })),
        NOW,
    )
    .unwrap();
    assert_eq!(note_card.kind, ItemKind::Note);
    // An already-converted capture cannot be converted again.
    let error = convert_inbox_to_card(
        &mut db,
        decode(json!({
            "boardId": root, "itemId": id(), "inboxItemId": second, "target": "task",
            "operationId": id(), "x": 0, "y": 0, "width": 240, "height": 64,
        })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
}

#[test]
fn the_picker_finds_active_entities_by_title() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Ideas");
    task(&mut db, "Measure queue latency");
    task(&mut db, "Write 100% coverage");
    capture::notes::create(
        &mut db,
        decode(json!({ "id": id(), "body": "queue design", "privacy": "private" })),
        NOW,
    )
    .unwrap();
    let find = |db: &Connection, entity_type: &str, query: &str| {
        placeable(
            db,
            decode(json!({ "entityType": entity_type, "query": query, "boardId": board })),
        )
        .unwrap()
        .into_iter()
        .map(|found| found.title)
        .collect::<Vec<_>>()
    };
    assert_eq!(find(&db, "task", "QUEUE"), ["Measure queue latency"]);
    assert_eq!(
        find(&db, "task", "100%"),
        ["Write 100% coverage"],
        "wildcards are literal"
    );
    assert!(
        find(&db, "note", "queue").is_empty(),
        "private bodies are not searched"
    );
    assert!(
        find(&db, "board", "Ideas").is_empty(),
        "the current board is left out"
    );
    assert_eq!(
        placeable(&db, decode(json!({ "entityType": "attachment" })))
            .unwrap_err()
            .field,
        Some("entityType")
    );
    let _ = EntityType::Task;
}

#[test]
fn host_parsing_is_offline_and_conservative() {
    assert_eq!(
        items::host("https://Example.com/a").as_deref(),
        Some("example.com")
    );
    assert_eq!(
        items::host("http://user:pw@a.b:80/x").as_deref(),
        Some("a.b")
    );
    assert_eq!(items::host("https://[::1]:8080/").as_deref(), Some("[::1]"));
    assert_eq!(items::host("not a url"), None);
}

#[test]
fn performance_bound_boards_read_500_items_quickly() {
    let (_temp, mut db) = setup();
    let board = space(&mut db, "Large");
    let changes: Vec<Value> = (0..500)
        .map(|index| {
            let card = content_item(&mut db, &board, "label", json!({ "text": format!("Card {index}"), "style": "text" }));
            json!({ "id": card.id, "expectedRevision": 0, "x": index % 25 * 260, "y": index / 25 * 140 })
        })
        .collect();
    let started = std::time::Instant::now();
    let (moved, _) = update_items(
        &mut db,
        decode(json!({ "boardId": board, "changes": changes })),
        NOW,
    )
    .unwrap();
    assert_eq!(moved.len(), 500);
    let board_view = view(&db, &board).unwrap();
    assert_eq!(board_view.items.len(), 500);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

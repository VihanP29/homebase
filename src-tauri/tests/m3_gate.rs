//! M3 acceptance gate (ROADMAP), at the library level. Synthetic data only.
//! The board canvas, list view, project pages and Home widgets read through
//! `boards::view`, `projects::detail` and `projects::overview`, exercised here.

use homebase::{
    boards,
    capture::attachments,
    db::Profile,
    projects, recovery, resources, search,
    tasks::{self, Status},
    workspace,
};
use serde_json::json;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn task_status(db: &rusqlite::Connection, task_id: &str) -> Status {
    tasks::overview(db)
        .unwrap()
        .tasks
        .into_iter()
        .find(|task| task.id == task_id)
        .expect("task exists")
        .status
}

fn task_cards<'a>(view: &'a boards::BoardView, task_id: &str) -> Vec<&'a boards::Item> {
    view.items
        .iter()
        .filter(|item| item.target_id.as_deref() == Some(task_id))
        .collect()
}

fn card_status(item: &boards::Item) -> Status {
    match item.entity.as_ref().expect("live card") {
        boards::EntityView::Task { status, .. } => *status,
        other => panic!("not a task card: {other:?}"),
    }
}

#[test]
fn project_board_placements_restart_and_restore() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();

    // 1. A project with its root board, and a nested board inside it.
    let (project_id, root_id) = (id(), id());
    let (project, created) = projects::create(
        &mut db,
        decode(json!({ "id": project_id, "boardId": root_id, "name": "Siamux", "description": "Durable dispatch" })),
        NOW,
    )
    .unwrap();
    assert!(created);
    assert_eq!(project.project.board_id, root_id);
    let child_id = id();
    let (child, _) = boards::create(
        &mut db,
        decode(json!({
            "id": child_id, "title": "Reliability", "parentBoardId": root_id,
            "card": { "itemId": id(), "x": 640, "y": 0 },
        })),
        NOW + 1,
    )
    .unwrap();
    assert_eq!(child.id, child_id);
    let crumbs: Vec<_> = boards::view(&db, &child_id)
        .unwrap()
        .crumbs
        .into_iter()
        .map(|c| c.title)
        .collect();
    assert_eq!(crumbs.last().map(String::as_str), Some("Reliability"));
    assert_eq!(crumbs.len(), 2, "root, then the nested board");
    assert_eq!(
        workspace::project_of_board(&db, &child_id).unwrap(),
        Some(project_id.clone())
    );

    // A task created on the nested board is a normal task in the project.
    let task_id = id();
    let (first, _) = boards::create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": child_id, "kind": "task", "x": 0, "y": 0, "width": 240, "height": 96,
            "newTask": { "id": task_id, "title": "Add failure-injection test" },
        })),
        NOW + 2,
    )
    .unwrap();
    assert_eq!(first.target_id.as_deref(), Some(task_id.as_str()));
    let detail = projects::detail(&db, &project_id).unwrap();
    assert!(serde_json::to_string(&detail)
        .unwrap()
        .contains("Add failure-injection test"));

    // 2. Place the same existing task a second time, on the root board.
    let (second, _) = boards::create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": root_id, "kind": "task", "targetId": task_id,
            "x": 320, "y": 160, "width": 240, "height": 96,
        })),
        NOW + 3,
    )
    .unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!(
        tasks::overview(&db)
            .unwrap()
            .tasks
            .iter()
            .filter(|t| t.id == task_id)
            .count(),
        1
    );

    // Complete it from one card; both placements show the canonical state.
    boards::set_task_status(
        &mut db,
        decode(json!({ "taskId": task_id, "status": "completed", "operationId": id() })),
        NOW + 4,
    )
    .unwrap();
    assert_eq!(task_status(&db, &task_id), Status::Completed);
    for board in [&root_id, &child_id] {
        let view = boards::view(&db, board).unwrap();
        let cards = task_cards(&view, &task_id);
        assert_eq!(cards.len(), 1);
        assert_eq!(card_status(cards[0]), Status::Completed);
    }
    assert_eq!(
        projects::detail(&db, &project_id)
            .unwrap()
            .summary
            .completed_tasks,
        1
    );

    // 3. Removing a placement keeps the task (and its other placement).
    boards::remove_items(
        &mut db,
        decode(json!({ "boardId": root_id, "items": [{ "id": second.id, "expectedRevision": second.revision }] })),
        NOW + 5,
    )
    .unwrap();
    assert!(task_cards(&boards::view(&db, &root_id).unwrap(), &task_id).is_empty());
    assert_eq!(task_status(&db, &task_id), Status::Completed);
    assert_eq!(
        task_cards(&boards::view(&db, &child_id).unwrap(), &task_id).len(),
        1
    );

    // 4. Move and resize in one batch; coordinates survive a restart.
    boards::update_items(
        &mut db,
        decode(json!({
            "boardId": child_id,
            "changes": [{ "id": first.id, "expectedRevision": first.revision, "x": 512, "y": 208, "width": 288, "height": 112 }],
        })),
        NOW + 6,
    )
    .unwrap();
    // A stale revision is refused and changes nothing.
    assert!(boards::update_items(
        &mut db,
        decode(json!({ "boardId": child_id, "changes": [{ "id": first.id, "expectedRevision": first.revision, "x": 0 }] })),
        NOW + 7,
    )
    .is_err());

    // 5. Attach a file to the board and the Library.
    let file_id = id();
    attachments::store(
        &mut db,
        &file_id,
        "architecture.png",
        b"\x89PNG\r\n\x1a\nsynthetic",
        NOW + 8,
    )
    .unwrap();
    boards::create_item(
        &mut db,
        decode(json!({
            "id": id(), "boardId": child_id, "kind": "attachment", "targetId": file_id,
            "x": 0, "y": 320, "width": 320, "height": 240,
        })),
        NOW + 9,
    )
    .unwrap();
    let saved = resources::create(
        &mut db,
        decode(
            json!({ "id": id(), "title": "Architecture diagram", "attachmentId": file_id, "projectId": project_id }),
        ),
        NOW + 10,
    );
    assert!(saved.is_ok(), "file resource: {saved:?}");

    drop(db);
    drop(profile);
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    let view = boards::view(&db, &child_id).unwrap();
    let card = task_cards(&view, &task_id)[0];
    assert_eq!(
        (card.x, card.y, card.width, card.height),
        (512, 208, 288, 112)
    );
    assert_eq!(card_status(card), Status::Completed);
    assert!(view
        .items
        .iter()
        .any(|item| item.target_id.as_deref() == Some(file_id.as_str())));

    // Back up, make a later change, restore: the backup state and file return.
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    let mut db = db;
    let refreshed = task_cards(&boards::view(&db, &child_id).unwrap(), &task_id)[0].clone();
    boards::remove_items(
        &mut db,
        decode(json!({ "boardId": child_id, "items": [{ "id": refreshed.id, "expectedRevision": refreshed.revision }] })),
        NOW + 11,
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let mut db = profile.open().unwrap();
    let view = boards::view(&db, &child_id).unwrap();
    let card = task_cards(&view, &task_id)[0];
    assert_eq!((card.x, card.y), (512, 208));
    assert_eq!(
        attachments::read(&db, &file_id).unwrap().1,
        b"\x89PNG\r\n\x1a\nsynthetic"
    );

    // 6. Nesting rules: no cycles, depth is bounded, and search covers M3.
    let child = boards::view(&db, &child_id).unwrap().board;
    let grandchild_id = id();
    boards::create(
        &mut db,
        decode(json!({ "id": grandchild_id, "title": "Lease recovery", "parentBoardId": child_id, "card": { "itemId": id(), "x": 0, "y": 640 } })),
        NOW + 12,
    )
    .unwrap();
    let cycle = boards::move_board(
        &mut db,
        decode(
            json!({ "id": child_id, "expectedRevision": child.revision, "parentBoardId": grandchild_id }),
        ),
        NOW + 13,
    );
    assert!(
        cycle.is_err(),
        "a board cannot move inside its own descendant"
    );
    let mut parent = grandchild_id.clone();
    let mut refused = None;
    for level in 0..workspace::MAX_DEPTH {
        let next = id();
        match boards::create(
            &mut db,
            decode(
                json!({ "id": next, "title": format!("Level {level}"), "parentBoardId": parent, "card": { "itemId": id(), "x": 0, "y": 0 } }),
            ),
            NOW + 20 + level as i64,
        ) {
            Ok(_) => parent = next,
            Err(error) => {
                refused = Some(error);
                break;
            }
        }
    }
    assert!(refused.is_some(), "nesting stops at the depth bound");
    let depth = workspace::ancestors(&db, &parent).unwrap().len();
    assert_eq!(depth, workspace::MAX_DEPTH);

    let found = |db: &rusqlite::Connection, query: &str| {
        search::search(db, &decode(json!({ "query": query })))
            .unwrap()
            .len()
    };
    assert!(found(&db, "Siamux") >= 1);
    assert!(found(&db, "Reliability") >= 1);
    assert!(found(&db, "Architecture") >= 1);
    search::verify(&db).unwrap();
}

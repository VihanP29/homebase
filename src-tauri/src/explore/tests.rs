//! Explore rules (synthetic data, isolated temporary profiles).

use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::{
    capture::{
        attachments,
        inbox::{self as captures, NewCapture, Source},
        test_support::{count, id, open, record_activity, NOW},
        Privacy,
    },
    resources,
};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nsynthetic image";

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn new_item(title: &str, category: &str) -> NewExploreItem {
    req(json!({ "id": id(), "title": title, "category": category }))
}

fn add(db: &mut Connection, value: Value) -> ExploreItem {
    let mut base = json!({ "id": id(), "title": "Somi Cafe", "category": "restaurant" });
    if let (Value::Object(base), Value::Object(extra)) = (&mut base, value) {
        base.extend(extra);
    }
    create(db, req(base), NOW).unwrap().item
}

fn edit_of(item: &ExploreItem) -> Value {
    json!({
        "id": item.id, "expectedRevision": item.revision, "title": item.title,
        "category": item.category, "description": item.description, "url": item.url,
        "imageAttachmentId": item.image.as_ref().map(|image| &image.id),
        "estimatedMinutes": item.estimated_minutes, "costLevel": item.cost_level,
        "location": item.location, "interestLevel": item.interest_level,
        "setting": item.setting, "medium": item.medium, "energy": item.energy,
        "tags": item.tags.iter().map(|tag| &tag.name).collect::<Vec<_>>(),
        "resourceId": item.resource_id,
    })
}

fn edited(item: &ExploreItem, changes: Value) -> ExploreEdit {
    let mut value = edit_of(item);
    if let (Value::Object(value), Value::Object(changes)) = (&mut value, changes) {
        value.extend(changes);
    }
    req(value)
}

fn state(item: &ExploreItem, state: &str) -> StateChange {
    req(json!({ "id": item.id, "expectedRevision": item.revision, "state": state }))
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
            tags: vec!["Weekend".into()],
            convert: None,
        },
        NOW,
    )
    .unwrap()
    .item
    .id
}

#[test]
fn schema_validates_and_has_no_deadline_columns() {
    let (_temp, _profile, db) = open();
    validate_schema(&db).unwrap();
    // Explore imposes no obligation: no due, deadline or overdue columns.
    let mut statement = db
        .prepare("SELECT name FROM pragma_table_info('explore_items')")
        .unwrap();
    let columns: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(columns.contains(&"bookmarked_at".to_owned()));
    for column in &columns {
        for word in ["due", "deadline", "overdue", "remind"] {
            assert!(!column.contains(word), "{column} looks like an obligation");
        }
    }
    db.execute_batch("DROP TRIGGER explore_items_keep_image")
        .unwrap();
    assert_eq!(
        validate_schema(&db).unwrap_err().code,
        ErrorCode::Unavailable
    );
}

#[test]
fn every_category_round_trips_and_unknown_fields_are_refused() {
    let (_temp, _profile, mut db) = open();
    assert_eq!(Category::ALL.len(), 15);
    for category in Category::ALL {
        let wire = serde_json::to_value(category).unwrap();
        assert_eq!(wire, json!(category.as_str()));
        let item = add(
            &mut db,
            json!({ "id": id(), "title": "x", "category": wire }),
        );
        assert_eq!(item.category, *category);
        assert_eq!(item.state, State::Saved);
    }
    assert!(serde_json::from_value::<NewExploreItem>(
        json!({ "id": id(), "title": "x", "category": "chores" })
    )
    .is_err());
    // Requests cannot carry a deadline.
    assert!(serde_json::from_value::<NewExploreItem>(
        json!({ "id": id(), "title": "x", "category": "book", "dueDate": "2027-01-01" })
    )
    .is_err());
    // The table itself refuses unknown categories.
    assert!(db
        .execute(
            "INSERT INTO explore_items (id, title, category, created_at, updated_at)
             VALUES (?1, 'x', 'chores', 1, 1)",
            [id()],
        )
        .is_err());
}

#[test]
fn creates_validate_every_property() {
    let (_temp, _profile, mut db) = open();
    let note = id();
    attachments::store(&mut db, &note, "notes.txt", b"plain text", NOW).unwrap();
    let cases = [
        (json!({ "title": "   " }), "title"),
        (json!({ "title": "a".repeat(201) }), "title"),
        (json!({ "description": "a".repeat(5001) }), "description"),
        (json!({ "url": "ftp://example.com/file" }), "url"),
        (json!({ "url": "not a link" }), "url"),
        (json!({ "estimatedMinutes": 0 }), "estimatedMinutes"),
        (json!({ "estimatedMinutes": 100_001 }), "estimatedMinutes"),
        (json!({ "costLevel": 4 }), "costLevel"),
        (json!({ "interestLevel": 0 }), "interestLevel"),
        (json!({ "interestLevel": 6 }), "interestLevel"),
        (json!({ "location": "a".repeat(301) }), "location"),
        (
            json!({ "tags": (0..21).map(|n| format!("t{n}")).collect::<Vec<_>>() }),
            "tags",
        ),
        (json!({ "imageAttachmentId": note }), "imageAttachmentId"),
        (json!({ "imageAttachmentId": id() }), "imageAttachmentId"),
        (json!({ "resourceId": id() }), "resourceId"),
        (json!({ "libraryResourceId": id() }), "url"),
        (json!({ "id": "not-a-uuid" }), "id"),
    ];
    for (changes, field) in cases {
        let mut value = json!({ "id": id(), "title": "Somi Cafe", "category": "restaurant" });
        if let (Value::Object(value), Value::Object(changes)) = (&mut value, changes) {
            value.extend(changes);
        }
        let error = create(&mut db, req(value.clone()), NOW).unwrap_err();
        assert_eq!(error.field, Some(field), "{value}");
    }
    assert_eq!(count(&db, "SELECT count(*) FROM explore_items"), 0);

    let item = add(
        &mut db,
        json!({
            "title": "  Iceland in winter ", "category": "travel", "description": "Northern lights",
            "url": "https://Example.com/iceland", "estimatedMinutes": 4320, "costLevel": 3,
            "location": "  Reykjavík ", "interestLevel": 5, "setting": "outdoor",
            "medium": "physical", "energy": "high", "tags": ["Trips", "trips", "Cold"],
        }),
    );
    assert_eq!(item.title, "Iceland in winter");
    assert_eq!(item.location.as_deref(), Some("Reykjavík"));
    assert_eq!(item.host.as_deref(), Some("example.com"));
    assert_eq!(item.url.as_deref(), Some("https://Example.com/iceland"));
    assert_eq!(
        (item.estimated_minutes, item.cost_level, item.interest_level),
        (Some(4320), Some(3), Some(5))
    );
    assert_eq!(
        (item.setting, item.medium, item.energy),
        (
            Some(Setting::Outdoor),
            Some(Medium::Physical),
            Some(Energy::High)
        )
    );
    let names: Vec<&str> = item.tags.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, ["Cold", "Trips"]);
    assert_eq!((item.created_at, item.last_viewed_at), (NOW, None));
    assert!(item.bookmarked_at.is_none() && item.experienced_at.is_none());
}

#[test]
fn creates_are_idempotent_by_client_id() {
    let (_temp, _profile, mut db) = open();
    let new = new_item("Photography (film)", "hobby");
    let first = create(&mut db, new.clone(), NOW).unwrap();
    assert!(first.created);
    let again = create(&mut db, new.clone(), NOW + 5).unwrap();
    assert!(!again.created);
    assert_eq!(again.item, first.item);
    let mut other = new.clone();
    other.title = "Something else".into();
    assert_eq!(
        create(&mut db, other, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(count(&db, "SELECT count(*) FROM explore_items"), 1);
}

#[test]
fn edits_check_revisions_and_report_unchanged() {
    let (_temp, _profile, mut db) = open();
    let item = add(&mut db, json!({ "tags": ["Food"] }));
    let (same, changed) = edit(&mut db, edited(&item, json!({})), NOW + 1).unwrap();
    assert!(!changed);
    assert_eq!(same.revision, item.revision);

    let (next, changed) = edit(
        &mut db,
        edited(
            &item,
            json!({ "title": "Somi", "category": "place", "costLevel": 1, "tags": ["Food", "Coffee"],
                    "location": "Riverside", "url": "https://somi.example/menu" }),
        ),
        NOW + 2,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(next.revision, item.revision + 1);
    assert_eq!(
        (next.title.as_str(), next.category),
        ("Somi", Category::Place)
    );
    assert_eq!(next.tags.len(), 2);
    assert_eq!(next.updated_at, NOW + 2);

    // A stale revision is a conflict and changes nothing.
    let stale = edit(&mut db, edited(&item, json!({ "title": "Lost" })), NOW + 3).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    assert_eq!(require(&db, &item.id).unwrap().title, "Somi");
    let invalid = edit(&mut db, edited(&next, json!({ "interestLevel": 9 })), NOW).unwrap_err();
    assert_eq!(invalid.field, Some("interestLevel"));
    let missing = edit(&mut db, edited(&next, json!({ "id": id() })), NOW).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn bookmark_experience_revisit_archive_and_restore() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let older = add(&mut db, json!({ "title": "Older" }));
    let item = add(&mut db, json!({ "title": "Bookmarked" }));

    let bookmark = |item: &ExploreItem, on: bool| -> BookmarkChange {
        req(json!({ "id": item.id, "expectedRevision": item.revision, "bookmarked": on }))
    };
    let (marked, changed) = set_bookmarked(&mut db, bookmark(&item, true), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!(marked.bookmarked_at, Some(NOW + 1));
    let (_, changed) = set_bookmarked(&mut db, bookmark(&marked, true), NOW + 2).unwrap();
    assert!(!changed);
    assert_eq!(
        set_bookmarked(&mut db, bookmark(&item, false), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    // Bookmarked items come first in the overview.
    let ids: Vec<String> = overview(&db)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ids, [marked.id.clone(), older.id.clone()]);

    let (experienced, changed) =
        set_state(&mut db, state(&marked, "experienced"), NOW + 3).unwrap();
    assert!(changed);
    assert_eq!(
        (
            experienced.state,
            experienced.experienced_at,
            experienced.times_experienced
        ),
        (State::Experienced, Some(NOW + 3), 1)
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'explore.experienced'"
        ),
        1
    );
    // Revisit: back to saved, history kept; experiencing again adds to it.
    let (revisited, _) = set_state(&mut db, state(&experienced, "saved"), NOW + 4).unwrap();
    assert_eq!(
        (revisited.state, revisited.experienced_at),
        (State::Saved, None)
    );
    assert_eq!(revisited.times_experienced, 1);
    let (again, _) = set_state(&mut db, state(&revisited, "experienced"), NOW + 5).unwrap();
    assert_eq!(again.times_experienced, 2);
    let (_, changed) = set_state(&mut db, state(&again, "experienced"), NOW + 6).unwrap();
    assert!(!changed);

    let archive = |item: &ExploreItem, archived: bool| -> ArchiveChange {
        req(json!({ "id": item.id, "expectedRevision": item.revision, "archived": archived }))
    };
    let (archived, changed) = set_archived(&mut db, archive(&again, true), NOW + 7).unwrap();
    assert!(changed);
    assert_eq!(archived.archived_at, Some(NOW + 7));
    // Archived items are read-only until restored, and keep their properties.
    assert_eq!(
        edit(&mut db, edited(&archived, json!({ "title": "x" })), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        set_state(&mut db, state(&archived, "saved"), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        set_bookmarked(&mut db, bookmark(&archived, false), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let (restored, _) = set_archived(&mut db, archive(&archived, false), NOW + 8).unwrap();
    assert_eq!(restored.archived_at, None);
    assert_eq!(restored.bookmarked_at, Some(NOW + 1));
    assert_eq!(restored.times_experienced, 2);
    // The database keeps state and timestamp consistent.
    assert!(db
        .execute(
            "UPDATE explore_items SET state = 'experienced', experienced_at = NULL WHERE id = ?1",
            [&restored.id],
        )
        .is_err());
}

#[test]
fn viewing_records_last_viewed_without_a_revision_change() {
    let (_temp, _profile, mut db) = open();
    let item = add(&mut db, json!({}));
    let viewed = record_viewed(&mut db, &item.id, NOW + 60).unwrap();
    assert_eq!(viewed.last_viewed_at, Some(NOW + 60));
    assert_eq!(
        (viewed.revision, viewed.updated_at),
        (item.revision, item.updated_at)
    );
    // An edit based on the pre-view revision still succeeds.
    edit(
        &mut db,
        edited(&item, json!({ "title": "After viewing" })),
        NOW + 61,
    )
    .unwrap();
    assert_eq!(
        record_viewed(&mut db, &id(), NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn images_are_managed_attachments_kept_by_cleanup() {
    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "cafe.png", PNG, NOW).unwrap();
    let item = add(&mut db, json!({ "imageAttachmentId": image }));
    let stored = item.image.clone().unwrap();
    assert_eq!(
        (stored.id.as_str(), stored.mime_type.as_str()),
        (image.as_str(), "image/png")
    );

    // Cleanup never removes an image an Explore item shows.
    let _ = attachments::cleanup_orphans(&mut db, NOW + 10 * attachments::ORPHAN_SAFETY_MS, 0);
    assert_eq!(attachments::read(&db, &image).unwrap().1, PNG);
    assert_eq!(require(&db, &item.id).unwrap().image, Some(stored));
    assert!(db
        .execute("DELETE FROM attachments WHERE id = ?1", [&image])
        .is_err());

    // Replacing or removing the image is an ordinary revision-checked edit.
    let (cleared, changed) = edit(
        &mut db,
        edited(&item, json!({ "imageAttachmentId": null })),
        NOW + 1,
    )
    .unwrap();
    assert!(changed && cleared.image.is_none());
}

#[test]
fn library_links_reuse_one_resource_per_url() {
    let (_temp, _profile, mut db) = open();
    let existing = resources::create(
        &mut db,
        req(json!({ "id": id(), "url": "https://video.example/watch?v=42" })),
        NOW,
    )
    .unwrap()
    .resource;

    // Saving the same link from Explore reuses the Library resource.
    let created = create(
        &mut db,
        req(
            json!({ "id": id(), "title": "Modern database systems", "category": "video",
                    "url": "https://VIDEO.example/watch?v=42", "libraryResourceId": id() }),
        ),
        NOW,
    )
    .unwrap();
    assert!(created.library_duplicate);
    assert_eq!(
        created.item.resource_id.as_deref(),
        Some(existing.id.as_str())
    );

    // A different video is a different resource; saving it later works too.
    let other = add(
        &mut db,
        json!({ "title": "Talk", "category": "video", "url": "https://video.example/watch?v=43" }),
    );
    let save = |item: &ExploreItem| -> LibrarySave {
        req(json!({ "id": item.id, "expectedRevision": item.revision, "resourceId": id() }))
    };
    let saved = save_to_library(&mut db, save(&other), NOW + 1).unwrap();
    assert!(saved.resource_created && !saved.duplicate);
    let again = save_to_library(&mut db, save(&saved.item), NOW + 2).unwrap();
    assert!(!again.resource_created);
    assert_eq!(again.item, saved.item);

    // A second item with the first video links to the same resource.
    let third = add(
        &mut db,
        json!({ "title": "Same video", "category": "video", "url": "https://video.example/watch?v=42" }),
    );
    let reused = save_to_library(&mut db, save(&third), NOW + 3).unwrap();
    assert!(reused.duplicate);
    assert_eq!(
        reused.item.resource_id.as_deref(),
        Some(existing.id.as_str())
    );
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 2);

    // Without a link there is nothing to keep; unlinking keeps the resource.
    let plain = add(&mut db, json!({}));
    assert_eq!(
        save_to_library(&mut db, save(&plain), NOW)
            .unwrap_err()
            .field,
        Some("url")
    );
    let (unlinked, _) = edit(
        &mut db,
        edited(&reused.item, json!({ "resourceId": null })),
        NOW + 4,
    )
    .unwrap();
    assert_eq!(unlinked.resource_id, None);
    assert!(resources::get(&db, &existing.id).unwrap().is_some());
    // Linking an existing resource by id.
    let (linked, _) = edit(
        &mut db,
        edited(&unlinked, json!({ "resourceId": existing.id })),
        NOW + 5,
    )
    .unwrap();
    assert_eq!(linked.resource_id.as_deref(), Some(existing.id.as_str()));
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 2);
}

fn convert_request(item: &ExploreItem, confirmed: bool, target: Value) -> ConvertExplore {
    req(json!({ "id": item.id, "operationId": id(), "confirmed": confirmed, "target": target }))
}

#[test]
fn conversion_to_a_task_is_intentional_keeps_the_item_and_sets_no_deadline() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let item = add(
        &mut db,
        json!({ "title": "Learn film photography", "category": "hobby", "description": "Start with a used camera",
                "url": "https://film.example/guide", "estimatedMinutes": 90, "tags": ["Creative"] }),
    );
    let task_id = id();
    let target = json!({ "type": "task", "taskId": task_id });

    // Not confirmed: refused, nothing created.
    let tasks_before = count(&db, "SELECT count(*) FROM tasks");
    let refused = convert(&mut db, convert_request(&item, false, target.clone()), NOW).unwrap_err();
    assert_eq!(refused.field, Some("confirmed"));
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), tasks_before);
    assert!(crate::tasks::get(&db, &task_id).unwrap().is_none());

    let request = convert_request(&item, true, target);
    let done = convert(&mut db, request.clone(), NOW + 1).unwrap();
    assert!(done.created);
    assert_eq!(done.conversion.target_type, TargetType::Task);
    assert_eq!(done.conversion.task_id.as_deref(), Some(task_id.as_str()));
    let task = crate::tasks::get(&db, &task_id).unwrap().unwrap();
    assert_eq!(task.title, "Learn film photography");
    assert_eq!((task.due_date, task.planned_date), (None, None));
    assert_eq!(task.estimate_minutes, Some(90));
    assert!(
        task.notes.contains("used camera") && task.notes.contains("https://film.example/guide")
    );
    assert_eq!(task.tags, ["Creative"]);
    // The Explore item is kept as it was, with the link recorded.
    let kept = require(&db, &item.id).unwrap();
    assert_eq!(
        (kept.state, kept.archived_at, kept.revision),
        (item.state, None, item.revision)
    );
    assert_eq!(kept.conversions, vec![done.conversion.clone()]);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'explore.converted'"
        ),
        1
    );

    // A retry returns the same conversion without a second task.
    let retry = convert(&mut db, request.clone(), NOW + 2).unwrap();
    assert!(!retry.created);
    assert_eq!(retry.conversion, done.conversion);
    assert_eq!(count(&db, "SELECT count(*) FROM explore_conversions"), 1);
    // The operation id belongs to this item.
    let other = add(&mut db, json!({}));
    let mut misuse = request.clone();
    misuse.id = other.id.clone();
    assert_eq!(
        convert(&mut db, misuse, NOW).unwrap_err().field,
        Some("operationId")
    );
    // An unknown list is refused before anything is written.
    let bad_list = convert_request(
        &other,
        true,
        json!({ "type": "task", "taskId": id(), "listId": id() }),
    );
    assert_eq!(
        convert(&mut db, bad_list, NOW).unwrap_err().code,
        ErrorCode::Validation
    );
    assert_eq!(count(&db, "SELECT count(*) FROM explore_conversions"), 1);

    // A deleted task leaves the record with a null link.
    db.execute("DELETE FROM task_tags WHERE task_id = ?1", [&task_id])
        .unwrap();
    db.execute("DELETE FROM tasks WHERE id = ?1", [&task_id])
        .unwrap();
    assert_eq!(require(&db, &item.id).unwrap().conversions[0].task_id, None);
}

#[test]
fn conversion_to_a_project_keeps_the_item_and_is_retry_safe() {
    let (_temp, _profile, mut db) = open();
    let item = add(
        &mut db,
        json!({ "title": "Personal ML project idea", "category": "startup_idea",
                "description": "Build a small vision model" }),
    );
    let (project_id, board_id) = (id(), id());
    let target = json!({ "type": "project", "projectId": project_id, "boardId": board_id, "status": "planned" });
    assert_eq!(
        convert(&mut db, convert_request(&item, false, target.clone()), NOW)
            .unwrap_err()
            .field,
        Some("confirmed")
    );
    assert_eq!(count(&db, "SELECT count(*) FROM projects"), 0);

    let request = convert_request(&item, true, target);
    let done = convert(&mut db, request.clone(), NOW).unwrap();
    assert!(done.created);
    assert_eq!(
        done.conversion.project_id.as_deref(),
        Some(project_id.as_str())
    );
    let (name, description, status, board): (String, String, String, String) = db
        .query_row(
            "SELECT name, description, status, board_id FROM projects WHERE id = ?1",
            [&project_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        (
            name.as_str(),
            description.as_str(),
            status.as_str(),
            board.as_str()
        ),
        (
            "Personal ML project idea",
            "Build a small vision model",
            "planned",
            board_id.as_str()
        )
    );
    assert_eq!(require(&db, &item.id).unwrap().archived_at, None);

    // Retries (even after the link was recorded) never duplicate.
    assert!(!convert(&mut db, request.clone(), NOW + 1).unwrap().created);
    assert_eq!(count(&db, "SELECT count(*) FROM projects"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM explore_conversions"), 1);

    // If the link was lost after the project committed, a retry records it.
    db.execute("DELETE FROM explore_conversions", []).unwrap();
    let repaired = convert(&mut db, request, NOW + 2).unwrap();
    assert!(repaired.created);
    assert_eq!(count(&db, "SELECT count(*) FROM projects"), 1);

    // An item can also become a task later, intentionally; both links stay.
    let task = convert(
        &mut db,
        convert_request(&item, true, json!({ "type": "task", "taskId": id() })),
        NOW + 3,
    )
    .unwrap();
    assert_eq!(task.item.conversions.len(), 2);

    // Archived items must be restored before they are pursued.
    let current = require(&db, &item.id).unwrap();
    let (archived, _) = set_archived(
        &mut db,
        req(json!({ "id": current.id, "expectedRevision": current.revision, "archived": true })),
        NOW + 4,
    )
    .unwrap();
    let refused = convert(
        &mut db,
        convert_request(
            &archived,
            true,
            json!({ "type": "project", "projectId": id(), "boardId": id() }),
        ),
        NOW + 5,
    )
    .unwrap_err();
    assert_eq!(refused.code, ErrorCode::Conflict);
    assert_eq!(count(&db, "SELECT count(*) FROM projects"), 1);
}

#[test]
fn inbox_captures_convert_once_and_keep_their_content() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let capture_id = capture(
        &mut db,
        Some("\n  Try the new ramen place\nOpen late on Fridays"),
        Some("https://ramen.example/"),
        Privacy::Standard,
    );
    let request: InboxToExplore = req(json!({
        "itemId": capture_id, "operationId": id(), "category": "restaurant",
    }));
    let done = convert_inbox_item(&mut db, request.clone(), NOW + 1).unwrap();
    assert!(done.created);
    let item = done.explore_item.clone().unwrap();
    assert_eq!(item.title, "Try the new ramen place");
    assert!(item.description.contains("Open late on Fridays"));
    assert_eq!(item.url.as_deref(), Some("https://ramen.example/"));
    assert_eq!(item.category, Category::Restaurant);
    assert_eq!(item.tags[0].name, "Weekend");
    assert_eq!(
        item.source_inbox_item_id.as_deref(),
        Some(capture_id.as_str())
    );
    let capture_state: String = db
        .query_row(
            "SELECT state FROM inbox_items WHERE id = ?1",
            [&capture_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(capture_state, "converted");
    assert_eq!(
        inbox::for_item(&db, &capture_id).unwrap(),
        Some(item.id.clone())
    );
    assert_eq!(overview(&db).unwrap().inbox_conversions.len(), 1);

    // Retry returns the same item; a new operation on the same capture conflicts.
    let retry = convert_inbox_item(&mut db, request.clone(), NOW + 2).unwrap();
    assert!(!retry.created);
    assert_eq!(retry.explore_item_id, done.explore_item_id);
    let twice: InboxToExplore =
        req(json!({ "itemId": capture_id, "operationId": id(), "category": "place" }));
    assert_eq!(
        convert_inbox_item(&mut db, twice, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(count(&db, "SELECT count(*) FROM explore_items"), 1);

    // Private text never leaves the capture; a title is then required.
    let private = capture(
        &mut db,
        Some("Surprise trip for Sam"),
        None,
        Privacy::Private,
    );
    let untitled: InboxToExplore =
        req(json!({ "itemId": private, "operationId": id(), "category": "travel" }));
    assert_eq!(
        convert_inbox_item(&mut db, untitled, NOW)
            .unwrap_err()
            .field,
        Some("title")
    );
    let titled: InboxToExplore = req(json!({
        "itemId": private, "operationId": id(), "category": "travel", "title": "Trip idea",
    }));
    let converted = convert_inbox_item(&mut db, titled, NOW)
        .unwrap()
        .explore_item
        .unwrap();
    assert_eq!(
        (converted.title.as_str(), converted.description.as_str()),
        ("Trip idea", "")
    );
}

#[test]
fn inbox_image_captures_become_the_item_image() {
    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "view.png", PNG, NOW).unwrap();
    let capture_id = captures::capture(
        &mut db,
        NewCapture {
            id: id(),
            text: None,
            url: None,
            attachment_id: Some(image.clone()),
            source: Source::Inbox,
            privacy: Privacy::Standard,
            tags: Vec::new(),
            convert: None,
        },
        NOW,
    )
    .unwrap()
    .item
    .id;
    let done = convert_inbox_item(
        &mut db,
        req(json!({ "itemId": capture_id, "operationId": id(), "category": "inspiration" })),
        NOW,
    )
    .unwrap();
    let item = done.explore_item.unwrap();
    assert_eq!(item.title, "view.png");
    assert_eq!(item.image.map(|image| image.id), Some(image));
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn wire_shapes_match_the_shared_fixture() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/explore.json")).unwrap();
    let new: NewExploreItem = req(fixtures["newItem"].clone());
    assert_eq!(new.category, Category::Travel);
    for patch in fixtures["invalidNewItems"].as_array().unwrap() {
        let mut request = fixtures["newItem"].clone();
        for (key, value) in patch.as_object().unwrap() {
            request[key] = value.clone();
        }
        assert!(
            serde_json::from_value::<NewExploreItem>(request).is_err(),
            "{patch}"
        );
    }

    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "thumbnail.png", PNG, NOW).unwrap();
    let created = create(
        &mut db,
        NewExploreItem {
            image_attachment_id: Some(image),
            ..new
        },
        NOW,
    )
    .unwrap();
    let value = serde_json::to_value(&created).unwrap();
    assert_eq!(keys(&value), ["created", "item", "libraryDuplicate"]);
    assert_eq!(keys(&value["item"]), keys(&fixtures["item"]));
    assert_eq!(
        keys(&value["item"]["image"]),
        keys(&fixtures["item"]["image"])
    );
    assert_eq!(value["item"]["costLevel"], 3);

    let converted = convert(
        &mut db,
        convert_request(
            &created.item,
            true,
            json!({ "type": "task", "taskId": id() }),
        ),
        NOW,
    )
    .unwrap();
    let value = serde_json::to_value(&converted).unwrap();
    assert_eq!(keys(&value), ["conversion", "created", "item"]);
    assert_eq!(
        keys(&value["conversion"]),
        keys(&fixtures["place"]["conversions"][0])
    );
    assert_eq!(value["conversion"]["targetType"], "task");

    let capture_id = capture(&mut db, Some("Ramen"), None, Privacy::Standard);
    let from_inbox = convert_inbox_item(
        &mut db,
        req(json!({ "itemId": capture_id, "operationId": id(), "category": "restaurant" })),
        NOW,
    )
    .unwrap();
    let value = serde_json::to_value(&from_inbox).unwrap();
    assert_eq!(
        keys(&value),
        [
            "convertedAt",
            "created",
            "exploreItem",
            "exploreItemId",
            "itemId",
            "operationId"
        ]
    );
    let overview = serde_json::to_value(overview(&db).unwrap()).unwrap();
    assert_eq!(keys(&overview), ["inboxConversions", "items", "tags"]);
    assert_eq!(
        keys(&overview["inboxConversions"][0]),
        ["convertedAt", "exploreItemId", "itemId"]
    );
    let saved = save_to_library(
        &mut db,
        req(json!({ "id": created.item.id, "expectedRevision": created.item.revision, "resourceId": id() })),
        NOW,
    )
    .unwrap();
    assert_eq!(
        keys(&serde_json::to_value(&saved).unwrap()),
        ["duplicate", "item", "resourceCreated"]
    );
}

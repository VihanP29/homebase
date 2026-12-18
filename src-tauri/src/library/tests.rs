use rusqlite::{params, Connection};

use super::*;
use crate::{
    capture::{
        attachments,
        test_support::{count, id, open, NOW},
    },
    recovery,
    resources::{self as library_resources, ContentType, NewResource, ResourceArchive},
};

fn link(db: &mut Connection, url: &str, title: Option<&str>) -> String {
    library_resources::create(
        db,
        NewResource {
            id: id(),
            url: Some(url.into()),
            attachment_id: None,
            title: title.map(Into::into),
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

fn file(db: &mut Connection, name: &str, bytes: &[u8]) -> String {
    let attachment = id();
    attachments::store(db, &attachment, name, bytes, NOW).unwrap();
    library_resources::create(
        db,
        NewResource {
            id: id(),
            url: None,
            attachment_id: Some(attachment),
            title: None,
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

fn archive_resource(db: &mut Connection, resource: &str, archived: bool) {
    let revision = library_resources::require(db, resource).unwrap().revision;
    library_resources::set_archived(
        db,
        ResourceArchive {
            id: resource.into(),
            expected_revision: revision,
            archived,
        },
        NOW,
    )
    .unwrap();
}

fn topic(db: &Connection, title: &str) -> String {
    let topic = id();
    db.execute(
        "INSERT INTO learning_topics (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![topic, title, NOW],
    )
    .unwrap();
    topic
}

fn note(db: &Connection, title: Option<&str>, body: &str, private: bool) -> String {
    let note = id();
    db.execute(
        "INSERT INTO notes (id, title, body, privacy, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![note, title, body, if private { "private" } else { "standard" }, NOW],
    )
    .unwrap();
    note
}

fn new_collection(title: &str) -> NewCollection {
    NewCollection {
        id: id(),
        title: title.into(),
        description: None,
    }
}

fn membership(collection: &str, resource: &str) -> Membership {
    Membership {
        collection_id: collection.into(),
        resource_id: resource.into(),
    }
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    result.unwrap_err().code
}

fn field<T: std::fmt::Debug>(result: Result<T>) -> Option<&'static str> {
    result.unwrap_err().field
}

#[test]
fn collections_are_created_idempotently_edited_and_revision_checked() {
    let (_temp, _profile, mut db) = open();
    let new = NewCollection {
        description: Some("  Papers and talks ".into()),
        ..new_collection("  Databases ")
    };
    let (created, inserted) = collections::create(&mut db, new.clone(), NOW).unwrap();
    assert!(inserted);
    assert_eq!(
        (created.title.as_str(), created.description.as_str()),
        ("Databases", "Papers and talks")
    );
    assert_eq!((created.revision, created.sort_order), (0, 1));
    // A retry returns the same row; the same id with other fields conflicts.
    let (retried, inserted) = collections::create(&mut db, new.clone(), NOW + 1).unwrap();
    assert!(!inserted);
    assert_eq!(retried, created);
    let other = NewCollection {
        title: "Other".into(),
        ..new.clone()
    };
    assert_eq!(
        code(collections::create(&mut db, other, NOW)),
        ErrorCode::Conflict
    );
    assert_eq!(
        field(collections::create(&mut db, new_collection("  "), NOW)),
        Some("title")
    );
    assert_eq!(
        field(collections::create(
            &mut db,
            new_collection(&"x".repeat(201)),
            NOW
        )),
        Some("title")
    );
    let long = NewCollection {
        description: Some("d".repeat(2001)),
        ..new_collection("Long")
    };
    assert_eq!(
        field(collections::create(&mut db, long, NOW)),
        Some("description")
    );
    let bad_id = NewCollection {
        id: "not-an-id".into(),
        ..new_collection("Bad")
    };
    assert_eq!(field(collections::create(&mut db, bad_id, NOW)), Some("id"));
    assert_eq!(count(&db, "SELECT count(*) FROM resource_collections"), 1);

    let edit = CollectionEdit {
        id: created.id.clone(),
        expected_revision: 0,
        title: "Database internals".into(),
        description: "".into(),
    };
    let (edited, changed) = collections::edit(&mut db, edit.clone(), NOW + 2).unwrap();
    assert!(changed);
    assert_eq!((edited.revision, edited.updated_at), (1, NOW + 2));
    // A stale revision conflicts; an unchanged edit keeps the revision.
    assert_eq!(
        code(collections::edit(&mut db, edit, NOW)),
        ErrorCode::Conflict
    );
    let same = CollectionEdit {
        id: created.id.clone(),
        expected_revision: 1,
        title: "Database internals".into(),
        description: "".into(),
    };
    let (unchanged, changed) = collections::edit(&mut db, same, NOW).unwrap();
    assert!(!changed);
    assert_eq!(unchanged.revision, 1);
    let missing = CollectionEdit {
        id: id(),
        expected_revision: 0,
        title: "x".into(),
        description: "".into(),
    };
    assert_eq!(
        code(collections::edit(&mut db, missing, NOW)),
        ErrorCode::NotFound
    );
    // Search indexes collections (017 triggers).
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM search_documents WHERE entity_type = 'collection' AND title = 'Database internals'"
        ),
        1
    );
}

#[test]
fn collections_order_membership_and_archive_rules() {
    let (_temp, _profile, mut db) = open();
    let (a, _) = collections::create(&mut db, new_collection("Alpha"), NOW).unwrap();
    let (b, _) = collections::create(&mut db, new_collection("Beta"), NOW).unwrap();
    let (c, _) = collections::create(&mut db, new_collection("Gamma"), NOW).unwrap();
    let ids = |list: &[Collection]| list.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
    assert_eq!(
        ids(&collections::list(&db).unwrap()),
        [a.id.clone(), b.id.clone(), c.id.clone()]
    );

    // Reordering needs every active collection exactly once.
    let order = vec![c.id.clone(), a.id.clone(), b.id.clone()];
    let reordered = collections::reorder(&mut db, CollectionOrder { ids: order.clone() }).unwrap();
    assert_eq!(ids(&reordered), order);
    assert!(reordered.iter().all(|c| c.revision == 0));
    let partial = CollectionOrder {
        ids: vec![c.id.clone(), a.id.clone()],
    };
    assert_eq!(
        code(collections::reorder(&mut db, partial)),
        ErrorCode::Conflict
    );
    let repeated = CollectionOrder {
        ids: vec![c.id.clone(), c.id.clone(), a.id.clone()],
    };
    assert_eq!(field(collections::reorder(&mut db, repeated)), Some("ids"));

    // Membership: ordered, no duplicates, idempotent.
    let r1 = link(&mut db, "https://example.com/one", Some("One"));
    let r2 = link(&mut db, "https://example.com/two", Some("Two"));
    let r3 = link(&mut db, "https://example.com/three", Some("Three"));
    for resource in [&r1, &r2, &r3] {
        assert!(
            collections::add(&mut db, membership(&a.id, resource), NOW)
                .unwrap()
                .1
        );
    }
    let (again, added) = collections::add(&mut db, membership(&a.id, &r2), NOW).unwrap();
    assert!(!added);
    assert_eq!(again.resource_ids, [r1.clone(), r2.clone(), r3.clone()]);
    assert_eq!(
        count(&db, "SELECT count(*) FROM collection_resources"),
        3,
        "a resource is in a collection once"
    );
    // The same resource in another collection is not a copy.
    collections::add(&mut db, membership(&b.id, &r2), NOW).unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 3);
    assert_eq!(
        collections::for_resource(&db, &r2).unwrap(),
        [a.id.clone(), b.id.clone()],
        "in collection order"
    );

    let members = collections::reorder_members(
        &mut db,
        MemberOrder {
            collection_id: a.id.clone(),
            resource_ids: vec![r3.clone(), r1.clone(), r2.clone()],
        },
    )
    .unwrap();
    assert_eq!(members.resource_ids, [r3.clone(), r1.clone(), r2.clone()]);
    assert_eq!(members.revision, 0, "ordering keeps the revision");
    let stale = MemberOrder {
        collection_id: a.id.clone(),
        resource_ids: vec![r3.clone(), r1.clone()],
    };
    assert_eq!(
        code(collections::reorder_members(&mut db, stale)),
        ErrorCode::Conflict
    );
    // New members go to the end.
    let (removed, gone) = collections::remove(&mut db, membership(&a.id, &r1)).unwrap();
    assert!(gone);
    assert_eq!(removed.resource_ids, [r3.clone(), r2.clone()]);
    assert!(
        !collections::remove(&mut db, membership(&a.id, &r1))
            .unwrap()
            .1
    );
    let (readded, _) = collections::add(&mut db, membership(&a.id, &r1), NOW).unwrap();
    assert_eq!(readded.resource_ids, [r3.clone(), r2.clone(), r1.clone()]);

    // Missing and archived resources.
    assert_eq!(
        code(collections::add(&mut db, membership(&a.id, &id()), NOW)),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(collections::add(&mut db, membership(&id(), &r1), NOW)),
        ErrorCode::NotFound
    );
    assert_eq!(
        field(collections::add(&mut db, membership(&a.id, "bad"), NOW)),
        Some("resourceId")
    );
    let r4 = link(&mut db, "https://example.com/four", Some("Four"));
    archive_resource(&mut db, &r4, true);
    assert_eq!(
        code(collections::add(&mut db, membership(&a.id, &r4), NOW)),
        ErrorCode::Conflict
    );

    // Archived collections are read-only, keep members, and restore at the end.
    let archive = CollectionArchive {
        id: a.id.clone(),
        expected_revision: 0,
        archived: true,
    };
    let (archived, changed) = collections::set_archived(&mut db, archive.clone(), NOW + 5).unwrap();
    assert!(changed);
    assert_eq!(
        (archived.archived_at, archived.revision),
        (Some(NOW + 5), 1)
    );
    assert_eq!(archived.resource_ids.len(), 3);
    assert_eq!(
        code(collections::set_archived(&mut db, archive, NOW)),
        ErrorCode::Conflict
    );
    assert_eq!(
        code(collections::add(&mut db, membership(&a.id, &r4), NOW)),
        ErrorCode::Conflict
    );
    assert_eq!(
        code(collections::remove(&mut db, membership(&a.id, &r1))),
        ErrorCode::Conflict
    );
    let edit = CollectionEdit {
        id: a.id.clone(),
        expected_revision: 1,
        title: "Renamed".into(),
        description: "".into(),
    };
    assert_eq!(
        code(collections::edit(&mut db, edit, NOW)),
        ErrorCode::Conflict
    );
    assert!(!collections::is_active(&db, &a.id).unwrap());
    let listed = collections::list(&db).unwrap();
    assert_eq!(
        listed.last().unwrap().id,
        a.id,
        "archived collections list last"
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM search_documents WHERE entity_type = 'collection'"
        ),
        2
    );
    // The active order no longer includes the archived collection.
    collections::reorder(
        &mut db,
        CollectionOrder {
            ids: vec![b.id.clone(), c.id.clone()],
        },
    )
    .unwrap();
    let restore = CollectionArchive {
        id: a.id.clone(),
        expected_revision: 1,
        archived: false,
    };
    let (restored, _) = collections::set_archived(&mut db, restore, NOW + 6).unwrap();
    assert_eq!(restored.archived_at, None);
    assert_eq!(restored.resource_ids.len(), 3);
    assert_eq!(
        ids(&collections::list(&db).unwrap()),
        [b.id.clone(), c.id.clone(), a.id.clone()]
    );
    assert!(collections::is_active(&db, &a.id).unwrap());
}

#[test]
fn details_track_minutes_and_resume_position_with_their_own_revision() {
    let (_temp, _profile, mut db) = open();
    let resource = link(&mut db, "https://videos.example/talk", Some("A talk"));
    let start = details(&db, &resource);
    assert_eq!(
        (
            start.estimated_minutes,
            start.resume_position,
            start.revision
        ),
        (None, None, 0)
    );
    let edit = DetailsEdit {
        resource_id: resource.clone(),
        expected_revision: 0,
        estimated_minutes: Some(42),
        resume_position: Some("  12:30 ".into()),
    };
    let (saved, changed) = enrich::set_details(&mut db, edit.clone(), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!(saved.estimated_minutes, Some(42));
    assert_eq!(saved.resume_position.as_deref(), Some("12:30"));
    assert_eq!(
        (saved.resume_updated_at, saved.revision),
        (Some(NOW + 1), 1)
    );
    // The resource's own revision and updated time are untouched.
    let core = library_resources::require(&db, &resource).unwrap();
    assert_eq!((core.revision, core.updated_at), (0, NOW));
    // Stale revisions conflict.
    assert_eq!(
        code(enrich::set_details(&mut db, edit, NOW)),
        ErrorCode::Conflict
    );

    // Changing only the estimate keeps the resume time.
    let minutes_only = DetailsEdit {
        resource_id: resource.clone(),
        expected_revision: 1,
        estimated_minutes: Some(45),
        resume_position: Some("12:30".into()),
    };
    let (kept, _) = enrich::set_details(&mut db, minutes_only, NOW + 9).unwrap();
    assert_eq!(kept.resume_updated_at, Some(NOW + 1));
    // Blank clears the position.
    let cleared = DetailsEdit {
        resource_id: resource.clone(),
        expected_revision: 2,
        estimated_minutes: None,
        resume_position: Some("   ".into()),
    };
    let (cleared, _) = enrich::set_details(&mut db, cleared, NOW).unwrap();
    assert_eq!(
        (
            cleared.estimated_minutes,
            cleared.resume_position,
            cleared.resume_updated_at
        ),
        (None, None, None)
    );
    // An unchanged edit is a no-op.
    let noop = DetailsEdit {
        resource_id: resource.clone(),
        expected_revision: 3,
        estimated_minutes: None,
        resume_position: None,
    };
    assert!(!enrich::set_details(&mut db, noop, NOW).unwrap().1);

    for (minutes, position, bad) in [
        (Some(0), None, "estimatedMinutes"),
        (Some(100_001), None, "estimatedMinutes"),
        (None, Some("p".repeat(101)), "resumePosition"),
        (None, Some("page\n4".to_owned()), "resumePosition"),
    ] {
        let edit = DetailsEdit {
            resource_id: resource.clone(),
            expected_revision: 3,
            estimated_minutes: minutes,
            resume_position: position,
        };
        assert_eq!(field(enrich::set_details(&mut db, edit, NOW)), Some(bad));
    }
    let missing = DetailsEdit {
        resource_id: id(),
        expected_revision: 0,
        estimated_minutes: Some(5),
        resume_position: None,
    };
    assert_eq!(
        code(enrich::set_details(&mut db, missing, NOW)),
        ErrorCode::NotFound
    );
    archive_resource(&mut db, &resource, true);
    let archived = DetailsEdit {
        resource_id: resource.clone(),
        expected_revision: 3,
        estimated_minutes: Some(5),
        resume_position: None,
    };
    assert_eq!(
        code(enrich::set_details(&mut db, archived, NOW)),
        ErrorCode::Conflict
    );
    // The database CHECKs back the rules.
    assert!(db
        .execute(
            "UPDATE resources SET estimated_minutes = 0 WHERE id = ?1",
            [&resource]
        )
        .is_err());
}

fn details(db: &Connection, resource: &str) -> ResourceDetails {
    enrich::details(db, resource).unwrap()
}

fn set_resume(db: &mut Connection, resource: &str, position: &str, at: i64) {
    let revision = details(db, resource).revision;
    let edit = DetailsEdit {
        resource_id: resource.into(),
        expected_revision: revision,
        estimated_minutes: None,
        resume_position: Some(position.into()),
    };
    enrich::set_details(db, edit, at).unwrap();
}

#[test]
fn continue_list_and_recently_accessed_order() {
    let (_temp, _profile, mut db) = open();
    let first = link(&mut db, "https://example.com/first", Some("First"));
    let second = link(&mut db, "https://example.com/second", Some("Second"));
    let third = link(&mut db, "https://example.com/third", Some("Third"));
    let never = link(&mut db, "https://example.com/never", Some("Never opened"));
    library_resources::record_opened(&mut db, &first, NOW + 10).unwrap();
    library_resources::record_opened(&mut db, &second, NOW + 30).unwrap();
    library_resources::record_opened(&mut db, &third, NOW + 20).unwrap();

    let recent = enrich::recently_accessed(&db, 10).unwrap();
    let order: Vec<&str> = recent.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(order, [second.as_str(), third.as_str(), first.as_str()]);
    assert!(!order.contains(&never.as_str()));
    assert_eq!(recent[0].host.as_deref(), Some("example.com"));
    assert_eq!(recent[0].content_type, ContentType::Article);
    assert_eq!(enrich::recently_accessed(&db, 2).unwrap().len(), 2);
    assert_eq!(field(enrich::recently_accessed(&db, 0)), Some("limit"));
    assert_eq!(field(enrich::recently_accessed(&db, 51)), Some("limit"));
    // Reopening moves a resource to the front; archived ones drop out.
    library_resources::record_opened(&mut db, &first, NOW + 40).unwrap();
    archive_resource(&mut db, &second, true);
    let order: Vec<String> = enrich::recently_accessed(&db, 10)
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(order, [first.clone(), third.clone()]);

    // Continue: active, unfinished, with a position, latest position first.
    set_resume(&mut db, &first, "page 4", NOW + 1);
    set_resume(&mut db, &third, "08:15", NOW + 2);
    set_resume(&mut db, &never, "chapter 2", NOW + 3);
    assert_eq!(
        enrich::continue_ids(&db).unwrap(),
        [never.clone(), third.clone(), first.clone()]
    );
    let revision = library_resources::require(&db, &never).unwrap().revision;
    library_resources::set_flags(
        &mut db,
        library_resources::ResourceFlags {
            id: never.clone(),
            expected_revision: revision,
            favorite: None,
            reading_status: Some(library_resources::ReadingStatus::Done),
            link_broken: None,
        },
        NOW,
    )
    .unwrap();
    assert_eq!(
        enrich::continue_ids(&db).unwrap(),
        [third.clone(), first.clone()]
    );
    let overview = overview(&db).unwrap();
    assert_eq!(overview.continue_ids, [third, first]);
    assert_eq!(overview.details.len(), 4);
}

#[test]
fn annotations_are_idempotent_validated_and_revision_checked() {
    let (_temp, _profile, mut db) = open();
    let resource = link(&mut db, "https://example.com/paper", Some("Paper"));
    let new = NewAnnotation {
        id: id(),
        resource_id: resource.clone(),
        body: "  B-trees beat LSM for reads here. ".into(),
        position_label: Some("page 3".into()),
    };
    let (created, inserted) = enrich::create_annotation(&mut db, new.clone(), NOW).unwrap();
    assert!(inserted);
    assert_eq!(created.body, "B-trees beat LSM for reads here.");
    assert_eq!(created.position_label.as_deref(), Some("page 3"));
    let (retried, inserted) = enrich::create_annotation(&mut db, new.clone(), NOW + 1).unwrap();
    assert!(!inserted);
    assert_eq!(retried, created);
    let other = NewAnnotation {
        body: "Different".into(),
        ..new.clone()
    };
    assert_eq!(
        code(enrich::create_annotation(&mut db, other, NOW)),
        ErrorCode::Conflict
    );
    let second = NewAnnotation {
        id: id(),
        body: "Second thought".into(),
        position_label: None,
        ..new.clone()
    };
    enrich::create_annotation(&mut db, second.clone(), NOW + 2).unwrap();
    let listed = enrich::annotations(&db, &resource).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, created.id, "oldest first");

    for (body, label, bad) in [
        (" ", None, "body"),
        (&*"b".repeat(5001), None, "body"),
        ("ok", Some("l".repeat(101)), "positionLabel"),
    ] {
        let invalid = NewAnnotation {
            id: id(),
            resource_id: resource.clone(),
            body: body.into(),
            position_label: label,
        };
        assert_eq!(
            field(enrich::create_annotation(&mut db, invalid, NOW)),
            Some(bad)
        );
    }
    let missing = NewAnnotation {
        id: id(),
        resource_id: id(),
        ..second.clone()
    };
    assert_eq!(
        code(enrich::create_annotation(&mut db, missing, NOW)),
        ErrorCode::NotFound
    );

    let edit = AnnotationEdit {
        id: created.id.clone(),
        expected_revision: 0,
        body: "Edited".into(),
        position_label: None,
    };
    let (edited, changed) = enrich::edit_annotation(&mut db, edit.clone(), NOW + 3).unwrap();
    assert!(changed);
    assert_eq!((edited.revision, edited.position_label), (1, None));
    assert_eq!(
        code(enrich::edit_annotation(&mut db, edit, NOW)),
        ErrorCode::Conflict
    );
    let stale = AnnotationRef {
        id: created.id.clone(),
        expected_revision: 0,
    };
    assert_eq!(
        code(enrich::delete_annotation(&mut db, stale)),
        ErrorCode::Conflict
    );

    // Archived resources are read-only, annotations included.
    archive_resource(&mut db, &resource, true);
    let blocked = AnnotationRef {
        id: created.id.clone(),
        expected_revision: 1,
    };
    assert_eq!(
        code(enrich::delete_annotation(&mut db, blocked.clone())),
        ErrorCode::Conflict
    );
    let more = NewAnnotation { id: id(), ..second };
    assert_eq!(
        code(enrich::create_annotation(&mut db, more, NOW)),
        ErrorCode::Conflict
    );
    archive_resource(&mut db, &resource, false);
    assert_eq!(
        enrich::delete_annotation(&mut db, blocked).unwrap(),
        resource
    );
    assert_eq!(enrich::annotations(&db, &resource).unwrap().len(), 1);
    let gone = AnnotationRef {
        id: created.id,
        expected_revision: 1,
    };
    assert_eq!(
        code(enrich::delete_annotation(&mut db, gone)),
        ErrorCode::NotFound
    );
}

#[test]
fn topic_links_and_note_references_never_duplicate() {
    let (_temp, _profile, mut db) = open();
    let resource = link(&mut db, "https://example.com/video", Some("Storage video"));
    let storage = topic(&db, "Storage engines");
    let networks = topic(&db, "Networks");
    let topic_link = |topic: &str| TopicLink {
        topic_id: topic.into(),
        resource_id: resource.clone(),
    };
    assert!(enrich::link_topic(&mut db, topic_link(&storage), NOW).unwrap());
    assert!(!enrich::link_topic(&mut db, topic_link(&storage), NOW).unwrap());
    assert!(enrich::link_topic(&mut db, topic_link(&networks), NOW).unwrap());
    assert_eq!(count(&db, "SELECT count(*) FROM topic_resources"), 2);
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 1);
    assert_eq!(
        field(enrich::link_topic(&mut db, topic_link(&id()), NOW)),
        Some("topicId")
    );
    db.execute(
        "UPDATE learning_topics SET archived_at = 1 WHERE id = ?1",
        [&networks],
    )
    .unwrap();
    let archived = topic(&db, "Archived topic");
    db.execute(
        "UPDATE learning_topics SET archived_at = 1 WHERE id = ?1",
        [&archived],
    )
    .unwrap();
    assert_eq!(
        field(enrich::link_topic(&mut db, topic_link(&archived), NOW)),
        Some("topicId")
    );
    // Unlinking works for archived topics too and is idempotent.
    assert!(enrich::unlink_topic(&mut db, topic_link(&networks)).unwrap());
    assert!(!enrich::unlink_topic(&mut db, topic_link(&networks)).unwrap());
    let topics = topic_options(&db).unwrap();
    assert_eq!(topics.len(), 3);
    assert!(topics.last().unwrap().archived);

    let reading = note(&db, Some("Reading list"), "body", false);
    let private = note(&db, None, "secret body text", true);
    let untitled = note(&db, None, "  First line of an untitled note", false);
    let note_link = |note: &str| NoteLink {
        note_id: note.into(),
        resource_id: resource.clone(),
    };
    assert!(enrich::link_note(&mut db, note_link(&reading), NOW).unwrap());
    assert!(!enrich::link_note(&mut db, note_link(&reading), NOW).unwrap());
    assert!(enrich::link_note(&mut db, note_link(&private), NOW).unwrap());
    assert_eq!(count(&db, "SELECT count(*) FROM note_resources"), 2);
    assert_eq!(
        field(enrich::link_note(&mut db, note_link(&id()), NOW)),
        Some("noteId")
    );
    let notes = note_options(&db).unwrap();
    let title = |id: &str| notes.iter().find(|n| n.id == id).unwrap().title.clone();
    assert_eq!(title(&private), "Private note", "private bodies never leak");
    assert_eq!(title(&untitled), "First line of an untitled note");
    // An archived note stays listed while referenced, and cannot gain links.
    db.execute("UPDATE notes SET archived_at = 1 WHERE id = ?1", [&reading])
        .unwrap();
    let notes = note_options(&db).unwrap();
    assert!(notes.iter().any(|n| n.id == reading && n.archived));
    assert!(enrich::unlink_note(&mut db, note_link(&reading)).unwrap());
    assert_eq!(
        field(enrich::link_note(&mut db, note_link(&reading), NOW)),
        Some("noteId")
    );
    assert!(!note_options(&db).unwrap().iter().any(|n| n.id == reading));

    // Archived resources cannot gain links; deleting a note cascades.
    archive_resource(&mut db, &resource, true);
    assert_eq!(
        code(enrich::link_topic(&mut db, topic_link(&storage), NOW)),
        ErrorCode::Conflict
    );
    assert_eq!(
        code(enrich::link_note(&mut db, note_link(&untitled), NOW)),
        ErrorCode::Conflict
    );
    assert_eq!(
        code(enrich::link_topic(
            &mut db,
            TopicLink {
                topic_id: storage.clone(),
                resource_id: id()
            },
            NOW
        )),
        ErrorCode::NotFound
    );
    db.execute("DELETE FROM notes WHERE id = ?1", [&private])
        .unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM note_resources"), 0);
    let overview = overview(&db).unwrap();
    assert_eq!(
        overview.topic_links,
        [TopicLink {
            topic_id: storage,
            resource_id: resource
        }]
    );
}

#[test]
fn duplicate_hints_are_conservative_and_dismissible() {
    let (_temp, _profile, mut db) = open();
    let base = link(
        &mut db,
        "https://www.example.com/posts/storage/",
        Some("Database storage internals"),
    );
    // Same page apart from scheme, www, trailing slash and tracking.
    let similar = link(
        &mut db,
        "http://example.com/posts/storage?utm_source=newsletter",
        Some("Something else"),
    );
    // Same title (case and punctuation aside) on the same site.
    let same_title = link(
        &mut db,
        "https://example.com/archive/2024/storage",
        Some("Database Storage Internals!"),
    );
    // Same title on another site, and a different page on the same site.
    let other_site = link(
        &mut db,
        "https://blog.other.org/storage",
        Some("Database storage internals"),
    );
    let other_page = link(
        &mut db,
        "https://example.com/posts/networks",
        Some("Networks"),
    );
    // Kept query parameters make a different page.
    let page_two = link(
        &mut db,
        "https://example.com/posts/storage?page=2",
        Some("Page two"),
    );

    let hints = enrich::duplicate_hints(&db, &base).unwrap();
    let found: Vec<(&str, HintReason)> = hints
        .iter()
        .map(|h| (h.resource_id.as_str(), h.reason))
        .collect();
    assert_eq!(
        found,
        [
            (similar.as_str(), HintReason::SimilarAddress),
            (same_title.as_str(), HintReason::SameTitleAndHost)
        ]
    );
    for unrelated in [&other_site, &other_page, &page_two] {
        assert!(!hints.iter().any(|h| &h.resource_id == unrelated));
    }
    // Hints are symmetric.
    assert!(enrich::duplicate_hints(&db, &similar)
        .unwrap()
        .iter()
        .any(|h| h.resource_id == base));

    // Files: same name with different content is a hint; never a block.
    let notes_a = file(&mut db, "notes.pdf", b"%PDF-1.4 one");
    let notes_b = file(&mut db, "Notes.PDF", b"%PDF-1.4 two");
    assert_ne!(notes_a, notes_b);
    let file_hints = enrich::duplicate_hints(&db, &notes_a).unwrap();
    assert_eq!(file_hints.len(), 1);
    assert_eq!(
        (file_hints[0].resource_id.as_str(), file_hints[0].reason),
        (notes_b.as_str(), HintReason::SameFileName)
    );

    // Dismissing is stored once per pair, either way round.
    let dismissal = DuplicateDismissal {
        resource_id: similar.clone(),
        other_resource_id: base.clone(),
    };
    assert!(enrich::dismiss_hint(&mut db, dismissal, NOW).unwrap());
    let reverse = DuplicateDismissal {
        resource_id: base.clone(),
        other_resource_id: similar.clone(),
    };
    assert!(!enrich::dismiss_hint(&mut db, reverse, NOW).unwrap());
    assert_eq!(
        count(&db, "SELECT count(*) FROM resource_duplicate_dismissals"),
        1
    );
    let hints = enrich::duplicate_hints(&db, &base).unwrap();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].resource_id, same_title);
    let selfie = DuplicateDismissal {
        resource_id: base.clone(),
        other_resource_id: base.clone(),
    };
    assert_eq!(
        field(enrich::dismiss_hint(&mut db, selfie, NOW)),
        Some("otherResourceId")
    );
    let missing = DuplicateDismissal {
        resource_id: base.clone(),
        other_resource_id: id(),
    };
    assert_eq!(
        code(enrich::dismiss_hint(&mut db, missing, NOW)),
        ErrorCode::NotFound
    );
    // Archived duplicates are still hinted, marked archived.
    archive_resource(&mut db, &same_title, true);
    assert!(enrich::duplicate_hints(&db, &base).unwrap()[0].archived);
    // The exact normalized URL is still refused (returned as the existing one).
    let duplicate = library_resources::create(
        &mut db,
        NewResource {
            id: id(),
            url: Some("https://WWW.example.com/posts/storage/".into()),
            attachment_id: None,
            title: None,
            notes: None,
            content_type: None,
            tags: Vec::new(),
            project_id: None,
        },
        NOW,
    )
    .unwrap();
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.resource.id, base);
}

#[test]
fn local_metadata_derives_titles_and_types_without_network() {
    let cases = [
        (
            "https://blog.example.com/posts/database-storage_internals.html",
            "Database storage internals",
            ContentType::Article,
            Some("blog.example.com"),
        ),
        (
            "https://www.youtube.com/watch?v=abc123",
            "Video on YouTube",
            ContentType::Video,
            Some("youtube.com"),
        ),
        (
            "https://github.com/rusqlite/rusqlite/tree/master",
            "rusqlite/rusqlite",
            ContentType::Repository,
            Some("github.com"),
        ),
        (
            "https://example.com/papers/consensus%20replication.pdf",
            "Consensus replication",
            ContentType::Pdf,
            Some("example.com"),
        ),
        (
            "https://news.example.com/item/123456",
            "Item",
            ContentType::Article,
            Some("news.example.com"),
        ),
        (
            "https://www.example.com/",
            "example.com",
            ContentType::Website,
            Some("example.com"),
        ),
    ];
    for (url, title, content_type, site) in cases {
        let meta = metadata::for_link(url);
        assert_eq!(meta.title, title, "{url}");
        assert_eq!(meta.content_type, content_type, "{url}");
        assert_eq!(meta.site.as_deref(), site, "{url}");
        assert_eq!(meta.source, metadata::Source::Local);
    }
    assert!(metadata::remote_lookup("https://example.com/").is_none());
    let pdf = metadata::for_file("consensus_and-replication.pdf");
    assert_eq!(
        (pdf.title.as_str(), pdf.content_type),
        ("Consensus and replication", ContentType::Pdf)
    );
    assert_eq!(
        metadata::for_file("cover.JPG").content_type,
        ContentType::Image
    );
    assert_eq!(
        metadata::for_file("novel.epub").content_type,
        ContentType::Book
    );
    assert_eq!(metadata::for_file("README").content_type, ContentType::File);
    assert_eq!(metadata::for_file("%e2%82.txt").title, "%e2%82");

    // The inspector suggests a better title only for a raw `host/path` one.
    let (_temp, _profile, mut db) = open();
    let untitled = link(
        &mut db,
        "https://example.com/posts/write-ahead-logging/",
        None,
    );
    let enrichment = enrich::enrichment(&db, &untitled).unwrap();
    assert_eq!(
        enrichment.suggested_title.as_deref(),
        Some("Write ahead logging")
    );
    let titled = link(
        &mut db,
        "https://example.com/posts/mvcc",
        Some("My MVCC notes"),
    );
    assert_eq!(
        enrich::enrichment(&db, &titled).unwrap().suggested_title,
        None
    );
    assert_eq!(code(enrich::enrichment(&db, &id())), ErrorCode::NotFound);
}

#[test]
fn backups_cover_library_tables_and_schema_validates() {
    let (_temp, profile, mut db) = open();
    validate_schema(&db).unwrap();
    let resource = link(&mut db, "https://example.com/backed-up", Some("Backed up"));
    let (collection, _) = collections::create(&mut db, new_collection("Kept"), NOW).unwrap();
    collections::add(&mut db, membership(&collection.id, &resource), NOW).unwrap();
    set_resume(&mut db, &resource, "page 9", NOW);
    let annotation = NewAnnotation {
        id: id(),
        resource_id: resource.clone(),
        body: "Survives restore".into(),
        position_label: None,
    };
    enrich::create_annotation(&mut db, annotation, NOW).unwrap();
    let synthetic_topic = topic(&db, "Restore topic");
    let synthetic_note = note(&db, Some("Restore note"), "", false);
    enrich::link_topic(
        &mut db,
        TopicLink {
            topic_id: synthetic_topic,
            resource_id: resource.clone(),
        },
        NOW,
    )
    .unwrap();
    enrich::link_note(
        &mut db,
        NoteLink {
            note_id: synthetic_note,
            resource_id: resource.clone(),
        },
        NOW,
    )
    .unwrap();
    let before = overview(&db).unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();

    // Lose everything after the backup, then restore.
    db.execute_batch(
        "DELETE FROM resource_annotations; DELETE FROM note_resources; DELETE FROM topic_resources;
         DELETE FROM collection_resources; DELETE FROM resource_collections;
         UPDATE resources SET resume_position = NULL, resume_updated_at = NULL;",
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    assert_eq!(overview(&db).unwrap(), before);
    assert_eq!(enrich::annotations(&db, &resource).unwrap().len(), 1);
}

#[test]
fn wire_shapes_match_the_shared_fixture() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/library.json")).unwrap();
    let keys = |value: &serde_json::Value| {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let (_temp, _profile, mut db) = open();
    let resource = link(&mut db, "https://example.com/wire", Some("Wire"));
    let (collection, _) = collections::create(&mut db, new_collection("Wire"), NOW).unwrap();
    collections::add(&mut db, membership(&collection.id, &resource), NOW).unwrap();
    let synthetic_topic = topic(&db, "Wire topic");
    let synthetic_note = note(&db, Some("Wire note"), "", false);
    enrich::link_topic(
        &mut db,
        TopicLink {
            topic_id: synthetic_topic,
            resource_id: resource.clone(),
        },
        NOW,
    )
    .unwrap();
    enrich::link_note(
        &mut db,
        NoteLink {
            note_id: synthetic_note,
            resource_id: resource.clone(),
        },
        NOW,
    )
    .unwrap();
    set_resume(&mut db, &resource, "12:30", NOW);
    library_resources::record_opened(&mut db, &resource, NOW).unwrap();
    let new: NewAnnotation = serde_json::from_value(fixtures["newAnnotation"].clone()).unwrap();
    let new = NewAnnotation {
        resource_id: resource.clone(),
        ..new
    };
    enrich::create_annotation(&mut db, new, NOW).unwrap();

    let overview = serde_json::to_value(overview(&db).unwrap()).unwrap();
    assert_eq!(keys(&overview), keys(&fixtures["overview"]));
    for (name, list) in [
        ("details", "details"),
        ("collection", "collections"),
        ("topic", "topics"),
        ("topicLink", "topicLinks"),
        ("note", "notes"),
        ("noteLink", "noteLinks"),
    ] {
        assert_eq!(keys(&overview[list][0]), keys(&fixtures[name]), "{name}");
    }
    let enrichment = serde_json::to_value(enrich::enrichment(&db, &resource).unwrap()).unwrap();
    assert_eq!(keys(&enrichment), keys(&fixtures["enrichment"]));
    assert_eq!(
        keys(&enrichment["annotations"][0]),
        keys(&fixtures["annotation"])
    );
    assert_eq!(
        keys(&enrichment["metadata"]),
        keys(&fixtures["enrichment"]["metadata"])
    );
    let recent = serde_json::to_value(enrich::recently_accessed(&db, 5).unwrap()).unwrap();
    assert_eq!(keys(&recent[0]), keys(&fixtures["recent"]));
    assert_eq!(fixtures["hint"]["reason"], "same_title_and_host");
    for request in [
        "newCollection",
        "collectionEdit",
        "detailsEdit",
        "annotationEdit",
    ] {
        let mut value = fixtures[request].clone();
        value["unexpected"] = serde_json::Value::Bool(true);
        let rejected = match request {
            "newCollection" => serde_json::from_value::<NewCollection>(value).is_err(),
            "collectionEdit" => serde_json::from_value::<CollectionEdit>(value).is_err(),
            "detailsEdit" => serde_json::from_value::<DetailsEdit>(value).is_err(),
            _ => serde_json::from_value::<AnnotationEdit>(value).is_err(),
        };
        assert!(rejected, "{request} rejects unknown fields");
    }
    serde_json::from_value::<NewCollection>(fixtures["newCollection"].clone()).unwrap();
    serde_json::from_value::<CollectionEdit>(fixtures["collectionEdit"].clone()).unwrap();
    serde_json::from_value::<DetailsEdit>(fixtures["detailsEdit"].clone()).unwrap();
    serde_json::from_value::<AnnotationEdit>(fixtures["annotationEdit"].clone()).unwrap();
}

#[test]
fn a_v20_profile_upgrades_and_keeps_resources() {
    let temp = tempfile::tempdir().unwrap();
    let profile = crate::db::Profile::lock(temp.path()).unwrap();
    let legacy = Connection::open(profile.database_path()).unwrap();
    for script in [
        include_str!("../../migrations/001_settings.sql"),
        include_str!("../../migrations/002_activity.sql"),
        include_str!("../../migrations/003_tasks.sql"),
        include_str!("../../migrations/004_shared.sql"),
        include_str!("../../migrations/005_task_details.sql"),
        include_str!("../../migrations/006_capture.sql"),
        include_str!("../../migrations/007_layout.sql"),
        include_str!("../../migrations/008_search.sql"),
        include_str!("../../migrations/009_schedule.sql"),
        include_str!("../../migrations/010_calendar.sql"),
        include_str!("../../migrations/011_planner.sql"),
        include_str!("../../migrations/012_reminders.sql"),
        include_str!("../../migrations/013_workspace.sql"),
        include_str!("../../migrations/014_projects.sql"),
        include_str!("../../migrations/015_boards.sql"),
        include_str!("../../migrations/016_resources.sql"),
        include_str!("../../migrations/017_m4_core.sql"),
        include_str!("../../migrations/018_learning.sql"),
        include_str!("../../migrations/019_explore.sql"),
        include_str!("../../migrations/020_recommendations.sql"),
    ] {
        legacy.execute_batch(script).unwrap();
    }
    legacy.pragma_update(None, "user_version", 20).unwrap();
    legacy
        .pragma_update(None, "application_id", 0x484F_4D45)
        .unwrap();
    let existing = id();
    let collection = id();
    legacy
        .execute_batch(&format!(
            "INSERT INTO resources (id, kind, title, url, normalized_url, created_at, updated_at)
             VALUES ('{existing}', 'link', 'Existing', 'https://example.com/x', 'https://example.com/x', 1, 1);
             INSERT INTO resource_collections (id, title, created_at, updated_at) VALUES ('{collection}', 'Old', 1, 1);
             INSERT INTO collection_resources (collection_id, resource_id, created_at) VALUES ('{collection}', '{existing}', 1);"
        ))
        .unwrap();
    drop(legacy);
    let db = profile.open().unwrap();
    let details = enrich::details(&db, &existing).unwrap();
    assert_eq!(
        (
            details.estimated_minutes,
            details.resume_position,
            details.revision
        ),
        (None, None, 0)
    );
    assert_eq!(
        collections::require(&db, &collection).unwrap().resource_ids,
        [existing]
    );
}

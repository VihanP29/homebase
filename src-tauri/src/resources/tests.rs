use rusqlite::{params, Connection};

use super::*;
use crate::{
    capture::{
        attachments,
        inbox::{self as captures, NewCapture, Source},
        test_support::{count, id, open, record_activity, NOW},
        Privacy,
    },
    recovery,
};

fn link(url: &str) -> NewResource {
    NewResource {
        id: id(),
        url: Some(url.into()),
        attachment_id: None,
        title: None,
        notes: None,
        content_type: None,
        tags: Vec::new(),
        project_id: None,
    }
}

fn file(attachment: &str) -> NewResource {
    NewResource {
        url: None,
        attachment_id: Some(attachment.into()),
        ..link("https://unused.example")
    }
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

fn capture(
    db: &mut Connection,
    text: Option<&str>,
    url: Option<&str>,
    file: Option<&str>,
) -> String {
    captures::capture(
        db,
        NewCapture {
            id: id(),
            text: text.map(Into::into),
            url: url.map(Into::into),
            attachment_id: file.map(Into::into),
            source: Source::Inbox,
            privacy: Privacy::Standard,
            tags: vec!["Reading".into()],
            convert: None,
        },
        NOW,
    )
    .unwrap()
    .item
    .id
}

fn edit_of(resource: &Resource) -> ResourceEdit {
    ResourceEdit {
        id: resource.id.clone(),
        expected_revision: resource.revision,
        title: resource.title.clone(),
        url: None,
        notes: resource.notes.clone(),
        content_type: resource.content_type,
        tags: resource.tags.iter().map(|t| t.name.clone()).collect(),
    }
}

fn convert(item: &str, operation: &str) -> InboxToResource {
    InboxToResource {
        item_id: item.into(),
        operation_id: operation.into(),
        title: None,
        project_id: None,
    }
}

#[test]
fn urls_are_normalized_hosts_and_types_inferred() {
    let normalized = |value: &str| url::parse(value).unwrap().normalized;
    assert_eq!(
        normalized("HTTPS://Docs.Example.COM:443/Guide?b=2&a=1#install"),
        "https://docs.example.com/Guide?b=2&a=1",
        "scheme and host lowercased, fragment dropped, query kept"
    );
    assert_eq!(
        host("https://example.com:8443/x?y").as_deref(),
        Some("example.com:8443")
    );
    assert_eq!(
        host("http://example.com/?q").as_deref(),
        Some("example.com")
    );
    for (value, expected) in [
        ("https://www.youtube.com/watch?v=abc", ContentType::Video),
        ("https://youtu.be/abc", ContentType::Video),
        ("https://github.com/synthetic/repo", ContentType::Repository),
        ("https://example.com/paper.PDF?download=1", ContentType::Pdf),
        ("https://docs.example.com/start", ContentType::Documentation),
        ("https://example.com/docs/intro", ContentType::Documentation),
        ("https://podcasts.apple.com/show/1", ContentType::Podcast),
        ("https://www.coursera.org/learn/db", ContentType::Course),
        ("https://example.com", ContentType::Website),
        ("https://example.com/blog/post", ContentType::Article),
    ] {
        assert_eq!(infer_link_type(&normalized(value)), expected, "{value}");
    }
    assert_eq!(infer_file_type("application/pdf"), ContentType::Pdf);
    assert_eq!(infer_file_type("image/png"), ContentType::Image);
    assert_eq!(infer_file_type("text/plain"), ContentType::File);
}

#[test]
fn link_creates_are_validated_idempotent_and_deduplicated() {
    let (_temp, _profile, mut db) = open();
    for (bad, field) in [
        ("example.com", "url"),
        ("javascript:alert(1)", "url"),
        ("https://user:pw@example.com", "url"),
        ("file:///etc/hosts", "url"),
    ] {
        assert_eq!(
            create(&mut db, link(bad), NOW).unwrap_err().field,
            Some(field),
            "{bad}"
        );
    }
    let mut both = link("https://example.com");
    both.attachment_id = Some(id());
    assert_eq!(
        create(&mut db, both, NOW).unwrap_err().field,
        Some("attachmentId")
    );
    let neither = NewResource {
        url: None,
        ..link("https://example.com")
    };
    assert_eq!(
        create(&mut db, neither, NOW).unwrap_err().field,
        Some("url")
    );
    let long = NewResource {
        title: Some("t".repeat(301)),
        ..link("https://example.com")
    };
    assert_eq!(create(&mut db, long, NOW).unwrap_err().field, Some("title"));
    let wordy = NewResource {
        notes: Some("n".repeat(20_001)),
        ..link("https://example.com")
    };
    assert_eq!(
        create(&mut db, wordy, NOW).unwrap_err().field,
        Some("notes")
    );
    let bad_id = NewResource {
        id: "nope".into(),
        ..link("https://example.com")
    };
    assert_eq!(create(&mut db, bad_id, NOW).unwrap_err().field, Some("id"));

    let first = link("  HTTPS://Example.COM/db/internals?part=2#notes ");
    let saved = create(&mut db, first.clone(), NOW).unwrap();
    assert!(saved.created && !saved.duplicate);
    let resource = &saved.resource;
    assert_eq!(resource.kind, Kind::Link);
    assert_eq!(
        resource.url.as_deref(),
        Some("HTTPS://Example.COM/db/internals?part=2#notes")
    );
    assert_eq!(resource.host.as_deref(), Some("example.com"));
    assert_eq!(
        resource.title, "example.com/db/internals",
        "derived title drops the query"
    );
    assert_eq!(resource.content_type, ContentType::Article);
    assert_eq!((resource.revision, resource.favorite), (0, false));
    assert_eq!(resource.reading_status, ReadingStatus::Unread);

    // A retry after a lost reply returns the same row.
    let retry = create(&mut db, first.clone(), NOW + 1).unwrap();
    assert_eq!((retry.created, retry.duplicate), (false, false));
    assert_eq!(retry.resource, saved.resource);
    // The same id with another URL is a conflict.
    let reused = NewResource {
        url: Some("https://other.example".into()),
        ..first
    };
    assert_eq!(
        create(&mut db, reused, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );

    // The same URL under another id returns the existing resource.
    for spelling in [
        "https://example.com/db/internals?part=2",
        "https://EXAMPLE.com:443/db/internals?part=2#other",
    ] {
        let again = create(&mut db, link(spelling), NOW + 2).unwrap();
        assert_eq!(
            (again.created, again.duplicate),
            (false, true),
            "{spelling}"
        );
        assert_eq!(again.resource.id, saved.resource.id);
    }
    // Path case and query are meaningful.
    for distinct in [
        "https://example.com/db/internals?part=3",
        "https://example.com/DB/internals?part=2",
        "http://example.com/db/internals?part=2",
    ] {
        assert!(
            create(&mut db, link(distinct), NOW).unwrap().created,
            "{distinct}"
        );
    }
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 4);

    let titled = NewResource {
        title: Some("  Database internals  ".into()),
        notes: Some("Chapter 3".into()),
        content_type: Some(ContentType::Book),
        tags: vec!["Databases".into(), "databases".into(), "Reading".into()],
        ..link("https://books.example/db")
    };
    let titled = create(&mut db, titled, NOW).unwrap().resource;
    assert_eq!(titled.title, "Database internals");
    assert_eq!(titled.content_type, ContentType::Book);
    let names: Vec<_> = titled.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        ["Databases", "Reading"],
        "tags deduplicated case-insensitively"
    );
    let found = crate::search::search(
        &db,
        &serde_json::from_value(serde_json::json!({ "query": "Chapter" })).unwrap(),
    )
    .unwrap();
    assert_eq!(found.len(), 1, "resources are searchable by notes");
}

#[test]
fn file_resources_reuse_managed_attachments_and_deduplicate_content() {
    let (_temp, _profile, mut db) = open();
    let (paper, copy, photo) = (id(), id(), id());
    attachments::store(
        &mut db,
        &paper,
        "Consensus paper.pdf",
        b"%PDF-1.7 synthetic",
        NOW,
    )
    .unwrap();
    attachments::store(&mut db, &copy, "copy.pdf", b"%PDF-1.7 synthetic", NOW).unwrap();
    attachments::store(
        &mut db,
        &photo,
        "diagram.png",
        b"\x89PNG\r\n\x1a\nsynthetic",
        NOW,
    )
    .unwrap();

    let missing = create(&mut db, file(&id()), NOW).unwrap_err();
    assert_eq!(missing.field, Some("attachmentId"));
    let saved = create(&mut db, file(&paper), NOW).unwrap();
    assert!(saved.created);
    let resource = &saved.resource;
    assert_eq!(
        (resource.kind, resource.content_type),
        (Kind::File, ContentType::Pdf)
    );
    assert_eq!(resource.title, "Consensus paper.pdf");
    assert_eq!(
        (resource.url.as_deref(), resource.host.as_deref()),
        (None, None)
    );
    assert_eq!(resource.attachment.as_ref().unwrap().id, paper);

    // The same file, or another upload with identical bytes, is a duplicate.
    for attachment in [&paper, &copy] {
        let again = create(&mut db, file(attachment), NOW).unwrap();
        assert_eq!((again.created, again.duplicate), (false, true));
        assert_eq!(again.resource.id, resource.id);
    }
    let image = create(&mut db, file(&photo), NOW).unwrap().resource;
    assert_eq!(image.content_type, ContentType::Image);

    // Files stay readable and are kept by orphan cleanup while referenced.
    assert_eq!(
        attachments::read(&db, &paper).unwrap().1,
        b"%PDF-1.7 synthetic"
    );
    let report =
        attachments::cleanup_orphans(&mut db, NOW + 10 * attachments::ORPHAN_SAFETY_MS, 0).unwrap();
    assert_eq!(
        report.removed_rows, 1,
        "only the unused duplicate upload is removed"
    );
    assert!(attachments::read(&db, &paper).is_ok() && attachments::read(&db, &photo).is_ok());
    // The schema keeps a referenced attachment row.
    assert!(db
        .execute("DELETE FROM attachments WHERE id = ?1", [&paper])
        .is_err());
}

#[test]
fn edits_check_revisions_and_keep_urls_unique() {
    let (_temp, _profile, mut db) = open();
    let resource = create(&mut db, link("https://example.com/a"), NOW)
        .unwrap()
        .resource;
    let other = create(&mut db, link("https://example.com/b"), NOW)
        .unwrap()
        .resource;

    let stale = ResourceEdit {
        expected_revision: 7,
        ..edit_of(&resource)
    };
    assert_eq!(
        edit(&mut db, stale, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    let (same, changed) = edit(&mut db, edit_of(&resource), NOW).unwrap();
    assert!(
        !changed && same.revision == 0,
        "a no-op edit keeps the revision"
    );

    let change = ResourceEdit {
        title: "  Storage engines ".into(),
        notes: "Read section 2".into(),
        content_type: ContentType::Documentation,
        tags: vec!["Databases".into()],
        url: Some("https://example.com/a2#top".into()),
        ..edit_of(&resource)
    };
    let (edited, changed) = edit(&mut db, change, NOW + 5).unwrap();
    assert!(changed);
    assert_eq!(edited.title, "Storage engines");
    assert_eq!(edited.url.as_deref(), Some("https://example.com/a2#top"));
    assert_eq!((edited.revision, edited.updated_at), (1, NOW + 5));
    assert_eq!(edited.tags[0].name, "Databases");
    // The old URL is free again; the new one is taken.
    assert!(
        create(&mut db, link("https://example.com/a"), NOW)
            .unwrap()
            .created
    );
    assert!(
        create(&mut db, link("https://example.com/a2"), NOW)
            .unwrap()
            .duplicate
    );

    let clash = ResourceEdit {
        url: Some("https://EXAMPLE.com/b".into()),
        ..edit_of(&edited)
    };
    let error = edit(&mut db, clash, NOW).unwrap_err();
    assert_eq!(
        (error.code, error.field),
        (ErrorCode::Conflict, Some("url"))
    );
    let blank = ResourceEdit {
        title: " ".into(),
        ..edit_of(&edited)
    };
    assert_eq!(edit(&mut db, blank, NOW).unwrap_err().field, Some("title"));
    let bad = ResourceEdit {
        url: Some("ftp://example.com".into()),
        ..edit_of(&edited)
    };
    assert_eq!(edit(&mut db, bad, NOW).unwrap_err().field, Some("url"));
    let untag = ResourceEdit {
        tags: Vec::new(),
        ..edit_of(&edited)
    };
    let (untagged, changed) = edit(&mut db, untag, NOW).unwrap();
    assert!(changed && untagged.tags.is_empty() && untagged.revision == 2);
    assert_eq!(
        get(&db, &other.id).unwrap().unwrap(),
        other,
        "other rows untouched"
    );

    let attachment = id();
    attachments::store(&mut db, &attachment, "a.txt", b"synthetic", NOW).unwrap();
    let stored = create(&mut db, file(&attachment), NOW).unwrap().resource;
    let file_url = ResourceEdit {
        url: Some("https://example.com/c".into()),
        ..edit_of(&stored)
    };
    assert_eq!(edit(&mut db, file_url, NOW).unwrap_err().field, Some("url"));
    assert_eq!(require(&db, &id()).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn flags_opening_and_user_marked_broken_links() {
    let (_temp, _profile, mut db) = open();
    let resource = create(&mut db, link("https://example.com/video"), NOW)
        .unwrap()
        .resource;
    let flags = |resource: &Resource| ResourceFlags {
        id: resource.id.clone(),
        expected_revision: resource.revision,
        favorite: None,
        reading_status: None,
        link_broken: None,
    };
    assert_eq!(
        set_flags(&mut db, flags(&resource), NOW).unwrap_err().field,
        Some("request")
    );
    let (starred, changed) = set_flags(
        &mut db,
        ResourceFlags {
            favorite: Some(true),
            reading_status: Some(ReadingStatus::InProgress),
            ..flags(&resource)
        },
        NOW + 1,
    )
    .unwrap();
    assert!(changed && starred.favorite && starred.revision == 1);
    assert_eq!(starred.reading_status, ReadingStatus::InProgress);
    let (same, changed) = set_flags(
        &mut db,
        ResourceFlags {
            favorite: Some(true),
            ..flags(&starred)
        },
        NOW,
    )
    .unwrap();
    assert!(!changed && same.revision == 1);
    assert_eq!(
        set_flags(
            &mut db,
            ResourceFlags {
                favorite: Some(false),
                ..flags(&resource)
            },
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let (broken, _) = set_flags(
        &mut db,
        ResourceFlags {
            link_broken: Some(true),
            ..flags(&starred)
        },
        NOW + 2,
    )
    .unwrap();
    assert_eq!(broken.link_broken_at, Some(NOW + 2));
    let (still, changed) = set_flags(
        &mut db,
        ResourceFlags {
            link_broken: Some(true),
            ..flags(&broken)
        },
        NOW + 3,
    )
    .unwrap();
    assert!(
        !changed && still.link_broken_at == Some(NOW + 2),
        "first mark is kept"
    );
    // Fixing the URL clears the mark.
    let fixed = ResourceEdit {
        url: Some("https://example.com/video-2".into()),
        ..edit_of(&still)
    };
    let (fixed, _) = edit(&mut db, fixed, NOW + 4).unwrap();
    assert_eq!(fixed.link_broken_at, None);

    let opened = record_opened(&mut db, &fixed.id, NOW + 9).unwrap();
    assert_eq!(
        (opened.last_opened_at, opened.revision),
        (Some(NOW + 9), fixed.revision)
    );
    assert_eq!(
        record_opened(&mut db, &id(), NOW).unwrap_err().code,
        ErrorCode::NotFound
    );

    let attachment = id();
    attachments::store(&mut db, &attachment, "a.txt", b"synthetic", NOW).unwrap();
    let stored = create(&mut db, file(&attachment), NOW).unwrap().resource;
    assert_eq!(
        set_flags(
            &mut db,
            ResourceFlags {
                link_broken: Some(true),
                ..flags(&stored)
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("linkBroken")
    );
}

#[test]
fn archive_and_restore_keep_links_and_leave_search() {
    let (_temp, _profile, mut db) = open();
    let siamux = project(&db, "Siamux");
    let new = NewResource {
        title: Some("Lease recovery notes".into()),
        project_id: Some(siamux.clone()),
        ..link("https://example.com/lease")
    };
    let created = create(&mut db, new, NOW).unwrap();
    assert!(created.linked);
    let resource = created.resource;
    let found = |db: &Connection| {
        crate::search::search(
            db,
            &serde_json::from_value(serde_json::json!({ "query": "lease recovery" })).unwrap(),
        )
        .unwrap()
        .len()
    };
    assert_eq!(found(&db), 1);
    let archive = |resource: &Resource, archived| ResourceArchive {
        id: resource.id.clone(),
        expected_revision: resource.revision,
        archived,
    };
    assert_eq!(
        set_archived(
            &mut db,
            ResourceArchive {
                expected_revision: 4,
                ..archive(&resource, true)
            },
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let (archived, changed) = set_archived(&mut db, archive(&resource, true), NOW + 1).unwrap();
    assert!(changed && archived.archived_at == Some(NOW + 1));
    assert_eq!(
        archived.project_ids,
        std::slice::from_ref(&siamux),
        "links are kept"
    );
    assert_eq!(found(&db), 0, "archived resources leave search");
    assert!(list_by_project(&db, &siamux).unwrap().is_empty());
    assert!(
        !set_archived(&mut db, archive(&archived, true), NOW)
            .unwrap()
            .1
    );
    assert_eq!(
        edit(&mut db, edit_of(&archived), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );

    // An archived duplicate is returned unlinked, so the caller offers restore.
    let other = project(&db, "Reading");
    let again = NewResource {
        project_id: Some(other.clone()),
        ..link("https://example.com/lease")
    };
    let again = create(&mut db, again, NOW).unwrap();
    assert!(again.duplicate && !again.linked && again.resource.archived_at.is_some());
    let link_archived = ProjectLink {
        resource_id: archived.id.clone(),
        project_id: other.clone(),
    };
    assert_eq!(
        link_project(&mut db, link_archived.clone(), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let (restored, changed) = set_archived(&mut db, archive(&archived, false), NOW + 2).unwrap();
    assert!(changed && restored.archived_at.is_none() && restored.revision == 2);
    assert_eq!(found(&db), 1);
    assert!(link_project(&mut db, link_archived, NOW).unwrap().1);
    crate::search::verify(&db).unwrap();
}

#[test]
fn project_links_are_idempotent_and_validated() {
    let (_temp, _profile, mut db) = open();
    let (siamux, reading) = (project(&db, "Siamux"), project(&db, "Reading"));
    let resource = create(&mut db, link("https://example.com/raft"), NOW)
        .unwrap()
        .resource;
    let link_to = |project: &str| ProjectLink {
        resource_id: resource.id.clone(),
        project_id: project.into(),
    };

    let (linked, added) = link_project(&mut db, link_to(&siamux), NOW).unwrap();
    assert!(added);
    assert_eq!(linked.project_ids, std::slice::from_ref(&siamux));
    assert_eq!(
        linked.revision, resource.revision,
        "links do not bump the revision"
    );
    assert!(
        !link_project(&mut db, link_to(&siamux), NOW).unwrap().1,
        "idempotent"
    );
    link_project(&mut db, link_to(&reading), NOW + 1).unwrap();
    // One resource in two projects without duplication.
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 1);
    assert_eq!(list_by_project(&db, &siamux).unwrap()[0].id, resource.id);
    assert_eq!(list_by_project(&db, &reading).unwrap().len(), 1);
    assert_eq!(
        get(&db, &resource.id).unwrap().unwrap().project_ids,
        [siamux.clone(), reading.clone()]
    );

    // Linking during create, also for a duplicate URL.
    let duplicate = NewResource {
        project_id: Some(reading.clone()),
        ..link("https://example.com/raft#x")
    };
    let duplicate = create(&mut db, duplicate, NOW).unwrap();
    assert!(duplicate.duplicate && !duplicate.linked, "already linked");
    let fresh = NewResource {
        project_id: Some(reading.clone()),
        ..link("https://example.com/paxos")
    };
    assert!(create(&mut db, fresh, NOW).unwrap().linked);
    assert_eq!(list_by_project(&db, &reading).unwrap().len(), 2);

    assert_eq!(
        link_project(&mut db, link_to(&id()), NOW)
            .unwrap_err()
            .field,
        Some("projectId")
    );
    assert_eq!(
        link_project(&mut db, link_to("bad"), NOW)
            .unwrap_err()
            .field,
        Some("projectId")
    );
    let unknown = ProjectLink {
        resource_id: id(),
        project_id: siamux.clone(),
    };
    assert_eq!(
        link_project(&mut db, unknown, NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
    let to_unknown = NewResource {
        project_id: Some(id()),
        ..link("https://example.com/new")
    };
    assert_eq!(
        create(&mut db, to_unknown, NOW).unwrap_err().field,
        Some("projectId")
    );
    assert_eq!(
        count(&db, "SELECT count(*) FROM resources"),
        2,
        "refused create left nothing"
    );

    let (unlinked, removed) = unlink_project(&mut db, link_to(&siamux)).unwrap();
    assert!(removed && unlinked.project_ids == [reading.clone()]);
    assert!(
        !unlink_project(&mut db, link_to(&siamux)).unwrap().1,
        "idempotent"
    );

    // Archived projects cannot gain links; the library lists them as archived.
    db.execute(
        "UPDATE projects SET archived_at = ?1 WHERE id = ?2",
        params![NOW, siamux],
    )
    .unwrap();
    assert_eq!(
        link_project(&mut db, link_to(&siamux), NOW)
            .unwrap_err()
            .field,
        Some("projectId")
    );
    let library = library(&db).unwrap();
    assert_eq!(library.resources.len(), 2);
    let names: Vec<_> = library
        .projects
        .iter()
        .map(|p| (p.name.as_str(), p.archived))
        .collect();
    assert_eq!(names, [("Reading", false), ("Siamux", true)]);
    // Deleting a project removes its links, never the resource.
    db.execute("DELETE FROM projects WHERE id = ?1", [&reading])
        .unwrap();
    assert!(get(&db, &resource.id)
        .unwrap()
        .unwrap()
        .project_ids
        .is_empty());
}

#[test]
fn inbox_url_and_file_captures_convert_once_into_resources() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let siamux = project(&db, "Siamux");
    let item = capture(
        &mut db,
        Some("Database internals talk\nWatch before Friday"),
        Some("https://www.youtube.com/watch?v=abc#t=1"),
        None,
    );
    let operation = id();
    let request = InboxToResource {
        project_id: Some(siamux.clone()),
        ..convert(&item, &operation)
    };
    let converted = convert_inbox_item(&mut db, request.clone(), NOW + 1).unwrap();
    assert!(converted.created && converted.created_resource);
    let resource = converted.resource.clone().unwrap();
    assert_eq!(resource.title, "Database internals talk");
    assert_eq!(
        resource.notes,
        "Database internals talk\nWatch before Friday"
    );
    assert_eq!(resource.content_type, ContentType::Video);
    assert_eq!(resource.tags[0].name, "Reading", "capture tags carry over");
    assert_eq!(resource.project_ids, [siamux]);
    assert_eq!(
        resource.source_inbox_item_id.as_deref(),
        Some(item.as_str())
    );
    let kept = captures::get(&db, &item).unwrap().unwrap();
    assert_eq!(kept.state, crate::capture::State::Converted);
    assert_eq!(
        kept.text.as_deref(),
        Some("Database internals talk\nWatch before Friday"),
        "raw capture kept"
    );
    assert_eq!(
        inbox::for_item(&db, &item).unwrap(),
        Some(resource.id.clone())
    );
    let listed = library(&db).unwrap().inbox_conversions;
    assert_eq!(listed[0].item_id, item);
    assert_eq!(listed[0].resource_id.as_deref(), Some(resource.id.as_str()));
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'inbox.converted'"
        ),
        1
    );

    // A retry returns the same resource; another operation is refused.
    let retry = convert_inbox_item(&mut db, request, NOW + 2).unwrap();
    assert!(!retry.created && retry.resource_id == converted.resource_id);
    assert_eq!(
        convert_inbox_item(&mut db, convert(&item, &id()), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let other = capture(&mut db, None, Some("https://example.com/other"), None);
    assert_eq!(
        convert_inbox_item(&mut db, convert(&other, &operation), NOW)
            .unwrap_err()
            .field,
        Some("operationId")
    );
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 1);

    // A capture of a URL already in the Library converts into that resource.
    let again = capture(
        &mut db,
        None,
        Some("https://WWW.youtube.com/watch?v=abc"),
        None,
    );
    let duplicate = convert_inbox_item(&mut db, convert(&again, &id()), NOW).unwrap();
    assert!(duplicate.created && !duplicate.created_resource);
    assert_eq!(duplicate.resource_id, converted.resource_id);
    assert_eq!(count(&db, "SELECT count(*) FROM resources"), 1);

    // File captures become file resources; private text stays on the capture.
    let attachment = id();
    attachments::store(
        &mut db,
        &attachment,
        "slides.pdf",
        b"%PDF-1.4 synthetic",
        NOW,
    )
    .unwrap();
    let private = captures::capture(
        &mut db,
        NewCapture {
            id: id(),
            text: Some("Secret context".into()),
            url: None,
            attachment_id: Some(attachment.clone()),
            source: Source::Drop,
            privacy: Privacy::Private,
            tags: Vec::new(),
            convert: None,
        },
        NOW,
    )
    .unwrap()
    .item
    .id;
    let from_file = convert_inbox_item(&mut db, convert(&private, &id()), NOW).unwrap();
    let file_resource = from_file.resource.unwrap();
    assert_eq!(
        (file_resource.kind, file_resource.content_type),
        (Kind::File, ContentType::Pdf)
    );
    assert_eq!(
        (file_resource.title.as_str(), file_resource.notes.as_str()),
        ("slides.pdf", "")
    );

    // Plain text, task-converted and archived captures are refused.
    let text = capture(&mut db, Some("Just a thought"), None, None);
    assert_eq!(
        convert_inbox_item(&mut db, convert(&text, &id()), NOW)
            .unwrap_err()
            .field,
        Some("itemId")
    );
    let tasked = capture(&mut db, None, Some("https://example.com/task"), None);
    crate::capture::convert::convert(
        &mut db,
        serde_json::from_value(serde_json::json!({
            "target": "task", "items": [{ "itemId": tasked, "operationId": id() }]
        }))
        .unwrap(),
        NOW,
    )
    .unwrap();
    assert_eq!(
        convert_inbox_item(&mut db, convert(&tasked, &id()), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert_eq!(
        convert_inbox_item(&mut db, convert(&id(), &id()), NOW)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        convert_inbox_item(&mut db, convert("bad", &id()), NOW)
            .unwrap_err()
            .field,
        Some("itemId")
    );
}

#[test]
fn backups_include_resource_files_and_restore_them() {
    let (_temp, profile, mut db) = open();
    let attachment = id();
    attachments::store(
        &mut db,
        &attachment,
        "notes.pdf",
        b"%PDF-1.4 synthetic library file",
        NOW,
    )
    .unwrap();
    let resource = create(&mut db, file(&attachment), NOW).unwrap().resource;
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    assert_eq!((backup.attachments, backup.missing_attachments), (1, 0));

    let path = attachments::root(&db).unwrap().join(&attachment);
    std::fs::remove_file(&path).unwrap();
    let archive = ResourceArchive {
        id: resource.id.clone(),
        expected_revision: 0,
        archived: true,
    };
    set_archived(&mut db, archive, NOW).unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();

    let db = profile.open().unwrap();
    let restored = require(&db, &resource.id).unwrap();
    assert_eq!(restored.archived_at, None);
    assert_eq!(
        attachments::read(&db, &attachment).unwrap().1,
        b"%PDF-1.4 synthetic library file"
    );
}

#[test]
fn schema_validates_and_a_v15_profile_upgrades_with_defaults() {
    let (_temp, _profile, db) = open();
    validate_schema(&db).unwrap();
    // Database CHECKs back the Rust rules.
    let bad_type = db.execute(
        "INSERT INTO resources (id, kind, title, url, normalized_url, content_type, created_at, updated_at)
         VALUES (?1, 'link', 'x', 'https://a.b/', 'https://a.b/', 'gif', 1, 1)",
        [id()],
    );
    assert!(bad_type.is_err());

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
    ] {
        legacy.execute_batch(script).unwrap();
    }
    legacy.pragma_update(None, "user_version", 15).unwrap();
    legacy
        .pragma_update(None, "application_id", 0x484F_4D45)
        .unwrap();
    let existing = id();
    legacy
        .execute(
            "INSERT INTO resources (id, kind, title, url, normalized_url, created_at, updated_at)
             VALUES (?1, 'link', 'Existing', 'https://example.com/x', 'https://example.com/x', 1, 1)",
            [&existing],
        )
        .unwrap();
    drop(legacy);
    let db = profile.open().unwrap();
    let upgraded = require(&db, &existing).unwrap();
    assert_eq!(upgraded.title, "Existing");
    assert_eq!(
        (upgraded.content_type, upgraded.favorite),
        (ContentType::Website, false)
    );
    assert_eq!(upgraded.reading_status, ReadingStatus::Unread);
}

fn keys(value: &serde_json::Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn wire_shapes_match_the_shared_fixture() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/resources.json")).unwrap();
    let new: NewResource = serde_json::from_value(fixtures["newResource"].clone()).unwrap();
    assert_eq!(new.content_type, Some(ContentType::Article));
    for patch in fixtures["invalidNewResources"].as_array().unwrap() {
        let mut request = fixtures["newResource"].clone();
        for (key, value) in patch.as_object().unwrap() {
            request[key] = value.clone();
        }
        assert!(
            serde_json::from_value::<NewResource>(request).is_err(),
            "{patch}"
        );
    }

    let (_temp, _profile, mut db) = open();
    let siamux = project(&db, "Siamux");
    let new = NewResource {
        id: id(),
        project_id: Some(siamux),
        tags: vec!["Databases".into()],
        ..new
    };
    let created = create(&mut db, new, NOW).unwrap();
    let value = serde_json::to_value(&created).unwrap();
    assert_eq!(keys(&value), ["created", "duplicate", "linked", "resource"]);
    assert_eq!(keys(&value["resource"]), keys(&fixtures["resource"]));
    assert_eq!(value["resource"]["contentType"], "article");
    assert_eq!(value["resource"]["readingStatus"], "unread");

    let attachment = id();
    attachments::store(
        &mut db,
        &attachment,
        "consensus.pdf",
        b"%PDF-1.4 synthetic",
        NOW,
    )
    .unwrap();
    let item = capture(&mut db, None, None, Some(&attachment));
    let converted = convert_inbox_item(&mut db, convert(&item, &id()), NOW).unwrap();
    let value = serde_json::to_value(&converted).unwrap();
    assert_eq!(
        keys(&value),
        [
            "convertedAt",
            "created",
            "createdResource",
            "itemId",
            "operationId",
            "resource",
            "resourceId"
        ]
    );
    assert_eq!(keys(&value["resource"]), keys(&fixtures["fileResource"]));
    assert_eq!(
        keys(&value["resource"]["attachment"]),
        keys(&fixtures["fileResource"]["attachment"])
    );
    let library = serde_json::to_value(library(&db).unwrap()).unwrap();
    assert_eq!(
        keys(&library),
        ["inboxConversions", "projects", "resources", "tags"]
    );
    assert_eq!(
        keys(&library["projects"][0]),
        keys(&fixtures["projectOption"])
    );
    assert_eq!(
        keys(&library["inboxConversions"][0]),
        keys(&fixtures["convertedItem"])
    );
}

#[test]
fn saving_and_finishing_a_resource_reach_the_timeline_once() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let first = link("https://example.com/talk");
    let saved = create(&mut db, first.clone(), NOW).unwrap();
    // A retried create and a duplicate save record nothing more.
    create(&mut db, first, NOW + 1).unwrap();
    create(&mut db, link("https://EXAMPLE.com/talk"), NOW + 2).unwrap();
    let events = |db: &Connection, kind: &str| {
        count(
            db,
            &format!("SELECT count(*) FROM activity_events WHERE event_type = '{kind}'"),
        )
    };
    assert_eq!(events(&db, "resource.saved"), 1);
    let done = |revision: i64, status: ReadingStatus| ResourceFlags {
        id: saved.resource.id.clone(),
        expected_revision: revision,
        favorite: None,
        reading_status: Some(status),
        link_broken: None,
    };
    let (marked, _) = set_flags(
        &mut db,
        done(saved.resource.revision, ReadingStatus::Done),
        NOW + 3,
    )
    .unwrap();
    // Marking it done again is a no-op; only the change to done counts.
    set_flags(&mut db, done(marked.revision, ReadingStatus::Done), NOW + 4).unwrap();
    assert_eq!(events(&db, "resource.consumed"), 1);
}

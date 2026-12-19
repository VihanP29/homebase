//! Journal rules (synthetic data, isolated temporary profiles).

use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::{
    capture::{
        attachments,
        test_support::{count, id, open, record_activity, NOW},
    },
    recovery, ErrorCode,
};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nsynthetic journal image";
/// Distinctive synthetic text that must never leave the Journal.
const SECRET_TITLE: &str = "Zephyr lantern thoughts";
const SECRET_BODY: &str = "Quixotic marmalade confession about the quarter";

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn add(db: &mut Connection, extra: Value) -> Entry {
    let mut base = json!({ "id": id(), "localDate": "2026-12-15" });
    if let (Value::Object(base), Value::Object(extra)) = (&mut base, extra) {
        base.extend(extra);
    }
    create(db, req(base), NOW).unwrap().entry
}

fn edit_of(entry: &Entry) -> Value {
    json!({
        "id": entry.id, "expectedRevision": entry.revision, "localDate": entry.local_date,
        "entryType": entry.entry_type, "title": entry.title, "body": entry.body,
        "mood": entry.mood, "energy": entry.energy, "privacy": entry.privacy,
        "allowRediscovery": entry.allow_rediscovery,
        "tags": entry.tags.iter().map(|tag| &tag.name).collect::<Vec<_>>(),
        "attachmentIds": entry.attachments.iter().map(|a| &a.id).collect::<Vec<_>>(),
        "links": entry.links.iter()
            .map(|l| json!({ "targetType": l.target_type, "targetId": l.target_id }))
            .collect::<Vec<_>>(),
    })
}

fn edited(entry: &Entry, changes: Value) -> EntryEdit {
    let mut value = edit_of(entry);
    if let (Value::Object(value), Value::Object(changes)) = (&mut value, changes) {
        value.extend(changes);
    }
    req(value)
}

fn field<T: std::fmt::Debug>(result: Result<T>) -> Option<&'static str> {
    result.unwrap_err().field
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    result.unwrap_err().code
}

fn task(db: &Connection, title: &str) -> String {
    let (area, list, task) = (id(), id(), id());
    db.execute(
        "INSERT INTO areas (id, name, created_at, updated_at) VALUES (?1, ?2, 1, 1)",
        params![area, format!("Area {area}")],
    )
    .unwrap();
    db.execute(
        "INSERT INTO task_lists (id, area_id, name, created_at, updated_at) VALUES (?1, ?2, 'List', 1, 1)",
        params![list, area],
    )
    .unwrap();
    db.execute(
        "INSERT INTO tasks (id, list_id, title, created_at, updated_at) VALUES (?1, ?2, ?3, 1, 1)",
        params![task, list, title],
    )
    .unwrap();
    task
}

fn goal(db: &Connection, title: &str) -> String {
    let goal = id();
    db.execute(
        "INSERT INTO goals (id, title, created_at, updated_at) VALUES (?1, ?2, 1, 1)",
        params![goal, title],
    )
    .unwrap();
    goal
}

fn topic(db: &Connection, title: &str) -> String {
    let topic = id();
    db.execute(
        "INSERT INTO learning_topics (id, title, created_at, updated_at) VALUES (?1, ?2, 1, 1)",
        params![topic, title],
    )
    .unwrap();
    topic
}

fn event(db: &Connection, title: &str) -> String {
    let event = id();
    db.execute(
        "INSERT INTO calendar_events (id, title, all_day, time_zone, start_date, end_date, created_at, updated_at)
         VALUES (?1, ?2, 1, 'UTC', '2026-12-15', '2026-12-16', 1, 1)",
        params![event, title],
    )
    .unwrap();
    event
}

fn link(kind: &str, target: &str) -> Value {
    json!({ "targetType": kind, "targetId": target })
}

#[test]
fn entries_default_private_and_keep_every_field() {
    let (_temp, _profile, mut db) = open();
    let entry = add(&mut db, json!({}));
    assert_eq!(entry.privacy, Privacy::Private);
    assert!(!entry.allow_rediscovery);
    assert_eq!(entry.entry_type, EntryType::Daily);
    assert_eq!(
        (entry.title.clone(), entry.body.clone()),
        (None, String::new())
    );
    assert_eq!(entry.revision, 0);

    let full = add(
        &mut db,
        json!({
            "entryType": "reflection", "title": "  Reflections on the quarter  ",
            "body": "# Heading\nFeeling good about progress.", "mood": 4, "energy": 5,
            "privacy": "standard", "allowRediscovery": true, "tags": ["Work", "work", "Calm"],
        }),
    );
    assert_eq!(full.title.as_deref(), Some("Reflections on the quarter"));
    assert_eq!((full.mood, full.energy), (Some(4), Some(5)));
    assert_eq!(full.privacy, Privacy::Standard);
    assert!(full.allow_rediscovery);
    let names: Vec<_> = full.tags.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, ["Calm", "Work"]);
}

#[test]
fn create_is_idempotent_and_validates_each_field() {
    let (_temp, _profile, mut db) = open();
    let new: NewEntry = req(json!({ "id": id(), "localDate": "2026-12-15", "body": "a" }));
    let first = create(&mut db, new.clone(), NOW).unwrap();
    assert!(first.created);
    let again = create(&mut db, new.clone(), NOW + 5).unwrap();
    assert!(!again.created);
    assert_eq!(again.entry, first.entry);
    let other = NewEntry {
        local_date: "2026-12-16".into(),
        ..new
    };
    assert_eq!(code(create(&mut db, other, NOW)), ErrorCode::Conflict);
    assert_eq!(count(&db, "SELECT count(*) FROM journal_entries"), 1);

    let attempt = |value: Value| -> NewEntry {
        let mut base = json!({ "id": id(), "localDate": "2026-12-15" });
        if let (Value::Object(base), Value::Object(extra)) = (&mut base, value) {
            base.extend(extra);
        }
        req(base)
    };
    for (patch, expected) in [
        (json!({ "id": "not-a-uuid" }), "id"),
        (json!({ "localDate": "2026-02-30" }), "localDate"),
        (json!({ "localDate": "15/12/2026" }), "localDate"),
        (json!({ "title": "x".repeat(201) }), "title"),
        (json!({ "body": "x".repeat(MAX_BODY_CHARS + 1) }), "body"),
        (json!({ "mood": 0 }), "mood"),
        (json!({ "energy": 6 }), "energy"),
        (json!({ "tags": ["a,b"] }), "tags"),
        (json!({ "attachmentIds": [id()] }), "attachmentIds"),
        (json!({ "links": [link("task", &id())] }), "links"),
        (json!({ "links": [link("goal", "nope")] }), "links"),
    ] {
        assert_eq!(
            field(create(&mut db, attempt(patch.clone()), NOW)),
            Some(expected),
            "{patch}"
        );
    }
    // Unknown fields and values never decode.
    for bad in [
        json!({ "id": id(), "localDate": "2026-12-15", "extra": 1 }),
        json!({ "id": id(), "localDate": "2026-12-15", "entryType": "dream" }),
        json!({ "id": id(), "localDate": "2026-12-15", "privacy": "public" }),
        json!({ "id": id(), "localDate": "2026-12-15", "links": [{ "targetType": "note", "targetId": id() }] }),
    ] {
        assert!(serde_json::from_value::<NewEntry>(bad).is_err());
    }
    assert_eq!(count(&db, "SELECT count(*) FROM journal_entries"), 1);
}

#[test]
fn edits_check_revisions_and_archived_entries_are_read_only() {
    let (_temp, _profile, mut db) = open();
    let entry = add(&mut db, json!({ "body": "first" }));
    let (same, changed) = edit(&mut db, edited(&entry, json!({})), NOW + 1).unwrap();
    assert!(!changed);
    assert_eq!(same.revision, 0);

    let (next, changed) = edit(
        &mut db,
        edited(
            &entry,
            json!({ "body": "second", "mood": 2, "localDate": "2026-12-14" }),
        ),
        NOW + 2,
    )
    .unwrap();
    assert!(changed);
    assert_eq!((next.revision, next.updated_at), (1, NOW + 2));
    assert_eq!((next.body.as_str(), next.mood), ("second", Some(2)));
    assert_eq!(next.local_date, "2026-12-14");
    // A stale revision is a conflict and changes nothing.
    assert_eq!(
        code(edit(
            &mut db,
            edited(&entry, json!({ "body": "stale" })),
            NOW + 3
        )),
        ErrorCode::Conflict
    );
    assert_eq!(
        field(edit(&mut db, edited(&next, json!({ "energy": 9 })), NOW)),
        Some("energy")
    );

    let archive = |entry: &Entry, archived: bool| ArchiveChange {
        id: entry.id.clone(),
        expected_revision: entry.revision,
        archived,
    };
    let (archived, changed) = set_archived(&mut db, archive(&next, true), NOW + 4).unwrap();
    assert!(changed);
    assert_eq!(archived.archived_at, Some(NOW + 4));
    assert_eq!(
        code(edit(
            &mut db,
            edited(&archived, json!({ "body": "no" })),
            NOW + 5
        )),
        ErrorCode::Conflict
    );
    let (unchanged, changed) = set_archived(&mut db, archive(&archived, true), NOW + 5).unwrap();
    assert!(!changed);
    let (restored, _) = set_archived(&mut db, archive(&unchanged, false), NOW + 6).unwrap();
    assert_eq!(restored.archived_at, None);
    assert_eq!(restored.body, "second");
    assert_eq!(
        code(edit(&mut db, edited(&restored, json!({ "id": id() })), NOW)),
        ErrorCode::NotFound
    );
}

#[test]
fn tags_attachments_and_links_are_replaced_in_one_transaction() {
    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "mountain.png", PNG, NOW).unwrap();
    let file = id();
    attachments::store(&mut db, &file, "plan.txt", b"synthetic plan", NOW).unwrap();
    let task_id = task(&db, "Finish the remaining CRUD");
    let goal_id = goal(&db, "Ship Homebase");
    let topic_id = topic(&db, "Vector databases");
    let event_id = event(&db, "Quarter review");
    let entry = add(
        &mut db,
        json!({
            "tags": ["Quarter"], "attachmentIds": [image, file],
            "links": [link("task", &task_id), link("goal", &goal_id), link("calendar_event", &event_id)],
        }),
    );
    assert_eq!(entry.attachments.len(), 2);
    assert_eq!(entry.attachments[0].name, "mountain.png");
    let titles: Vec<_> = entry.links.iter().map(|l| l.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Finish the remaining CRUD",
            "Ship Homebase",
            "Quarter review"
        ]
    );
    assert_eq!(entry.links[2].context.as_deref(), Some("2026-12-15"));
    let kept_link_id = entry.links[1].id.clone();

    // Reorder, drop and add in one edit; kept links keep their id.
    let (next, changed) = edit(
        &mut db,
        edited(
            &entry,
            json!({
                "tags": ["Quarter", "Learning"], "attachmentIds": [file],
                "links": [link("goal", &goal_id), link("learning_topic", &topic_id)],
            }),
        ),
        NOW + 1,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(next.revision, 1);
    assert_eq!(next.attachments.len(), 1);
    assert_eq!(next.links[0].id, kept_link_id);
    assert_eq!(next.links[1].target_type, links::TargetType::LearningTopic);
    assert_eq!(next.tags.len(), 2);
    // Duplicates are refused with their field.
    assert_eq!(
        field(edit(
            &mut db,
            edited(&next, json!({ "attachmentIds": [file, file] })),
            NOW
        )),
        Some("attachmentIds")
    );
    assert_eq!(
        field(edit(
            &mut db,
            edited(
                &next,
                json!({ "links": [link("goal", &goal_id), link("goal", &goal_id)] })
            ),
            NOW
        )),
        Some("links")
    );
    // A failed edit leaves the earlier state.
    assert_eq!(require(&db, &next.id).unwrap(), next);

    // An archived target cannot be newly linked, but an existing link stays.
    db.execute("UPDATE goals SET archived_at = 5 WHERE id = ?1", [&goal_id])
        .unwrap();
    let archived_topic = topic(&db, "Old topic");
    db.execute(
        "UPDATE learning_topics SET archived_at = 5 WHERE id = ?1",
        [&archived_topic],
    )
    .unwrap();
    let current = require(&db, &next.id).unwrap();
    assert!(current.links[0].archived);
    let mut with_archived = edit_of(&current);
    with_archived["links"]
        .as_array_mut()
        .unwrap()
        .push(link("learning_topic", &archived_topic));
    assert_eq!(field(edit(&mut db, req(with_archived), NOW)), Some("links"));
    let (kept, _) = edit(
        &mut db,
        edited(&current, json!({ "body": "kept" })),
        NOW + 2,
    )
    .unwrap();
    assert_eq!(kept.links.len(), 2);

    // A permanently deleted target removes only the link.
    db.execute("DELETE FROM learning_topics WHERE id = ?1", [&topic_id])
        .unwrap();
    assert_eq!(require(&db, &kept.id).unwrap().links.len(), 1);

    // Link picker: unarchived targets by title.
    let targets = link_targets(&db, &req(json!({ "query": "crud" }))).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].target_id, task_id);
    let goals = link_targets(&db, &req(json!({ "targetType": "goal" }))).unwrap();
    assert!(goals.is_empty(), "archived goals are not offered");
    let wildcard = link_targets(&db, &req(json!({ "query": "%" }))).unwrap();
    assert!(wildcard.is_empty(), "LIKE wildcards are escaped");
}

#[test]
fn permanent_delete_needs_confirmation_and_removes_references_only() {
    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "photo.png", PNG, NOW).unwrap();
    let task_id = task(&db, "Linked task");
    let entry = add(
        &mut db,
        json!({ "tags": ["Kept tag"], "attachmentIds": [image], "links": [link("task", &task_id)] }),
    );
    let review = id();
    db.execute(
        "INSERT INTO weekly_reviews (id, week_start, timezone, journal_entry_id, started_at, updated_at)
         VALUES (?1, '2026-12-14', 'UTC', ?2, 1, 1)",
        params![review, entry.id],
    )
    .unwrap();
    let request = |confirmed: bool, revision: i64| DeleteRequest {
        id: entry.id.clone(),
        expected_revision: revision,
        confirmed,
    };
    assert_eq!(field(delete(&mut db, request(false, 0))), Some("confirmed"));
    assert_eq!(code(delete(&mut db, request(true, 7))), ErrorCode::Conflict);
    assert!(delete(&mut db, request(true, 0)).unwrap().deleted);
    assert_eq!(code(delete(&mut db, request(true, 0))), ErrorCode::NotFound);
    for table in [
        "journal_entries",
        "journal_entry_tags",
        "journal_entry_attachments",
        "journal_entry_links",
    ] {
        assert_eq!(
            count(&db, &format!("SELECT count(*) FROM {table}")),
            0,
            "{table}"
        );
    }
    // The task, the tag, the review and the stored file are kept.
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);
    assert_eq!(
        count(&db, "SELECT count(*) FROM tags WHERE name = 'Kept tag'"),
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM weekly_reviews WHERE journal_entry_id IS NULL"
        ),
        1
    );
    assert!(attachments::read(&db, &image).is_ok());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM search_documents WHERE entity_type = 'journal_entry'"
        ),
        0
    );
}

#[test]
fn journal_attachments_survive_orphan_cleanup() {
    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "kept.png", PNG, NOW).unwrap();
    add(&mut db, json!({ "attachmentIds": [image] }));
    // Until cleanup lists `journal_entry_attachments` as an owner, the RESTRICT
    // key aborts the cleanup transaction before any file is removed; once it
    // does, the attachment is simply skipped. Either way it survives.
    let _ = attachments::cleanup_orphans(&mut db, NOW + 10 * attachments::ORPHAN_SAFETY_MS, 0);
    assert_eq!(attachments::read(&db, &image).unwrap().1, PNG);
}

#[test]
fn journal_text_never_leaves_the_journal() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let private = add(
        &mut db,
        json!({ "title": SECRET_TITLE, "body": SECRET_BODY, "tags": ["Secretive tag"] }),
    );
    let standard = add(
        &mut db,
        json!({ "title": "Visible standard title", "body": SECRET_BODY, "privacy": "standard" }),
    );
    edit(
        &mut db,
        edited(&private, json!({ "body": format!("{SECRET_BODY} again") })),
        NOW + 1,
    )
    .unwrap();

    // Global search: a private entry by date only; never any body.
    let documents: Vec<(String, String, String)> = {
        let mut statement = db
            .prepare(
                "SELECT entity_id, title, body FROM search_documents WHERE entity_type = 'journal_entry'
                 ORDER BY title",
            )
            .unwrap();
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    };
    assert_eq!(documents.len(), 2);
    let all = format!("{documents:?}");
    for secret in [SECRET_TITLE, SECRET_BODY, "Quixotic", "Secretive"] {
        assert!(!all.contains(secret), "{secret} in search");
    }
    assert!(documents
        .iter()
        .any(|(entry, title, _)| entry == &private.id && title == "Journal entry · 2026-12-15"));
    assert!(documents
        .iter()
        .any(|(entry, title, _)| entry == &standard.id && title == "Visible standard title"));
    assert!(documents.iter().all(|(_, _, body)| body.is_empty()));
    let found = crate::search::search(&db, &req(json!({ "query": "Quixotic" }))).unwrap();
    assert!(found.is_empty());

    // Activity: one textless event per entry, no metadata.
    let events: Vec<(String, String, String)> = {
        let mut statement = db
            .prepare("SELECT event_type, entity_type, metadata_json FROM activity_events")
            .unwrap();
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    };
    assert_eq!(events.len(), 2);
    for (kind, entity, metadata) in &events {
        assert_eq!(
            (kind.as_str(), entity.as_str(), metadata.as_str()),
            ("journal.entry_created", "journal_entry", "{}")
        );
    }

    // The widget payload is counts and dates only.
    let payload = serde_json::to_string(
        &status(
            &db,
            &StatusQuery {
                date: "2026-12-15".into(),
            },
        )
        .unwrap(),
    )
    .unwrap();
    for secret in [SECRET_TITLE, SECRET_BODY, "Visible standard", "Secretive"] {
        assert!(!payload.contains(secret), "{secret} in widget payload");
    }
    let value: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(value["todayCount"], 2);
    assert_eq!(
        value
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        ["date", "lastEntryDate", "todayCount", "totalCount"]
    );

    // A day summary names a journal entry only generically.
    let summary = day_activity(
        &db,
        &req(json!({ "date": "2027-01-15", "timeZone": "UTC" })),
    )
    .unwrap();
    let text = serde_json::to_string(&summary).unwrap();
    assert!(!text.contains(SECRET_TITLE) && !text.contains("Quixotic"));
}

#[test]
fn month_lists_days_and_in_page_search_matches_title_body_and_tags() {
    let (_temp, _profile, mut db) = open();
    let a = add(
        &mut db,
        json!({ "localDate": "2026-12-15", "title": "Reflections on the quarter",
        "body": "Feeling good about progress on Homebase this week." }),
    );
    let b = add(
        &mut db,
        json!({ "localDate": "2026-12-15", "body": "## Weekend\n- Walked by the river" }),
    );
    let c = add(
        &mut db,
        json!({ "localDate": "2026-12-08", "tags": ["Goals"], "body": "Goals for December" }),
    );
    let other = add(
        &mut db,
        json!({ "localDate": "2026-11-30", "body": "November" }),
    );
    set_archived(
        &mut db,
        ArchiveChange {
            id: c.id.clone(),
            expected_revision: 0,
            archived: true,
        },
        NOW,
    )
    .unwrap();

    let december = month(&db, &req(json!({ "month": "2026-12" }))).unwrap();
    assert_eq!(december.entries.len(), 2);
    assert_eq!(
        december.days,
        vec![DayCount {
            date: "2026-12-15".into(),
            count: 2
        }]
    );
    let weekend = december
        .entries
        .iter()
        .find(|entry| entry.id == b.id)
        .unwrap();
    assert_eq!(weekend.excerpt, "Weekend Walked by the river");
    let with_archived = month(
        &db,
        &req(json!({ "month": "2026-12", "includeArchived": true })),
    )
    .unwrap();
    assert_eq!(with_archived.entries.len(), 3);
    assert_eq!(with_archived.days.len(), 2);
    assert_eq!(with_archived.tags.len(), 1);
    assert!(
        month(&db, &req(json!({ "month": "2026-11" })))
            .unwrap()
            .entries[0]
            .id
            == other.id
    );
    for bad in ["2026-13", "2026-1", "12-2026", "2026-12-01"] {
        assert_eq!(
            field(month(
                &db,
                &MonthQuery {
                    month: bad.into(),
                    include_archived: false
                }
            )),
            Some("month")
        );
    }

    let hits = search(&db, &req(json!({ "query": "PROGRESS" }))).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].entry.id, a.id);
    assert_eq!(hits[0].matched, vec![MatchField::Body]);
    assert!(hits[0].snippet.contains("progress on Homebase"));
    let by_title = search(&db, &req(json!({ "query": "quarter" }))).unwrap();
    assert_eq!(by_title[0].matched, vec![MatchField::Title]);
    assert!(search(&db, &req(json!({ "query": "goals" })))
        .unwrap()
        .is_empty());
    let archived = search(
        &db,
        &req(json!({ "query": "goals", "includeArchived": true })),
    )
    .unwrap();
    assert_eq!(
        archived[0].matched,
        vec![MatchField::Body, MatchField::Tags]
    );
    assert_eq!(
        search(&db, &req(json!({ "query": "river" }))).unwrap()[0]
            .entry
            .id,
        b.id
    );
    assert_eq!(
        field(search(&db, &req(json!({ "query": "  " })))),
        Some("query")
    );
}

#[test]
fn day_activity_resolves_titles_and_respects_hidden_and_private() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let task_id = task(&db, "Draft the report");
    let gone = id();
    let note = id();
    db.execute(
        "INSERT INTO notes (id, title, body, privacy, created_at, updated_at) VALUES (?1, 'Diary', 'x', 'private', 1, 1)",
        [&note],
    )
    .unwrap();
    // 2026-12-15 09:30 in New York is 14:30 UTC.
    let day = 1_797_345_000_000_i64; // 2026-12-15T14:30:00Z
    for (kind, entity, entity_id, at, hidden) in [
        ("task.completed", "task", task_id.as_str(), day, None),
        ("task.completed", "task", gone.as_str(), day + 60_000, None),
        (
            "inbox.converted",
            "inbox_item",
            gone.as_str(),
            day + 120_000,
            None,
        ),
        ("note.created", "note", note.as_str(), day + 180_000, None),
        (
            "task.reopened",
            "task",
            task_id.as_str(),
            day + 240_000,
            Some(1_i64),
        ),
        // The next local day in New York.
        (
            "task.completed",
            "task",
            task_id.as_str(),
            day + 15 * 3_600_000,
            None,
        ),
    ] {
        db.execute(
            "INSERT INTO activity_events (id, event_type, occurred_at, entity_type, entity_id, hidden_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id(), kind, at, entity, entity_id, hidden],
        )
        .unwrap();
    }
    let summary = day_activity(
        &db,
        &req(json!({ "date": "2026-12-15", "timeZone": "America/New_York" })),
    )
    .unwrap();
    let texts: Vec<_> = summary
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "Completed task: Draft the report",
            "Completed task: Deleted item",
            "Sorted an Inbox capture",
            "Activity",
        ]
    );
    assert_eq!(summary.lines[0].time, "09:30");
    assert!(summary
        .markdown
        .starts_with("### Activity on 2026-12-15\n- 09:30 Completed task"));
    assert!(!summary.markdown.contains("Diary"));
    let empty = day_activity(
        &db,
        &req(json!({ "date": "2026-12-10", "timeZone": "UTC" })),
    )
    .unwrap();
    assert!(empty.lines.is_empty() && empty.markdown.is_empty());
    assert_eq!(
        field(day_activity(
            &db,
            &req(json!({ "date": "2026-12-15", "timeZone": "Mars/Base" }))
        )),
        Some("timeZone")
    );
    assert_eq!(
        field(day_activity(
            &db,
            &req(json!({ "date": "2026-12-32", "timeZone": "UTC" }))
        )),
        Some("date")
    );
}

#[test]
fn templates_are_created_edited_and_deleted_with_checks() {
    let (_temp, _profile, mut db) = open();
    assert!(list_templates(&db).unwrap().is_empty());
    let new: NewTemplate = req(
        json!({ "id": id(), "name": " Evening ", "entryType": "reflection",
        "body": "## What went well?\n\n## What did I learn?" }),
    );
    let (template, created) = create_template(&mut db, new.clone(), NOW).unwrap();
    assert!(created);
    assert_eq!(template.name, "Evening");
    assert!(!create_template(&mut db, new.clone(), NOW).unwrap().1);
    assert_eq!(
        code(create_template(
            &mut db,
            NewTemplate {
                name: "Other".into(),
                ..new
            },
            NOW
        )),
        ErrorCode::Conflict
    );
    assert_eq!(
        field(create_template(
            &mut db,
            req(json!({ "id": id(), "name": "  " })),
            NOW
        )),
        Some("name")
    );
    assert_eq!(
        field(create_template(
            &mut db,
            req(json!({ "id": id(), "name": "Long", "body": "x".repeat(20_001) })),
            NOW
        )),
        Some("body")
    );
    let edit: TemplateEdit = req(
        json!({ "id": template.id, "expectedRevision": 0, "name": "Evening review",
        "entryType": "daily", "body": template.body }),
    );
    let (edited, changed) = edit_template(&mut db, edit.clone(), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!((edited.revision, edited.entry_type), (1, EntryType::Daily));
    assert_eq!(
        code(edit_template(&mut db, edit, NOW + 2)),
        ErrorCode::Conflict
    );
    let remove = |confirmed: bool, revision: i64| TemplateDelete {
        id: template.id.clone(),
        expected_revision: revision,
        confirmed,
    };
    assert_eq!(
        field(delete_template(&mut db, remove(false, 1))),
        Some("confirmed")
    );
    assert_eq!(
        code(delete_template(&mut db, remove(true, 0))),
        ErrorCode::Conflict
    );
    assert!(delete_template(&mut db, remove(true, 1)).unwrap());
    assert!(list_templates(&db).unwrap().is_empty());
    // Templates are never indexed.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM search_documents WHERE title LIKE '%Evening%'"
        ),
        0
    );
}

#[test]
fn backups_cover_journal_tables_and_files() {
    let (_temp, profile, mut db) = open();
    validate_schema(&db).unwrap();
    let image = id();
    attachments::store(&mut db, &image, "memory.png", PNG, NOW).unwrap();
    let goal_id = goal(&db, "Backed-up goal");
    let entry = add(
        &mut db,
        json!({ "title": "Backed up", "body": "Survives restore", "tags": ["Kept"],
            "attachmentIds": [image], "links": [link("goal", &goal_id)], "mood": 3 }),
    );
    let (template, _) = create_template(
        &mut db,
        req(json!({ "id": id(), "name": "Morning", "body": "Today I…" })),
        NOW,
    )
    .unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    assert_eq!((backup.attachments, backup.missing_attachments), (1, 0));

    // Lose everything after the backup, then restore.
    delete(
        &mut db,
        DeleteRequest {
            id: entry.id.clone(),
            expected_revision: 0,
            confirmed: true,
        },
    )
    .unwrap();
    delete_template(
        &mut db,
        TemplateDelete {
            id: template.id.clone(),
            expected_revision: 0,
            confirmed: true,
        },
    )
    .unwrap();
    std::fs::remove_file(attachments::root(&db).unwrap().join(&image)).unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();

    let db = profile.open().unwrap();
    assert_eq!(require(&db, &entry.id).unwrap(), entry);
    assert_eq!(list_templates(&db).unwrap(), vec![template]);
    assert_eq!(attachments::read(&db, &image).unwrap().1, PNG);
}

#[test]
fn schema_checks_back_the_rust_rules() {
    let (_temp, _profile, mut db) = open();
    validate_schema(&db).unwrap();
    let entry = add(&mut db, json!({}));
    let goal_id = goal(&db, "Goal");
    // A link must set exactly the column of its type.
    let mismatched = db.execute(
        "INSERT INTO journal_entry_links (id, entry_id, target_type, target_id, goal_id, position, created_at)
         VALUES (?1, ?2, 'task', ?3, ?3, 0, 1)",
        params![id(), entry.id, goal_id],
    );
    assert!(mismatched.is_err());
    let bad_template = db.execute(
        "INSERT INTO journal_templates (id, name, created_at, updated_at) VALUES (?1, ' ', 1, 1)",
        [id()],
    );
    assert!(bad_template.is_err());
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn wire_shapes_match_the_shared_fixture() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/journal.json")).unwrap();
    let new: NewEntry = req(fixtures["newEntry"].clone());
    assert_eq!(new.entry_type, EntryType::Reflection);
    for patch in fixtures["invalidNewEntries"].as_array().unwrap() {
        let mut request = fixtures["newEntry"].clone();
        for (key, value) in patch.as_object().unwrap() {
            request[key] = value.clone();
        }
        assert!(
            serde_json::from_value::<NewEntry>(request).is_err(),
            "{patch}"
        );
    }

    let (_temp, _profile, mut db) = open();
    let image = id();
    attachments::store(&mut db, &image, "mountain.png", PNG, NOW).unwrap();
    let goal_id = goal(&db, "Goal");
    let created = create(
        &mut db,
        NewEntry {
            attachment_ids: vec![image],
            links: vec![req(link("goal", &goal_id))],
            ..new
        },
        NOW,
    )
    .unwrap();
    let value = serde_json::to_value(&created).unwrap();
    assert_eq!(keys(&value), ["created", "entry"]);
    assert_eq!(keys(&value["entry"]), keys(&fixtures["entry"]));
    assert_eq!(
        keys(&value["entry"]["links"][0]),
        keys(&fixtures["entry"]["links"][0])
    );
    assert_eq!(
        keys(&value["entry"]["attachments"][0]),
        keys(&fixtures["entry"]["attachments"][0])
    );

    let month =
        serde_json::to_value(month(&db, &req(json!({ "month": "2026-12" }))).unwrap()).unwrap();
    assert_eq!(keys(&month), keys(&fixtures["month"]));
    assert_eq!(
        keys(&month["entries"][0]),
        keys(&fixtures["month"]["entries"][0])
    );
    assert_eq!(keys(&month["days"][0]), keys(&fixtures["month"]["days"][0]));
    let status =
        serde_json::to_value(status(&db, &req(json!({ "date": "2026-12-15" }))).unwrap()).unwrap();
    assert_eq!(keys(&status), keys(&fixtures["status"]));
    let hits =
        serde_json::to_value(search(&db, &req(json!({ "query": "quarter" }))).unwrap()).unwrap();
    assert_eq!(keys(&hits[0]), keys(&fixtures["searchHit"]));
    let (template, _) =
        create_template(&mut db, req(fixtures["newTemplate"].clone()), NOW).unwrap();
    assert_eq!(
        keys(&serde_json::to_value(template).unwrap()),
        keys(&fixtures["template"])
    );
    let targets = serde_json::to_value(link_targets(&db, &req(json!({}))).unwrap()).unwrap();
    assert_eq!(keys(&targets[0]), keys(&fixtures["linkTarget"]));
    let summary = serde_json::to_value(
        day_activity(
            &db,
            &req(json!({ "date": "2026-12-15", "timeZone": "UTC" })),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(keys(&summary), keys(&fixtures["dayActivity"]));
    assert_eq!(
        keys(&fixtures["dayActivity"]["lines"][0]),
        ["eventType", "occurredAt", "text", "time"]
    );
}

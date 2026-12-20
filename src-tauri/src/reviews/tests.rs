//! Weekly Reset rules (synthetic data, isolated temporary profiles).
//!
//! `NOW` is Friday 2027-01-15 08:00 UTC, so this week is 2027-01-11 – 01-17.

use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::{
    capture::test_support::{count, id, open, record_activity, NOW},
    recovery,
};

const ZONE: &str = "UTC";
const WEEK: &str = "2027-01-11";
const DAY: i64 = 86_400_000;
const LIST: &str = crate::tasks::DEFAULT_LIST_ID;
const SECRET: &str = "zanzibar-private-feelings";

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn begin(db: &mut Connection) -> Review {
    start(db, req(json!({ "id": id(), "timeZone": ZONE })), NOW)
        .unwrap()
        .review
}

fn query(review: &Review) -> ReviewQuery {
    req(json!({ "id": review.id, "timeZone": ZONE }))
}

fn change(db: &mut Connection, review: &Review, patch: Value) -> Result<(Review, bool)> {
    let mut value = json!({ "id": review.id, "expectedRevision": review.revision });
    if let (Value::Object(value), Value::Object(patch)) = (&mut value, patch) {
        value.extend(patch);
    }
    edit(db, req(value), NOW)
}

fn finish(db: &mut Connection, review: &Review, include_reflection: bool) -> Review {
    complete(
        db,
        req(
            json!({ "id": review.id, "expectedRevision": review.revision,
                    "includeReflection": include_reflection }),
        ),
        NOW,
    )
    .unwrap()
    .0
}

fn task(db: &Connection, title: &str, extra: &str, values: &str) -> String {
    let task = id();
    db.execute(
        &format!(
            "INSERT INTO tasks (id, list_id, title, notes, created_at, updated_at{extra})
             VALUES (?1, ?2, ?3, 'private task note', ?4, ?4{values})"
        ),
        params![task, LIST, title, NOW - 30 * DAY],
    )
    .unwrap();
    task
}

fn project(db: &Connection, name: &str) -> String {
    let (board, project) = (id(), id());
    db.execute(
        "INSERT INTO boards (id, title, kind, created_at, updated_at) VALUES (?1, ?2, 'project', 1, 1)",
        params![board, name],
    )
    .unwrap();
    db.execute(
        "INSERT INTO projects (id, name, board_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![project, name, board, NOW - 60 * DAY],
    )
    .unwrap();
    project
}

fn topic(db: &Connection, title: &str, state: &str) -> String {
    let topic = id();
    db.execute(
        "INSERT INTO learning_topics (id, title, state, created_at, updated_at) VALUES (?1, ?2, ?3, 1, 1)",
        params![topic, title, state],
    )
    .unwrap();
    topic
}

fn journal(db: &Connection, date: &str, privacy: &str) -> String {
    let entry = id();
    db.execute(
        "INSERT INTO journal_entries (id, local_date, title, body, privacy, created_at, updated_at)
         VALUES (?1, ?2, 'Hard week', ?3, ?4, 1, 1)",
        params![entry, date, SECRET, privacy],
    )
    .unwrap();
    entry
}

/// A week with something in every section.
struct Fixture {
    done: String,
    unfinished: String,
    overdue: String,
    project: String,
    topic: String,
    capture: String,
    private_capture: String,
    explore: String,
}

fn fixture(db: &Connection) -> Fixture {
    let project = project(db, "Siamux reliability");
    let done = task(
        db,
        "Ship retry logic",
        ", status, completed_at, project_id",
        ", 'completed', ?4 + 0, NULL",
    );
    db.execute(
        "UPDATE tasks SET completed_at = ?2, project_id = ?3 WHERE id = ?1",
        params![done, NOW - DAY, project],
    )
    .unwrap();
    let unfinished = task(db, "Write design doc", ", planned_date", ", '2027-01-13'");
    let overdue = task(db, "Pay library fine", ", due_date", ", '2027-01-10'");
    task(db, "Finish MHG", ", due_date", ", '2027-01-18'");
    db.execute(
        "INSERT INTO milestones (id, project_id, title, status, completed_at, created_at, updated_at)
         VALUES (?1, ?2, 'Retry layer shipped', 'done', ?3, 1, 1)",
        params![id(), project, NOW - 2 * DAY],
    )
    .unwrap();
    let topic = topic(db, "Database storage internals", "exploring");
    db.execute(
        "INSERT INTO learning_sessions (id, topic_id, started_at, ended_at, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'secret session note', 1, 1)",
        params![id(), topic, NOW - DAY - 90 * 60_000, NOW - DAY],
    )
    .unwrap();
    let capture = id();
    let private_capture = id();
    for (item, text, privacy) in [
        (&capture, "Look into vector databases", "standard"),
        (&private_capture, SECRET, "private"),
    ] {
        db.execute(
            "INSERT INTO inbox_items (id, raw_text, source, captured_at, privacy, updated_at)
             VALUES (?1, ?2, 'inbox', ?3, ?4, ?3)",
            params![item, text, NOW - 20 * DAY, privacy],
        )
        .unwrap();
    }
    let explore = id();
    db.execute(
        "INSERT INTO explore_items (id, title, category, created_at, updated_at)
         VALUES (?1, 'Somi Cafe', 'restaurant', ?2, ?2)",
        params![explore, NOW - DAY],
    )
    .unwrap();
    db.execute(
        "INSERT INTO reminders (id, title, note, local_date, local_time, time_zone, fire_at, state,
             due_at, created_at, updated_at)
         VALUES (?1, 'Call the dentist', 'secret reminder note', '2027-01-16', '09:00', 'UTC', ?2,
             'scheduled', ?2, 1, 1)",
        params![id(), NOW + DAY],
    )
    .unwrap();
    journal(db, "2027-01-12", "private");
    journal(db, "2027-01-14", "standard");
    journal(db, "2027-01-20", "private");
    Fixture {
        done,
        unfinished,
        overdue,
        project,
        topic,
        capture,
        private_capture,
        explore,
    }
}

#[test]
fn start_resumes_one_review_per_week_in_the_users_zone() {
    let (_temp, _profile, mut db) = open();
    let review_id = id();
    let first = start(
        &mut db,
        req(json!({ "id": review_id, "timeZone": ZONE })),
        NOW,
    )
    .unwrap();
    assert!(first.created);
    assert_eq!(first.review.week_start, WEEK);
    assert_eq!(first.review.week_end, "2027-01-17");
    assert_eq!(first.review.state, ReviewState::Draft);
    assert!(first.review.skipped_sections.is_empty());

    // A retry and a second client both resume the same week's review.
    for client in [review_id.clone(), id()] {
        let again = start(&mut db, req(json!({ "id": client, "timeZone": ZONE })), NOW).unwrap();
        assert!(!again.created);
        assert_eq!(again.review.id, review_id);
    }
    assert_eq!(count(&db, "SELECT count(*) FROM weekly_reviews"), 1);
    // The schema itself refuses a second row for the week.
    assert!(db
        .execute(
            "INSERT INTO weekly_reviews (id, week_start, timezone, started_at, updated_at)
             VALUES (?1, ?2, 'UTC', 1, 1)",
            params![id(), WEEK],
        )
        .is_err());

    // Friday 08:00 UTC is already Saturday in Kiritimati (+14): same week.
    // Monday 2027-01-18 03:00 UTC is still Sunday in Los Angeles.
    let la = start(
        &mut db,
        req(json!({ "id": id(), "timeZone": "America/Los_Angeles" })),
        NOW + 2 * DAY + 19 * 3_600_000,
    )
    .unwrap();
    assert_eq!(la.review.id, review_id);

    // A missed earlier week can be reviewed; the same id cannot be reused.
    let earlier = start(
        &mut db,
        req(json!({ "id": id(), "timeZone": ZONE, "weekStart": "2027-01-04" })),
        NOW,
    )
    .unwrap();
    assert!(earlier.created);
    let reused = start(
        &mut db,
        req(json!({ "id": review_id, "timeZone": ZONE, "weekStart": "2026-12-28" })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(
        (reused.code, reused.field),
        (ErrorCode::Conflict, Some("id"))
    );

    for (week, field) in [
        ("2027-01-12", "weekStart"),
        ("2027-01-18", "weekStart"),
        ("2025-01-06", "weekStart"),
        ("2027-1-04", "weekStart"),
    ] {
        let error = start(
            &mut db,
            req(json!({ "id": id(), "timeZone": ZONE, "weekStart": week })),
            NOW,
        )
        .unwrap_err();
        assert_eq!(error.field, Some(field), "{week}");
    }
    let zone = start(
        &mut db,
        req(json!({ "id": id(), "timeZone": "Mars/Base" })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(zone.field, Some("timeZone"));
    let bad = start(&mut db, req(json!({ "id": "x", "timeZone": ZONE })), NOW).unwrap_err();
    assert_eq!(bad.field, Some("id"));
}

#[test]
fn live_sections_gather_every_module_without_private_text() {
    let (_temp, _profile, mut db) = open();
    let fx = fixture(&db);
    let review = begin(&mut db);
    let view = view(&db, &query(&review), NOW).unwrap();
    let week = &view.week;
    assert_eq!(week.reference_date, "2027-01-15");
    assert_eq!(
        week.stats,
        Stats {
            tasks_completed: 1,
            projects_worked_on: 1,
            milestones_reached: 1,
            learning_sessions: 1,
            learning_minutes: 90,
            journal_entries: 2,
        }
    );
    let duties = week.responsibilities.as_ref().unwrap();
    assert_eq!(duties.completed.items[0].id, fx.done);
    assert_eq!(
        duties.completed.items[0].project_name.as_deref(),
        Some("Siamux reliability")
    );
    assert_eq!(duties.unfinished.items[0].id, fx.unfinished);
    assert_eq!(duties.overdue.items[0].id, fx.overdue);
    assert_eq!(duties.upcoming.items[0].title, "Finish MHG");
    assert_eq!(duties.areas_needing_attention[0].overdue, 1);

    let projects = week.projects.as_ref().unwrap();
    assert_eq!(projects.milestones_reached[0].title, "Retry layer shipped");
    assert_eq!(projects.worked_on[0].id, fx.project);
    assert_eq!(projects.worked_on[0].tasks_completed, 1);
    assert!(projects.inactive.is_empty());

    let learning = week.learning.as_ref().unwrap();
    assert_eq!(learning.sessions.items[0].minutes, 90);
    assert_eq!(learning.topics_explored[0].id, fx.topic);
    assert_eq!(learning.topics_to_continue[0].id, fx.topic);

    let personal = week.personal.as_ref().unwrap();
    assert_eq!(personal.saved_explore.items[0].id, fx.explore);
    assert_eq!(personal.reminders.items[0].title, "Call the dentist");
    assert_eq!(personal.shopping.as_ref().unwrap().total, 0);

    let inbox = week.inbox.as_ref().unwrap();
    assert_eq!(inbox.open.total, 2);
    assert!(inbox.open.items.iter().all(|item| item.forgotten));
    let private = inbox
        .open
        .items
        .iter()
        .find(|item| item.id == fx.private_capture)
        .unwrap();
    assert_eq!(private.title, "Private capture");
    assert!(inbox.open.items.iter().any(|item| item.id == fx.capture));

    let finances = week.finances.as_ref().unwrap();
    assert!(finances.available && finances.budgets.is_empty() && finances.spending.is_empty());
    assert_eq!(finances.bills.as_ref().unwrap().total, 0);
    assert!(week
        .suggested_highlights
        .iter()
        .any(|highlight| highlight.key.starts_with("milestone:")));

    let kinds: Vec<_> = view
        .candidates
        .iter()
        .map(|c| (c.target_type, c.title.as_str()))
        .collect();
    assert!(kinds.contains(&(TargetType::Task, "Pay library fine")));
    assert!(kinds.contains(&(TargetType::Project, "Siamux reliability")));
    assert!(kinds.contains(&(TargetType::LearningTopic, "Database storage internals")));
    assert!(!kinds.contains(&(TargetType::Task, "Ship retry logic")));
    let text = serde_json::to_string(&view).unwrap();
    for secret in [
        SECRET,
        "secret session note",
        "secret reminder note",
        "private task note",
    ] {
        assert!(!text.contains(secret), "{secret}");
    }
}

#[test]
fn skipped_sections_follow_defaults_and_are_left_out_of_the_snapshot() {
    let (_temp, _profile, mut db) = open();
    fixture(&db);
    let defaults = settings(&db).unwrap();
    let (updated, changed) = update_settings(
        &mut db,
        req(json!({ "expectedRevision": defaults.revision,
                    "defaultSkippedSections": ["finances", "personal", "finances"] })),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(
        updated.default_skipped_sections,
        [Section::Personal, Section::Finances]
    );
    let stale = update_settings(
        &mut db,
        req(json!({ "expectedRevision": defaults.revision, "defaultSkippedSections": [] })),
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);

    let review = begin(&mut db);
    assert_eq!(
        review.skipped_sections,
        [Section::Personal, Section::Finances]
    );
    let (review, _) = change(
        &mut db,
        &review,
        json!({ "skippedSections": ["learning", "inbox", "finances"] }),
    )
    .unwrap();
    let live = view(&db, &query(&review), NOW).unwrap().week;
    assert!(live.learning.is_none() && live.inbox.is_none() && live.finances.is_none());
    assert!(live.personal.is_some() && live.responsibilities.is_some() && live.projects.is_some());
    // Header counts stay; skipped sections add no highlight suggestions.
    assert_eq!(live.stats.learning_sessions, 1);
    assert!(!live
        .suggested_highlights
        .iter()
        .any(|highlight| highlight.key.starts_with("topic:")));

    let done = finish(&mut db, &review, false);
    let snapshot = super::snapshot(&db, &done.id).unwrap().unwrap();
    assert_eq!(
        snapshot.skipped_sections,
        [Section::Learning, Section::Inbox, Section::Finances]
    );
    assert!(snapshot.week.learning.is_none() && snapshot.week.inbox.is_none());
    let raw: String = db
        .query_row("SELECT snapshot_json FROM weekly_reviews", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(!raw.contains("\"inbox\":{"));
    assert!(!raw.contains("Database storage internals"));
    let unknown = serde_json::from_value::<ReviewEdit>(json!({
        "id": done.id, "expectedRevision": done.revision, "skippedSections": ["weather"] }));
    assert!(unknown.is_err());
}

#[test]
fn a_completed_snapshot_never_changes_after_later_edits() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let fx = fixture(&db);
    let review = begin(&mut db);
    let (review, _) = change(
        &mut db,
        &review,
        json!({
            "reflection": SECRET,
            "priorities": [
                { "id": id(), "targetType": "task", "targetId": fx.unfinished, "note": "Monday" },
                { "id": id(), "targetType": "project", "targetId": fx.project },
            ],
            "highlights": [{ "id": id(), "text": "Kept up with gym", "sourceKey": null }],
        }),
    )
    .unwrap();
    let done = finish(&mut db, &review, false);
    assert_eq!(done.state, ReviewState::Completed);
    assert!(!done.reflection_included);
    let frozen = |db: &Connection| -> String {
        db.query_row(
            "SELECT snapshot_json FROM weekly_reviews WHERE id = ?1",
            [&done.id],
            |row| row.get(0),
        )
        .unwrap()
    };
    let before = frozen(&db);
    let view_before = view(&db, &query(&done), NOW).unwrap();
    assert!(
        !before.contains(SECRET),
        "reflection stays out of the snapshot"
    );
    assert!(before.contains("Kept up with gym") && before.contains("Write design doc"));

    // Later changes to tasks and projects, a new completion and a deletion.
    db.execute(
        "UPDATE tasks SET title = 'Renamed doc', updated_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![fx.unfinished, NOW + 1],
    )
    .unwrap();
    db.execute(
        "UPDATE tasks SET status = 'completed', completed_at = ?2 WHERE id = ?1",
        params![fx.overdue, NOW + 2],
    )
    .unwrap();
    db.execute(
        "UPDATE projects SET name = 'Renamed project', updated_at = ?2 WHERE id = ?1",
        params![fx.project, NOW + 3],
    )
    .unwrap();
    db.execute("DELETE FROM tasks WHERE id = ?1", [&fx.done])
        .unwrap();
    assert_eq!(frozen(&db), before);
    let view_after = view(&db, &query(&done), NOW + DAY).unwrap();
    assert_eq!(view_after.week, view_before.week);
    assert_eq!(view_after.snapshot, view_before.snapshot);
    assert!(view_after.candidates.is_empty());
    // Priorities keep their chosen titles; the deleted-target link clears.
    let after = require(&db, &done.id).unwrap();
    assert_eq!(after.priorities[0].title, "Write design doc");
    assert_eq!(after.priorities[1].title, "Siamux reliability");

    // Nothing can rewrite a completed review.
    let refused = change(&mut db, &after, json!({ "reflection": "new" })).unwrap_err();
    assert_eq!(
        (refused.code, refused.field),
        (ErrorCode::Conflict, Some("state"))
    );
    for sql in [
        "UPDATE weekly_reviews SET snapshot_json = '{}'",
        "UPDATE weekly_reviews SET reflection = 'x'",
        "UPDATE weekly_reviews SET skipped_sections = '[\"inbox\"]'",
        "UPDATE weekly_reviews SET state = 'draft', completed_at = NULL, snapshot_json = NULL",
        "UPDATE weekly_review_priorities SET title_snapshot = 'x'",
        "DELETE FROM weekly_review_priorities",
        "UPDATE weekly_review_highlights SET text = 'x'",
    ] {
        assert!(db.execute(sql, []).is_err(), "{sql}");
    }
    assert_eq!(frozen(&db), before);

    // A retried completion changes nothing; one activity event, no text.
    let (again, changed) = complete(
        &mut db,
        req(json!({ "id": done.id, "expectedRevision": review.revision })),
        NOW + 5,
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(again.completed_at, Some(NOW));
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'weekly_reset.completed'
             AND entity_type = 'weekly_review' AND metadata_json = '{}'"
        ),
        1
    );
    // Search finds completed reviews by week only.
    let (title, body): (String, String) = db
        .query_row(
            "SELECT title, body FROM search_documents WHERE entity_type = 'weekly_review'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(title, "Weekly Reset · week of 2027-01-11");
    assert_eq!(body, "");
}

#[test]
fn the_reflection_is_private_unless_included_and_can_go_to_the_journal() {
    let (_temp, _profile, mut db) = open();
    let review = begin(&mut db);
    let empty = save_to_journal(
        &mut db,
        req(json!({ "id": review.id, "expectedRevision": review.revision, "entryId": id() })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(empty.field, Some("reflection"));
    let too_long = change(
        &mut db,
        &review,
        json!({ "reflection": "x".repeat(20_001) }),
    )
    .unwrap_err();
    assert_eq!(too_long.field, Some("reflection"));

    let (review, _) = change(&mut db, &review, json!({ "reflection": SECRET })).unwrap();
    let entry = id();
    let (review, saved) = save_to_journal(
        &mut db,
        req(json!({ "id": review.id, "expectedRevision": review.revision, "entryId": entry })),
        NOW,
    )
    .unwrap();
    assert!(saved);
    assert_eq!(review.journal_entry_id.as_deref(), Some(entry.as_str()));
    let (kind, privacy, body, date): (String, String, String, String) = db
        .query_row(
            "SELECT entry_type, privacy, body, local_date FROM journal_entries WHERE id = ?1",
            [&entry],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        (
            kind.as_str(),
            privacy.as_str(),
            body.as_str(),
            date.as_str()
        ),
        ("weekly", "private", SECRET, "2027-01-15")
    );
    // The private entry is searchable by date only.
    let title: String = db
        .query_row(
            "SELECT title FROM search_documents WHERE entity_id = ?1",
            [&entry],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(title, "Journal entry · 2027-01-15");

    // Updating the linked entry needs its revision; a stale one is refused.
    let (review, _) = change(&mut db, &review, json!({ "reflection": "second thoughts" })).unwrap();
    let stale = save_to_journal(
        &mut db,
        req(
            json!({ "id": review.id, "expectedRevision": review.revision, "entryId": id(),
                    "expectedEntryRevision": 7 }),
        ),
        NOW,
    )
    .unwrap_err();
    assert_eq!(
        (stale.code, stale.field),
        (ErrorCode::Conflict, Some("journalEntry"))
    );
    let (review, _) = save_to_journal(
        &mut db,
        req(
            json!({ "id": review.id, "expectedRevision": review.revision, "entryId": id(),
                    "expectedEntryRevision": review.journal_entry_revision }),
        ),
        NOW,
    )
    .unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM journal_entries"), 1);
    assert_eq!(review.journal_entry_revision, Some(1));

    // Included explicitly, the reflection is kept in the snapshot.
    let done = finish(&mut db, &review, true);
    assert!(done.reflection_included);
    let snapshot = super::snapshot(&db, &done.id).unwrap().unwrap();
    assert_eq!(snapshot.reflection.as_deref(), Some("second thoughts"));
    // History never carries the reflection.
    let history = serde_json::to_string(&history(&db).unwrap()).unwrap();
    assert!(!history.contains("second thoughts"));
    // Deleting the journal entry only clears the link.
    db.execute("DELETE FROM journal_entries WHERE id = ?1", [&entry])
        .unwrap();
    assert_eq!(require(&db, &done.id).unwrap().journal_entry_id, None);
}

#[test]
fn priorities_are_typed_ranked_validated_and_checked_off() {
    let (_temp, _profile, mut db) = open();
    let fx = fixture(&db);
    let goal = id();
    db.execute(
        "INSERT INTO goals (id, title, created_at, updated_at) VALUES (?1, 'Run a 10k', 1, 1)",
        [&goal],
    )
    .unwrap();
    let review = begin(&mut db);
    let first = id();
    let (review, changed) = change(
        &mut db,
        &review,
        json!({ "priorities": [
            { "id": first, "targetType": "task", "targetId": fx.unfinished },
            { "id": id(), "targetType": "learning_topic", "targetId": fx.topic, "note": " deep dive " },
            { "id": id(), "targetType": "goal", "targetId": goal },
        ] }),
    )
    .unwrap();
    assert!(changed);
    let titles: Vec<_> = review
        .priorities
        .iter()
        .map(|p| (p.rank, p.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [
            (0, "Write design doc"),
            (1, "Database storage internals"),
            (2, "Run a 10k")
        ]
    );
    assert_eq!(review.priorities[1].note, "deep dive");

    // Same list again: no change, no revision bump.
    let same: Vec<Value> = review
        .priorities
        .iter()
        .map(|p| json!({ "id": p.id, "targetType": p.target_type, "targetId": p.target_id, "note": p.note }))
        .collect();
    let (unchanged, changed) = change(&mut db, &review, json!({ "priorities": same })).unwrap();
    assert!(!changed);
    assert_eq!(unchanged.revision, review.revision);

    let invalid = [
        (
            json!([{ "id": id(), "targetType": "task", "targetId": fx.done }]),
            "priorityTarget",
        ),
        (
            json!([{ "id": id(), "targetType": "project", "targetId": id() }]),
            "priorityTarget",
        ),
        (
            json!([{ "id": id(), "targetType": "task", "targetId": null }]),
            "priorityTarget",
        ),
        (
            json!([{ "id": "nope", "targetType": "task", "targetId": fx.unfinished }]),
            "priorityId",
        ),
        (
            json!([{ "id": id(), "targetType": "task", "targetId": fx.unfinished, "note": "x".repeat(501) }]),
            "priorityNote",
        ),
        (
            json!([
                { "id": id(), "targetType": "task", "targetId": fx.unfinished },
                { "id": id(), "targetType": "task", "targetId": fx.unfinished },
            ]),
            "priorityTarget",
        ),
        (
            json!((0..11)
                .map(|_| json!({ "id": id(), "targetType": "goal", "targetId": goal }))
                .collect::<Vec<_>>()),
            "priorities",
        ),
    ];
    for (priorities, field) in invalid {
        let error = change(&mut db, &review, json!({ "priorities": priorities })).unwrap_err();
        assert_eq!(error.field, Some(field), "{priorities}");
    }
    for (highlights, field) in [
        (json!([{ "id": id(), "text": "  " }]), "highlightText"),
        (
            json!([{ "id": id(), "text": "x".repeat(201) }]),
            "highlightText",
        ),
        (json!([{ "id": "x", "text": "ok" }]), "highlightId"),
    ] {
        let error = change(&mut db, &review, json!({ "highlights": highlights })).unwrap_err();
        assert_eq!(error.field, Some(field));
    }
    let stale = edit(
        &mut db,
        req(json!({ "id": review.id, "expectedRevision": review.revision + 9, "reflection": "x" })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);

    // Check off, then the task is deleted: the title stays, the link clears.
    let priority = &review.priorities[0];
    let (checked, changed) = set_priority_done(
        &mut db,
        req(json!({ "id": priority.id, "expectedRevision": priority.revision, "done": true })),
        NOW,
    )
    .unwrap();
    assert!(changed && checked.done_at == Some(NOW));
    let stale = set_priority_done(
        &mut db,
        req(json!({ "id": priority.id, "expectedRevision": priority.revision, "done": false })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    db.execute("DELETE FROM tasks WHERE id = ?1", [&fx.unfinished])
        .unwrap();
    let kept = require(&db, &review.id).unwrap();
    assert_eq!(kept.priorities[0].target_id, None);
    assert!(kept.priorities[0].target_missing);
    assert_eq!(kept.priorities[0].title, "Write design doc");
    // The kept priority (no target) can stay in the list on the next save.
    let list: Vec<Value> = kept
        .priorities
        .iter()
        .map(|p| json!({ "id": p.id, "targetType": p.target_type, "targetId": p.target_id }))
        .collect();
    let (saved, _) = change(&mut db, &kept, json!({ "priorities": list })).unwrap();
    assert_eq!(saved.priorities[0].done_at, Some(NOW));

    // After completion, priorities can still be checked off.
    let done = finish(&mut db, &saved, false);
    let goal_priority = done
        .priorities
        .iter()
        .find(|p| p.target_type == TargetType::Goal)
        .unwrap();
    let (ticked, _) = set_priority_done(
        &mut db,
        req(json!({ "id": goal_priority.id, "expectedRevision": goal_priority.revision, "done": true })),
        NOW,
    )
    .unwrap();
    assert!(ticked.done_at.is_some());
    db.execute("UPDATE goals SET state = 'achieved' WHERE id = ?1", [&goal])
        .unwrap();
    let objectives = objectives(&db, &req(json!({ "timeZone": ZONE })), NOW).unwrap();
    assert_eq!(objectives.review_id.as_deref(), Some(done.id.as_str()));
    assert_eq!(objectives.this_week_state, Some(ReviewState::Completed));
    assert!(objectives.priorities.iter().any(|p| p.target_done));
}

#[test]
fn actions_reschedule_and_archive_through_their_modules() {
    let (_temp, _profile, mut db) = open();
    let fx = fixture(&db);
    let review = begin(&mut db);
    let task = crate::tasks::get(&db, &fx.overdue).unwrap().unwrap();
    let request = |revision: i64, date: Option<&str>| -> RescheduleTask {
        req(
            json!({ "reviewId": review.id, "taskId": fx.overdue, "expectedRevision": revision,
                    "plannedDate": date }),
        )
    };
    assert!(reschedule_task(&mut db, request(task.revision, Some("2027-01-19")), NOW).unwrap());
    let moved = crate::tasks::get(&db, &fx.overdue).unwrap().unwrap();
    assert_eq!(moved.planned_date.as_deref(), Some("2027-01-19"));
    assert_eq!(
        moved.due_date.as_deref(),
        Some("2027-01-10"),
        "due date never moves"
    );
    let stale = reschedule_task(&mut db, request(task.revision, None), NOW).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    let bad =
        reschedule_task(&mut db, request(moved.revision, Some("next week")), NOW).unwrap_err();
    assert_eq!(bad.field, Some("plannedDate"));

    let target = |id: &str, revision: i64| -> ArchiveTarget {
        req(json!({ "reviewId": review.id, "id": id, "expectedRevision": revision }))
    };
    assert!(archive_capture(&mut db, target(&fx.capture, 0), NOW).unwrap());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM inbox_items WHERE state = 'archived'"
        ),
        1
    );
    let stale = archive_capture(&mut db, target(&fx.private_capture, 4), NOW).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    assert!(archive_explore_item(&mut db, target(&fx.explore, 0), NOW).unwrap());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM explore_items WHERE archived_at IS NOT NULL"
        ),
        1
    );
    let live = view(&db, &query(&review), NOW).unwrap().week;
    assert_eq!(live.inbox.unwrap().open.total, 1);
    assert_eq!(live.personal.unwrap().saved_explore.total, 0);

    // Completed reviews take no more actions.
    let done = finish(&mut db, &review, false);
    let late = archive_capture(&mut db, target(&fx.private_capture, 0), NOW).unwrap_err();
    assert_eq!(
        (late.code, late.field),
        (ErrorCode::Conflict, Some("state"))
    );
    let late = reschedule_task(
        &mut db,
        req(json!({ "reviewId": done.id, "taskId": fx.overdue,
                    "expectedRevision": moved.revision, "plannedDate": null })),
        NOW,
    )
    .unwrap_err();
    assert_eq!(late.field, Some("state"));
}

#[test]
fn history_and_comparison_use_the_frozen_snapshots() {
    let (_temp, _profile, mut db) = open();
    let fx = fixture(&db);
    let earlier = start(
        &mut db,
        req(json!({ "id": id(), "timeZone": ZONE, "weekStart": "2027-01-04" })),
        NOW,
    )
    .unwrap()
    .review;
    let (earlier, _) = change(
        &mut db,
        &earlier,
        json!({ "priorities": [{ "id": id(), "targetType": "project", "targetId": fx.project }] }),
    )
    .unwrap();
    let earlier = finish(&mut db, &earlier, false);
    let later = begin(&mut db);
    let draft_compare =
        compare(&db, &req(json!({ "id": earlier.id, "otherId": later.id }))).unwrap_err();
    assert_eq!(draft_compare.field, Some("otherId"));
    let (later, _) = change(
        &mut db,
        &later,
        json!({ "priorities": [{ "id": id(), "targetType": "project", "targetId": fx.project }] }),
    )
    .unwrap();
    let later = finish(&mut db, &later, false);

    let all = history(&db).unwrap();
    assert_eq!(
        all.iter()
            .map(|r| r.week_start.as_str())
            .collect::<Vec<_>>(),
        [WEEK, "2027-01-04"]
    );
    assert_eq!(all[0].stats.as_ref().unwrap().tasks_completed, 1);
    assert_eq!(all[1].stats.as_ref().unwrap().tasks_completed, 0);
    let over = overview(&db, &req(json!({ "timeZone": ZONE })), NOW).unwrap();
    assert_eq!(over.this_week_start, WEEK);
    assert_eq!(over.current.unwrap().id, later.id);

    let comparison = compare(&db, &req(json!({ "id": later.id, "otherId": earlier.id }))).unwrap();
    assert_eq!(comparison.earlier.id, earlier.id);
    let tasks = comparison
        .deltas
        .iter()
        .find(|d| d.key == "tasksCompleted")
        .unwrap();
    assert_eq!((tasks.earlier, tasks.later, tasks.change), (0, 1, 1));
    assert_eq!(comparison.repeated_priorities, ["Siamux reliability"]);
    let same = compare(&db, &req(json!({ "id": later.id, "otherId": later.id }))).unwrap_err();
    assert_eq!(same.field, Some("otherId"));
}

#[test]
fn daily_extras_report_completed_focus_and_journal_count() {
    let (_temp, _profile, db) = open();
    let done = task(
        &db,
        "Ship retry logic",
        ", status, completed_at",
        ", 'completed', ?4",
    );
    db.execute(
        "UPDATE tasks SET completed_at = ?2 WHERE id = ?1",
        params![done, NOW],
    )
    .unwrap();
    for (mode, state, planned, ended, paused) in [
        (
            "deep_work",
            "completed",
            50,
            Some(NOW + 45 * 60_000),
            5 * 60_000,
        ),
        ("pomodoro", "skipped", 25, Some(NOW + 10 * 60_000), 0),
        ("short_break", "completed", 5, Some(NOW + 5 * 60_000), 0),
        ("pomodoro", "running", 25, None, 0),
    ] {
        db.execute(
            "INSERT INTO focus_sessions (id, title, mode, planned_minutes, state, started_at,
                 paused_ms, ended_at, local_date, time_zone, created_at, updated_at)
             VALUES (?1, 'Focus', ?2, ?3, ?4, ?5, ?6, ?7, '2027-01-15', 'UTC', 1, 1)",
            params![id(), mode, planned, state, NOW, paused, ended],
        )
        .unwrap();
    }
    journal(&db, "2027-01-15", "private");
    let extras =
        daily_extras(&db, &req(json!({ "date": "2027-01-15", "timeZone": ZONE }))).unwrap();
    assert_eq!(extras.completed[0].id, done);
    assert_eq!(
        extras.focus,
        FocusSummary {
            sessions: 2,
            planned_minutes: 75,
            actual_minutes: 50,
            in_progress: true,
        }
    );
    assert_eq!(extras.journal_entries, 1);
    assert!(!serde_json::to_string(&extras).unwrap().contains(SECRET));
    let other = daily_extras(&db, &req(json!({ "date": "2027-01-14", "timeZone": ZONE }))).unwrap();
    assert!(other.completed.is_empty() && other.focus.sessions == 0);
    let bad =
        daily_extras(&db, &req(json!({ "date": "2027-02-30", "timeZone": ZONE }))).unwrap_err();
    assert_eq!(bad.field, Some("date"));
}

#[test]
fn completed_reviews_survive_backup_and_restore() {
    let (_temp, profile, mut db) = open();
    fixture(&db);
    let review = begin(&mut db);
    let done = finish(&mut db, &review, false);
    let before = super::snapshot(&db, &done.id).unwrap().unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    db.execute("DELETE FROM tasks", []).unwrap();
    start(
        &mut db,
        req(json!({ "id": id(), "timeZone": ZONE, "weekStart": "2027-01-04" })),
        NOW,
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();

    let db = profile.open().unwrap();
    validate_schema(&db).unwrap();
    let restored = require(&db, &done.id).unwrap();
    assert_eq!(restored.state, ReviewState::Completed);
    assert_eq!(super::snapshot(&db, &done.id).unwrap().unwrap(), before);
    assert_eq!(history(&db).unwrap().len(), 1);
}

#[test]
fn schema_checks_reject_a_missing_guard() {
    let (_temp, _profile, db) = open();
    validate_schema(&db).unwrap();
    db.execute("DROP TRIGGER weekly_reviews_frozen", [])
        .unwrap();
    assert_eq!(
        validate_schema(&db).unwrap_err().code,
        ErrorCode::Unavailable
    );
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn wire_shapes_match_the_shared_fixture() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/reviews.json")).unwrap();
    let (_temp, _profile, mut db) = open();
    let fx = fixture(&db);
    let review = begin(&mut db);
    let (review, _) = change(
        &mut db,
        &review,
        json!({ "reflection": "Synthetic reflection",
                "priorities": [{ "id": id(), "targetType": "task", "targetId": fx.unfinished }],
                "highlights": [{ "id": id(), "text": "Kept up with gym" }] }),
    )
    .unwrap();
    let draft = serde_json::to_value(view(&db, &query(&review), NOW).unwrap()).unwrap();
    let done = finish(&mut db, &review, true);
    let completed = serde_json::to_value(view(&db, &query(&done), NOW).unwrap()).unwrap();
    for (value, name) in [(&draft, "draft"), (&completed, "completed")] {
        let expected = &fixtures[name];
        assert_eq!(keys(value), keys(expected), "{name}");
        assert_eq!(keys(&value["review"]), keys(&expected["review"]), "{name}");
        assert_eq!(keys(&value["week"]), keys(&expected["week"]), "{name}");
        assert_eq!(
            keys(&value["week"]["stats"]),
            keys(&expected["week"]["stats"])
        );
        for section in [
            "responsibilities",
            "projects",
            "learning",
            "personal",
            "inbox",
            "finances",
        ] {
            assert_eq!(
                keys(&value["week"][section]),
                keys(&expected["week"][section]),
                "{section}"
            );
        }
        assert_eq!(
            keys(&value["review"]["priorities"][0]),
            keys(&expected["review"]["priorities"][0])
        );
    }
    assert_eq!(
        keys(&completed["snapshot"]),
        keys(&fixtures["completed"]["snapshot"])
    );
    assert_eq!(
        keys(&draft["candidates"][0]),
        keys(&fixtures["draft"]["candidates"][0])
    );
    let overview =
        serde_json::to_value(overview(&db, &req(json!({ "timeZone": ZONE })), NOW).unwrap())
            .unwrap();
    assert_eq!(keys(&overview), keys(&fixtures["overview"]));
    assert_eq!(
        keys(&overview["history"][0]),
        keys(&fixtures["overview"]["history"][0])
    );
    let objectives =
        serde_json::to_value(objectives(&db, &req(json!({ "timeZone": ZONE })), NOW).unwrap())
            .unwrap();
    assert_eq!(keys(&objectives), keys(&fixtures["objectives"]));
    let daily = serde_json::to_value(
        daily_extras(&db, &req(json!({ "date": "2027-01-14", "timeZone": ZONE }))).unwrap(),
    )
    .unwrap();
    assert_eq!(keys(&daily), keys(&fixtures["daily"]));
    assert_eq!(keys(&daily["focus"]), keys(&fixtures["daily"]["focus"]));
}

#[test]
fn m5_snapshots_do_not_gain_financial_or_shopping_history() {
    let mut old =
        serde_json::from_str::<Value>(include_str!("../../../contracts/fixtures/reviews.json"))
            .unwrap()["completed"]["snapshot"]
            .clone();
    let week = &mut old["week"];
    week["finances"] = json!({"available":false,"arrivesIn":"M6"});
    let personal = week["personal"].as_object_mut().unwrap();
    personal.remove("shopping");
    personal.insert("shoppingAvailable".into(), json!(false));
    let frozen: Snapshot = serde_json::from_value(old).unwrap();
    assert!(!frozen.week.finances.unwrap().available);
    assert!(frozen.week.personal.unwrap().shopping.is_none());
}

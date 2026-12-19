//! Timeline rules (synthetic data, isolated temporary profiles).

use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    export::{export, ExportFormat, ExportRequest},
    policy::{read_policy, update_policy, PolicyUpdate},
    query::{heatmap, timeline, HeatmapQuery, TargetState, TimelineQuery},
    *,
};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::test_support::{count, id, open, record_activity, NOW},
    recovery, ErrorCode,
};

const TZ: &str = "America/New_York";
const AREA: &str = "00000000-0000-4000-8000-000000000001";
const LIST: &str = "00000000-0000-4000-8000-000000000002";
/// 2027-01-15 12:00 in New York (UTC-5).
const NOON: i64 = 1_800_032_400_000;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn day(offset: i64) -> String {
    let (date, _) =
        crate::time::to_local(NOON + offset * DAY, &crate::time::zone(TZ, "tz").unwrap()).unwrap();
    crate::time::format_date(date)
}

fn query(from: i64, to: i64) -> TimelineQuery {
    req(json!({ "from": day(from), "to": day(to), "timeZone": TZ }))
}

fn with(mut query: TimelineQuery, change: impl FnOnce(&mut TimelineQuery)) -> TimelineQuery {
    change(&mut query);
    query
}

fn event(db: &Connection, event_type: &str, entity_type: &str, entity_id: &str, at: i64) -> String {
    let id = id();
    db.execute(
        "INSERT INTO activity_events (id, event_type, occurred_at, entity_type, entity_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, event_type, at, entity_type, entity_id],
    )
    .unwrap();
    id
}

fn task(db: &Connection, title: &str) -> String {
    let id = id();
    db.execute(
        "INSERT INTO tasks (id, list_id, title, status, completed_at, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'completed', ?4, 0, ?4, ?4)",
        params![id, LIST, title, NOW],
    )
    .unwrap();
    id
}

fn topic(db: &Connection, title: &str) -> String {
    let id = id();
    db.execute(
        "INSERT INTO learning_topics (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![id, title, NOW],
    )
    .unwrap();
    id
}

fn titles(view: &query::TimelineView) -> Vec<String> {
    view.days
        .iter()
        .flat_map(|day| day.items.iter().map(|item| item.title.clone()))
        .collect()
}

fn new_entry(title: &str, date: &str) -> NewEntry {
    req(json!({ "id": id(), "localDate": date, "title": title }))
}

fn field(error: crate::AppError) -> Option<&'static str> {
    assert_eq!(error.code, ErrorCode::Validation);
    error.field
}

fn record(db: &mut Connection, kind: ActivityKind) -> bool {
    let transaction = db.transaction().unwrap();
    let recorded = activity::record(
        &transaction,
        Activity {
            kind,
            entity_id: Uuid::new_v4(),
            area_id: None,
            occurred_at_ms: NOW,
            operation_id: Some(Uuid::new_v4()),
        },
    )
    .unwrap();
    transaction.commit().unwrap();
    recorded
}

#[test]
fn a_kind_turned_off_is_not_recorded_and_the_global_setting_still_rules() {
    let (_temp, _profile, mut db) = open();
    // Global Record activity is off by default: nothing records.
    assert!(!record(&mut db, ActivityKind::TaskCompleted));
    let settings = read_policy(&db).unwrap();
    assert!(!settings.record_activity);
    assert_eq!(settings.revision, 0);
    assert!(settings.kinds.iter().all(|kind| kind.recording));
    assert_eq!(settings.kinds.len(), KINDS.len());

    record_activity(&mut db);
    assert!(record(&mut db, ActivityKind::TaskCompleted));
    let update: PolicyUpdate = req(json!({
        "expectedRevision": 0,
        "kinds": [{ "eventType": "task.completed", "recording": false }]
    }));
    let (settings, changed) = update_policy(&mut db, update, NOW).unwrap();
    assert!(changed);
    assert_eq!(settings.revision, 1);
    assert!(settings.record_activity);
    assert!(!records(&db, "task.completed").unwrap());

    assert!(!record(&mut db, ActivityKind::TaskCompleted));
    assert!(record(&mut db, ActivityKind::TaskReopened));
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'task.completed'"
        ),
        1,
        "history recorded before the change stays"
    );

    // Stale revision, unknown or repeated kinds are refused.
    let stale: PolicyUpdate = req(json!({
        "expectedRevision": 0,
        "kinds": [{ "eventType": "task.completed", "recording": true }]
    }));
    assert_eq!(
        update_policy(&mut db, stale, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    for kinds in [
        json!([{ "eventType": "keystroke.logged", "recording": true }]),
        json!([
            { "eventType": "task.completed", "recording": true },
            { "eventType": "task.completed", "recording": false }
        ]),
    ] {
        let update: PolicyUpdate = req(json!({ "expectedRevision": 1, "kinds": kinds }));
        assert_eq!(
            field(update_policy(&mut db, update, NOW).unwrap_err()),
            Some("eventType")
        );
    }
    let empty: PolicyUpdate = req(json!({ "expectedRevision": 1, "kinds": [] }));
    assert_eq!(
        field(update_policy(&mut db, empty, NOW).unwrap_err()),
        Some("kinds")
    );

    // No-op changes keep the revision; turning it back on records again.
    let same: PolicyUpdate = req(json!({
        "expectedRevision": 1,
        "kinds": [{ "eventType": "task.completed", "recording": false }]
    }));
    assert!(!update_policy(&mut db, same, NOW).unwrap().1);
    let on: PolicyUpdate = req(json!({
        "expectedRevision": 1,
        "kinds": [{ "eventType": "task.completed", "recording": true }]
    }));
    assert_eq!(update_policy(&mut db, on, NOW).unwrap().0.revision, 2);
    assert!(record(&mut db, ActivityKind::TaskCompleted));
}

#[test]
fn every_recorded_kind_is_in_the_catalog() {
    for (kind, event_type) in [
        (ActivityKind::TaskCompleted, "task.completed"),
        (
            ActivityKind::LearningSessionCompleted,
            "learning.session_completed",
        ),
        (ActivityKind::ExploreExperienced, "explore.experienced"),
        (
            ActivityKind::MilestoneCompleted,
            "project.milestone_completed",
        ),
        (
            ActivityKind::ProjectDecisionRecorded,
            "project.decision_recorded",
        ),
        (ActivityKind::InboxConverted, "inbox.converted"),
        (ActivityKind::FocusCompleted, "focus_session.completed"),
        (ActivityKind::DailyReviewCompleted, "daily_review.completed"),
    ] {
        let (_temp, _profile, mut db) = open();
        record_activity(&mut db);
        assert!(record(&mut db, kind));
        let stored: String = db
            .query_row("SELECT event_type FROM activity_events", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(stored, event_type);
        assert!(kind_of(&stored).is_some(), "{stored}");
    }
    let mut seen = std::collections::HashSet::new();
    assert!(KINDS.iter().all(|kind| seen.insert(kind.event_type)));
}

#[test]
fn days_are_grouped_newest_first_with_resolved_titles_and_filters() {
    let (_temp, _profile, mut db) = open();
    let report = task(&db, "Write lab report");
    let archived = task(&db, "Old chore");
    db.execute(
        "UPDATE tasks SET archived_at = ?2 WHERE id = ?1",
        params![archived, NOW],
    )
    .unwrap();
    let project = crate::projects::create(
        &mut db,
        req(json!({ "id": id(), "boardId": id(), "name": "Thesis" })),
        NOW,
    )
    .unwrap()
    .0
    .project;
    db.execute(
        "UPDATE tasks SET project_id = ?2 WHERE id = ?1",
        params![report, project.id],
    )
    .unwrap();
    db.execute(
        "UPDATE projects SET area_id = ?2 WHERE id = ?1",
        params![project.id, AREA],
    )
    .unwrap();
    let databases = topic(&db, "Database indexing");
    let session = id();
    db.execute(
        "INSERT INTO learning_sessions (id, topic_id, started_at, ended_at, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?3, 'private-ish session notes', ?3, ?3)",
        params![session, databases, NOW],
    )
    .unwrap();

    event(&db, "task.completed", "task", &report, NOON);
    event(&db, "task.completed", "task", &archived, NOON - 2 * HOUR);
    event(&db, "project.created", "project", &project.id, NOON - DAY);
    event(
        &db,
        "learning.session_completed",
        "learning_session",
        &session,
        NOON + HOUR,
    );
    let gone = event(&db, "task.completed", "task", &id(), NOON - 2 * DAY);
    let hidden = event(&db, "task.reopened", "task", &report, NOON - 3 * HOUR);
    db.execute(
        "UPDATE activity_events SET hidden_at = ?2 WHERE id = ?1",
        params![hidden, NOW],
    )
    .unwrap();
    // Outside the range.
    event(&db, "task.completed", "task", &report, NOON - 10 * DAY);
    let manual = create_entry(&mut db, new_entry("Walked by the river", &day(0)), NOW)
        .unwrap()
        .entry;

    let view = timeline(&db, &query(-6, 0)).unwrap();
    assert_eq!(
        view.days.iter().map(|d| d.date.clone()).collect::<Vec<_>>(),
        [day(0), day(-1), day(-2)]
    );
    assert_eq!(
        titles(&view),
        [
            "Database indexing",
            "Write lab report",
            "Old chore",
            "Private entry",
            "Thesis",
            "Deleted item"
        ]
    );
    let items: Vec<_> = view.days.iter().flat_map(|d| d.items.iter()).collect();
    assert_eq!(items[0].label, "Learning session");
    assert_eq!(items[0].topic.as_ref().unwrap().name, "Database indexing");
    assert_eq!(items[0].target.as_ref().unwrap().kind, "learning_topic");
    assert_eq!(items[0].local_time.as_deref(), Some("13:00"));
    assert_eq!(items[1].project.as_ref().unwrap().name, "Thesis");
    assert_eq!(items[1].area.as_ref().unwrap().name, "Personal");
    assert_eq!(items[2].state, TargetState::Archived);
    assert_eq!(items[3].id, manual.id);
    assert!(
        items[3].private && items[3].entry.is_none(),
        "redacted by default"
    );
    let deleted = items.iter().find(|item| item.id == gone).unwrap();
    assert_eq!(deleted.state, TargetState::Deleted);
    assert!(deleted.target.is_none());
    assert_eq!(view.hidden_count, 1);
    assert_eq!(view.total, 6);
    assert!(!view.truncated);
    assert!(view
        .counts
        .iter()
        .any(|c| c.group == Group::Tasks && c.count == 3));

    // The workspace sees its own entry; hidden events on request.
    let open_view = timeline(
        &db,
        &with(query(-6, 0), |q| {
            q.redact = false;
            q.include_hidden = true;
        }),
    )
    .unwrap();
    assert!(titles(&open_view).contains(&"Walked by the river".to_owned()));
    assert_eq!(open_view.total, 7);

    let only = |change: fn(&mut TimelineQuery)| {
        titles(&timeline(&db, &with(query(-6, 0), change)).unwrap())
    };
    let tasks = only(|q| q.groups = vec![Group::Tasks]);
    assert_eq!(tasks, ["Write lab report", "Old chore", "Deleted item"]);
    assert_eq!(
        only(|q| q.search = Some("  INDEX ".into())),
        ["Database indexing"]
    );
    assert_eq!(
        only(|q| q.search = Some("thesis".into())),
        ["Write lab report", "Thesis"]
    );
    let by_project = timeline(
        &db,
        &with(query(-6, 0), |q| q.project_id = Some(project.id.clone())),
    )
    .unwrap();
    assert_eq!(titles(&by_project), ["Write lab report", "Thesis"]);
    let by_topic = timeline(
        &db,
        &with(query(-6, 0), |q| q.topic_id = Some(databases.clone())),
    )
    .unwrap();
    assert_eq!(titles(&by_topic), ["Database indexing"]);
    let by_area = timeline(&db, &with(query(-6, 0), |q| q.area_id = Some(AREA.into()))).unwrap();
    assert_eq!(
        titles(&by_area),
        ["Write lab report", "Old chore", "Thesis"]
    );
    assert!(view.options.projects.iter().any(|p| p.name == "Thesis"));
    assert!(view
        .options
        .topics
        .iter()
        .any(|t| t.name == "Database indexing"));
}

#[test]
fn private_entities_never_show_user_text_in_results_or_exports() {
    let (_temp, _profile, mut db) = open();
    let note = id();
    db.execute(
        "INSERT INTO notes (id, title, body, privacy, created_at, updated_at)
         VALUES (?1, 'SECRET-NOTE-TITLE', 'SECRET-NOTE-BODY', 'private', ?2, ?2)",
        params![note, NOW],
    )
    .unwrap();
    let capture = id();
    db.execute(
        "INSERT INTO inbox_items (id, raw_text, source, captured_at, privacy, updated_at)
         VALUES (?1, 'SECRET-CAPTURE', 'inbox', ?2, 'private', ?2)",
        params![capture, NOW],
    )
    .unwrap();
    let journal = id();
    db.execute(
        "INSERT INTO journal_entries (id, local_date, title, body, privacy, created_at, updated_at)
         VALUES (?1, ?2, 'SECRET-JOURNAL-TITLE', 'SECRET-JOURNAL-BODY', 'standard', ?3, ?3)",
        params![journal, day(0), NOW],
    )
    .unwrap();
    let review = id();
    db.execute(
        "INSERT INTO weekly_reviews (id, week_start, timezone, state, snapshot_json, reflection,
             started_at, completed_at, updated_at)
         VALUES (?1, '2027-01-11', ?2, 'completed', '{}', 'SECRET-REFLECTION', ?3, ?3, ?3)",
        params![review, TZ, NOW],
    )
    .unwrap();
    let daily = id();
    db.execute(
        "INSERT INTO daily_reviews (id, local_date, time_zone, reflection, planned_minutes,
             actual_minutes, created_at)
         VALUES (?1, ?2, ?3, 'SECRET-DAILY', 0, 0, ?4)",
        params![daily, day(0), TZ, NOW],
    )
    .unwrap();
    event(&db, "note.created", "note", &note, NOON);
    event(&db, "inbox.converted", "inbox_item", &capture, NOON + 1);
    event(
        &db,
        "journal.entry_created",
        "journal_entry",
        &journal,
        NOON + 2,
    );
    event(
        &db,
        "weekly_reset.completed",
        "weekly_review",
        &review,
        NOON + 3,
    );
    event(
        &db,
        "daily_review.completed",
        "daily_review",
        &daily,
        NOON + 4,
    );
    let mut entry = new_entry("SECRET-ENTRY-TITLE", &day(0));
    entry.note = "SECRET-ENTRY-NOTE".into();
    create_entry(&mut db, entry, NOW).unwrap();
    let mut open_entry = new_entry("Visible entry", &day(0));
    open_entry.note = "Shared note".into();
    open_entry.privacy = Privacy::Standard;
    create_entry(&mut db, open_entry, NOW).unwrap();

    let leaks = |text: &str| {
        for secret in [
            "SECRET-NOTE",
            "SECRET-CAPTURE",
            "SECRET-JOURNAL",
            "SECRET-REFLECTION",
            "SECRET-DAILY",
            "SECRET-ENTRY",
        ] {
            assert!(!text.contains(secret), "{secret} leaked: {text}");
        }
    };
    let view = timeline(&db, &query(0, 0)).unwrap();
    leaks(&serde_json::to_string(&view).unwrap());
    let shown = titles(&view);
    for title in [
        "Private note",
        "Private capture",
        "Journal entry",
        "Weekly Reset · week of 2027-01-11",
        &format!("End-of-day review · {}", day(0)),
        "Private entry",
        "Visible entry",
    ] {
        assert!(shown.contains(&title.to_owned()), "{title} in {shown:?}");
    }
    // Searching for private text finds nothing.
    let search = timeline(
        &db,
        &with(query(0, 0), |q| q.search = Some("secret".into())),
    )
    .unwrap();
    assert_eq!(search.total, 0);

    // Even the workspace view never resolves module text of private entities.
    let workspace = timeline(&db, &with(query(0, 0), |q| q.redact = false)).unwrap();
    let text = serde_json::to_string(&workspace).unwrap();
    assert!(
        text.contains("SECRET-ENTRY-TITLE"),
        "the user's own entry is shown in the Timeline"
    );
    for secret in [
        "SECRET-NOTE",
        "SECRET-CAPTURE",
        "SECRET-JOURNAL",
        "SECRET-REFLECTION",
        "SECRET-DAILY",
    ] {
        assert!(!text.contains(secret), "{secret}");
    }

    for format in [ExportFormat::Json, ExportFormat::Csv] {
        let request = ExportRequest {
            from: day(0),
            to: day(0),
            time_zone: TZ.into(),
            format,
            groups: vec![],
            include_hidden: false,
            confirmed: true,
        };
        let result = export(&db, &request, NOW).unwrap();
        leaks(&result.text);
        assert_eq!(result.count, 7);
        assert!(result.text.contains("Shared note"));
        assert!(result.text.contains("Private entry"));
        assert!(result.file_name.starts_with("homebase-timeline-"));
        let unconfirmed = ExportRequest {
            confirmed: false,
            ..request
        };
        assert_eq!(
            field(export(&db, &unconfirmed, NOW).unwrap_err()),
            Some("confirmed")
        );
    }
    let json_export = export(
        &db,
        &req(json!({ "from": day(0), "to": day(0), "timeZone": TZ, "format": "json", "confirmed": true })),
        NOW,
    )
    .unwrap();
    let parsed: Value = serde_json::from_str(&json_export.text).unwrap();
    assert_eq!(parsed["format"], "homebase.timeline.v1");
    assert_eq!(parsed["items"].as_array().unwrap().len(), 7);
    // Metadata never held user text in the first place.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE metadata_json <> '{}'"
        ),
        0
    );
}

#[test]
fn csv_cells_are_quoted_and_formulas_neutralised() {
    let (_temp, _profile, mut db) = open();
    let mut entry = new_entry("=SUM(A1), \"quoted\"", &day(0));
    entry.privacy = Privacy::Standard;
    entry.note = "line one\nline two".into();
    create_entry(&mut db, entry, NOW).unwrap();
    let result = export(
        &db,
        &req(json!({ "from": day(0), "to": day(0), "timeZone": TZ, "format": "csv", "confirmed": true })),
        NOW,
    )
    .unwrap();
    let mut lines = result.text.split("\r\n");
    assert!(lines.next().unwrap().starts_with("date,time,kind"));
    assert!(
        result.text.contains("\"'=SUM(A1), \"\"quoted\"\"\""),
        "{}",
        result.text
    );
    assert!(result.text.contains("\"line one\nline two\""));
}

#[test]
fn manual_entries_validate_retry_and_guard_revisions() {
    let (_temp, _profile, mut db) = open();
    let new = new_entry("  Volunteered at the library  ", &day(0));
    let created = create_entry(&mut db, new.clone(), NOW).unwrap();
    assert!(created.created);
    assert_eq!(created.entry.title, "Volunteered at the library");
    assert_eq!(
        created.entry.privacy,
        Privacy::Private,
        "private by default"
    );
    assert!(
        !create_entry(&mut db, new, NOW).unwrap().created,
        "retry returns the same entry"
    );

    for (patch, expected) in [
        (json!({ "title": "  " }), "title"),
        (json!({ "title": "x".repeat(201) }), "title"),
        (json!({ "localDate": "2027-02-30" }), "localDate"),
        (json!({ "localTime": "24:00" }), "localTime"),
        (json!({ "note": "n".repeat(5001) }), "note"),
        (json!({ "areaId": id() }), "areaId"),
        (json!({ "areaId": "not-a-uuid" }), "areaId"),
        (json!({ "id": "short" }), "id"),
    ] {
        let mut value = json!({ "id": id(), "localDate": day(0), "title": "Fine" });
        for (key, item) in patch.as_object().unwrap() {
            value[key] = item.clone();
        }
        let error = create_entry(&mut db, req(value), NOW).unwrap_err();
        assert_eq!(field(error), Some(expected), "{patch}");
    }

    let edit = |revision: i64, title: &str| -> EntryEdit {
        req(json!({
            "id": created.entry.id, "expectedRevision": revision, "localDate": day(-1),
            "localTime": "07:30", "title": title, "note": "Two hours", "areaId": AREA, "privacy": "standard"
        }))
    };
    let (edited, changed) = edit_entry(&mut db, edit(0, "Volunteered"), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!(edited.revision, 1);
    assert_eq!(edited.local_time.as_deref(), Some("07:30"));
    assert!(
        !edit_entry(&mut db, edit(1, "Volunteered"), NOW + 2)
            .unwrap()
            .1
    );
    assert_eq!(
        edit_entry(&mut db, edit(0, "Stale"), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );

    let delete = |revision: i64, confirmed: bool| -> EntryDelete {
        req(json!({ "id": created.entry.id, "expectedRevision": revision, "confirmed": confirmed }))
    };
    assert_eq!(
        field(delete_entry(&mut db, delete(1, false)).unwrap_err()),
        Some("confirmed")
    );
    assert_eq!(
        delete_entry(&mut db, delete(0, true)).unwrap_err().code,
        ErrorCode::Conflict
    );
    delete_entry(&mut db, delete(1, true)).unwrap();
    assert_eq!(count(&db, "SELECT count(*) FROM timeline_entries"), 0);
    assert_eq!(
        delete_entry(&mut db, delete(1, true)).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn events_hide_unhide_and_delete_only_with_confirmation() {
    let (_temp, _profile, mut db) = open();
    let report = task(&db, "Write lab report");
    let event_id = event(&db, "task.completed", "task", &report, NOON);
    let hide = |hidden: bool| -> EventHidden { req(json!({ "id": event_id, "hidden": hidden })) };
    assert!(set_event_hidden(&mut db, hide(true), NOW).unwrap());
    assert!(
        !set_event_hidden(&mut db, hide(true), NOW).unwrap(),
        "idempotent"
    );
    assert_eq!(timeline(&db, &query(0, 0)).unwrap().total, 0);
    assert!(set_event_hidden(&mut db, hide(false), NOW).unwrap());
    assert_eq!(timeline(&db, &query(0, 0)).unwrap().total, 1);

    let unconfirmed: EventDelete = req(json!({ "id": event_id, "confirmed": false }));
    assert_eq!(
        field(delete_event(&mut db, unconfirmed).unwrap_err()),
        Some("confirmed")
    );
    let confirmed: EventDelete = req(json!({ "id": event_id, "confirmed": true }));
    delete_event(&mut db, confirmed.clone()).unwrap();
    assert_eq!(
        delete_event(&mut db, confirmed).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        set_event_hidden(&mut db, hide(true), NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
    // The task itself is untouched.
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);
}

#[test]
fn heatmap_counts_visible_items_per_local_day() {
    let (_temp, _profile, mut db) = open();
    let report = task(&db, "Write lab report");
    // 23:30 local belongs to that day even though it is the next day in UTC.
    event(
        &db,
        "task.completed",
        "task",
        &report,
        NOON + 11 * HOUR + HOUR / 2,
    );
    event(&db, "task.completed", "task", &report, NOON);
    let hidden = event(&db, "task.completed", "task", &report, NOON - DAY);
    db.execute(
        "UPDATE activity_events SET hidden_at = 1 WHERE id = ?1",
        [hidden],
    )
    .unwrap();
    create_entry(&mut db, new_entry("Entry", &day(-3)), NOW).unwrap();
    let map: HeatmapQuery = req(json!({ "from": day(-30), "to": day(0), "timeZone": TZ }));
    let view = heatmap(&db, &map).unwrap();
    assert_eq!(view.max, 2);
    let days: Vec<(String, usize)> = view
        .days
        .iter()
        .map(|d| (d.date.clone(), d.count))
        .collect();
    assert_eq!(days, [(day(-3), 1), (day(0), 2)]);
    let utc: HeatmapQuery = req(json!({ "from": day(-30), "to": day(1), "timeZone": "UTC" }));
    assert_eq!(
        heatmap(&db, &utc).unwrap().days.last().unwrap().date,
        day(1)
    );
    let long: HeatmapQuery =
        req(json!({ "from": "2020-01-01", "to": "2027-01-01", "timeZone": TZ }));
    assert_eq!(field(heatmap(&db, &long).unwrap_err()), Some("to"));
}

#[test]
fn ranges_and_filters_are_validated_with_their_field() {
    let (_temp, _profile, db) = open();
    for (value, expected) in [
        (
            json!({ "from": day(0), "to": day(-1), "timeZone": TZ }),
            "to",
        ),
        (
            json!({ "from": "2000-01-01", "to": "2027-01-01", "timeZone": TZ }),
            "to",
        ),
        (
            json!({ "from": "2027-1-1", "to": day(0), "timeZone": TZ }),
            "from",
        ),
        (
            json!({ "from": day(0), "to": day(0), "timeZone": "Mars/Base" }),
            "timeZone",
        ),
        (
            json!({ "from": day(0), "to": day(0), "timeZone": TZ, "projectId": "x" }),
            "projectId",
        ),
        (
            json!({ "from": day(0), "to": day(0), "timeZone": TZ, "topicId": "x" }),
            "topicId",
        ),
        (
            json!({ "from": day(0), "to": day(0), "timeZone": TZ, "areaId": "x" }),
            "areaId",
        ),
        (
            json!({ "from": day(0), "to": day(0), "timeZone": TZ, "search": "s".repeat(201) }),
            "search",
        ),
    ] {
        let query: TimelineQuery = req(value.clone());
        assert_eq!(
            field(timeline(&db, &query).unwrap_err()),
            Some(expected),
            "{value}"
        );
    }
    assert!(serde_json::from_value::<TimelineQuery>(
        json!({ "from": day(0), "to": day(0), "timeZone": TZ, "groups": ["keystrokes"] })
    )
    .is_err());
    let empty = timeline(&db, &query(0, 0)).unwrap();
    assert!(empty.days.is_empty() && empty.total == 0 && empty.counts.is_empty());
}

#[test]
fn backup_and_restore_keep_policy_entries_and_hidden_state() {
    let (_temp, profile, mut db) = open();
    record_activity(&mut db);
    let update: PolicyUpdate = req(json!({
        "expectedRevision": 0,
        "kinds": [{ "eventType": "explore.experienced", "recording": false }]
    }));
    update_policy(&mut db, update, NOW).unwrap();
    let report = task(&db, "Write lab report");
    let hidden = event(&db, "task.completed", "task", &report, NOON);
    set_event_hidden(&mut db, req(json!({ "id": hidden, "hidden": true })), NOW).unwrap();
    create_entry(&mut db, new_entry("Backed up entry", &day(0)), NOW).unwrap();
    let all = with(query(-1, 0), |q| {
        q.include_hidden = true;
        q.redact = false;
    });
    let before = timeline(&db, &all).unwrap();
    let policy = read_policy(&db).unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();

    db.execute_batch(
        "DELETE FROM timeline_entries; DELETE FROM timeline_kind_policy; DELETE FROM activity_events;",
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    assert_eq!(timeline(&db, &all).unwrap(), before);
    assert_eq!(read_policy(&db).unwrap(), policy);
    assert!(!records(&db, "explore.experienced").unwrap());
}

#[test]
fn wire_shapes_match_the_shared_fixture() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/timeline.json")).unwrap();
    let keys = |value: &Value| {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let (_temp, _profile, mut db) = open();
    let report = task(&db, "Write lab report");
    event(&db, "task.completed", "task", &report, NOON);
    let mut entry = new_entry("Walked by the river", &day(0));
    entry.privacy = Privacy::Standard;
    create_entry(&mut db, entry, NOW).unwrap();
    let view = serde_json::to_value(timeline(&db, &query(0, 0)).unwrap()).unwrap();
    assert_eq!(keys(&view), keys(&fixtures["view"]));
    let items = view["days"][0]["items"].as_array().unwrap();
    let event_item = items.iter().find(|item| item["source"] == "event").unwrap();
    let manual_item = items
        .iter()
        .find(|item| item["source"] == "manual")
        .unwrap();
    assert_eq!(keys(event_item), keys(&fixtures["eventItem"]));
    assert_eq!(
        keys(&event_item["target"]),
        keys(&fixtures["eventItem"]["target"])
    );
    assert_eq!(keys(manual_item), keys(&fixtures["manualItem"]));
    assert_eq!(
        keys(&manual_item["entry"]),
        keys(&fixtures["manualItem"]["entry"])
    );
    let settings = serde_json::to_value(read_policy(&db).unwrap()).unwrap();
    assert_eq!(keys(&settings), keys(&fixtures["settings"]));
    assert_eq!(
        keys(&settings["kinds"][0]),
        keys(&fixtures["settings"]["kinds"][0])
    );
    let map: HeatmapQuery = req(json!({ "from": day(-1), "to": day(0), "timeZone": TZ }));
    let heat = serde_json::to_value(heatmap(&db, &map).unwrap()).unwrap();
    assert_eq!(keys(&heat), keys(&fixtures["heatmap"]));
    let request: ExportRequest = req(fixtures["exportRequest"].clone());
    assert!(request.confirmed);
    let result = serde_json::to_value(export(&db, &request, NOW).unwrap()).unwrap();
    assert_eq!(keys(&result), keys(&fixtures["exportResult"]));
    let _: NewEntry = req(fixtures["newEntry"].clone());
    let _: EntryEdit = req(fixtures["entryEdit"].clone());
    let _: TimelineQuery = req(fixtures["query"].clone());
    let _: PolicyUpdate = req(fixtures["policyUpdate"].clone());
}

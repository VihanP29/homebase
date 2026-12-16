//! Calendar persistence tests on isolated temporary profiles (synthetic data).

use rusqlite::Connection;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{ics, *};
use crate::{db::Profile, search, tasks};

const NOW: i64 = 1_800_000_000_000;
const TZ: &str = "America/New_York";

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn setup() -> (tempfile::TempDir, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let connection = profile.open().unwrap();
    (temp, connection)
}

fn timed(date: &str, start: &str, end: &str) -> Value {
    json!({"allDay": false, "startDate": date, "startTime": start, "endDate": date, "endTime": end, "timeZone": TZ})
}

fn all_day(start: &str, end: &str) -> Value {
    json!({"allDay": true, "startDate": start, "endDate": end, "timeZone": TZ})
}

fn new_event(title: &str, timing: Value, recurrence: Value) -> NewEvent {
    serde_json::from_value(json!({
        "id": id(), "title": title, "timing": timing, "recurrence": recurrence,
    }))
    .unwrap()
}

fn create_ok(db: &mut Connection, title: &str, timing: Value, recurrence: Value) -> CalendarEvent {
    create(db, new_event(title, timing, recurrence), NOW)
        .unwrap()
        .event
}

fn range(db: &Connection, from: &str, to: &str) -> Vec<Occurrence> {
    let result = list(
        db,
        &RangeQuery {
            from: from.into(),
            to: to.into(),
            time_zone: TZ.into(),
        },
    )
    .unwrap();
    assert!(!result.truncated);
    result.occurrences
}

fn starts(occurrences: &[Occurrence]) -> Vec<String> {
    occurrences
        .iter()
        .map(|o| match &o.start_time {
            Some(time) => format!("{} {time}", o.start_date),
            None => o.start_date.clone(),
        })
        .collect()
}

fn edit_of(
    event: &CalendarEvent,
    scope: &str,
    occurrence: Option<&str>,
    changes: Value,
) -> EventEdit {
    let mut base = json!({
        "id": event.id, "expectedRevision": event.revision, "scope": scope,
        "occurrenceDate": occurrence, "title": event.title, "notes": event.notes,
        "location": event.location, "areaId": event.area_id, "taskId": event.task_id,
        "timing": {
            "allDay": event.all_day, "startDate": event.start_date, "startTime": event.start_time,
            "endDate": event.end_date, "endTime": event.end_time, "timeZone": event.time_zone,
        },
        "recurrence": event.recurrence,
    });
    for (key, value) in changes.as_object().unwrap() {
        base[key] = value.clone();
    }
    serde_json::from_value(base).unwrap()
}

fn fetch(db: &Connection, event_id: &str) -> CalendarEvent {
    get(db, event_id).unwrap().unwrap()
}

fn request<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

#[test]
fn creates_idempotently_and_checks_revisions() {
    let (_temp, mut db) = setup();
    let new = new_event(
        "COMP 301 – Lecture",
        timed("2027-01-13", "09:00", "10:15"),
        Value::Null,
    );
    let retry = new.clone();
    let created = create(&mut db, new, NOW).unwrap();
    assert!(created.changed);
    assert_eq!(
        created.event.end_ms.unwrap() - created.event.start_ms.unwrap(),
        75 * 60_000
    );
    assert!(!create(&mut db, retry.clone(), NOW + 1).unwrap().changed);
    let mut different = retry;
    different.title = "Other".into();
    assert_eq!(
        create(&mut db, different, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );

    let event = created.event;
    let edited = edit(
        &mut db,
        edit_of(
            &event,
            "series",
            None,
            json!({"location": "Sci Building 101"}),
        ),
        NOW + 2,
    )
    .unwrap();
    assert!(edited.changed);
    assert_eq!(edited.event.revision, event.revision + 1);
    let stale = edit(
        &mut db,
        edit_of(&event, "series", None, json!({"location": "Elsewhere"})),
        NOW + 3,
    );
    assert_eq!(stale.unwrap_err().code, ErrorCode::Conflict);
    let same = edit(
        &mut db,
        edit_of(&edited.event, "series", None, json!({})),
        NOW + 4,
    )
    .unwrap();
    assert!(!same.changed);
    assert_eq!(same.event.revision, edited.event.revision);

    assert_eq!(
        starts(&range(&db, "2027-01-13", "2027-01-14")),
        ["2027-01-13 09:00"]
    );
    assert!(range(&db, "2027-01-14", "2027-01-15").is_empty());
}

#[test]
fn validates_timing_and_bounds_ranges() {
    let (_temp, mut db) = setup();
    let field = |db: &mut Connection, timing: Value| {
        create(db, new_event("Bad", timing, Value::Null), NOW)
            .unwrap_err()
            .field
    };
    assert_eq!(
        field(&mut db, timed("2027-01-13", "10:00", "09:00")),
        Some("timing.endTime")
    );
    assert_eq!(
        field(&mut db, timed("2027-01-13", "25:00", "26:00")),
        Some("timing.startTime")
    );
    assert_eq!(
        field(
            &mut db,
            json!({"allDay": true, "startDate": "2027-01-13", "startTime": "09:00", "endDate": "2027-01-14", "timeZone": TZ})
        ),
        Some("timing.startTime")
    );
    assert_eq!(
        field(&mut db, all_day("2027-01-13", "2027-01-13")),
        Some("timing.endDate")
    );
    let mut zone = timed("2027-01-13", "09:00", "10:00");
    zone["timeZone"] = json!("Mars/Olympus");
    assert_eq!(field(&mut db, zone), Some("timing.timeZone"));
    let bad_rule: std::result::Result<NewEvent, _> = serde_json::from_value(json!({
        "id": id(), "title": "x", "timing": timed("2027-01-13", "09:00", "10:00"),
        "recurrence": {"frequency": "hourly"},
    }));
    assert!(bad_rule.is_err(), "unknown frequency fails to decode");
    let query = |from: &str, to: &str| RangeQuery {
        from: from.into(),
        to: to.into(),
        time_zone: TZ.into(),
    };
    assert!(
        list(&db, &query("2027-01-01", "2027-03-05")).is_err(),
        "over 62 days"
    );
    assert!(list(&db, &query("2027-01-02", "2027-01-01")).is_err());
    assert!(list(&db, &query("2027-01-01", "2027-03-04")).is_ok());
}

#[test]
fn weekly_series_keeps_wall_time_across_dst() {
    let (_temp, mut db) = setup();
    let event = create_ok(
        &mut db,
        "Gym",
        timed("2027-03-01", "09:00", "10:00"),
        json!({"frequency": "weekly", "byDay": ["MO", "WE"]}),
    );
    let occurrences = range(&db, "2027-03-08", "2027-03-22");
    assert_eq!(
        starts(&occurrences),
        [
            "2027-03-08 09:00",
            "2027-03-10 09:00",
            "2027-03-15 09:00",
            "2027-03-17 09:00"
        ]
    );
    // DST began 2027-03-14: the instants are 7 days minus one hour apart.
    let gap = occurrences[2].start_ms.unwrap() - occurrences[0].start_ms.unwrap();
    assert_eq!(gap, 7 * DAY_MS - 3_600_000);
    assert!(occurrences
        .iter()
        .all(|o| o.recurring && o.revision == event.revision));
    for o in &occurrences {
        assert_eq!(o.end_ms.unwrap() - o.start_ms.unwrap(), 3_600_000);
    }
    // A time in the DST gap moves forward on that day only.
    let early = create_ok(
        &mut db,
        "Early",
        timed("2027-03-13", "02:30", "03:00"),
        json!({"frequency": "daily", "count": 3}),
    );
    let early_days: Vec<_> = range(&db, "2027-03-13", "2027-03-16")
        .into_iter()
        .filter(|o| o.event_id == early.id)
        .collect();
    assert_eq!(
        starts(&early_days),
        ["2027-03-13 02:30", "2027-03-14 03:30", "2027-03-15 02:30"]
    );
}

#[test]
fn occurrence_overrides_cancellations_and_restores() {
    let (_temp, mut db) = setup();
    let event = create_ok(
        &mut db,
        "Standup",
        timed("2027-01-11", "09:00", "09:15"),
        json!({"frequency": "daily", "count": 10}),
    );
    let moved = move_event(
        &mut db,
        request(json!({
            "id": event.id, "expectedRevision": event.revision, "scope": "occurrence",
            "occurrenceDate": "2027-01-12", "timing": timed("2027-02-20", "14:00", "14:30"),
        })),
        NOW + 1,
    )
    .unwrap();
    assert!(moved.changed);
    assert_eq!(moved.event.exceptions.len(), 1);
    assert_eq!(
        moved.event.recurrence, event.recurrence,
        "series rule untouched"
    );
    let january = range(&db, "2027-01-11", "2027-01-14");
    assert_eq!(starts(&january), ["2027-01-11 09:00", "2027-01-13 09:00"]);
    let february = range(&db, "2027-02-20", "2027-02-21");
    assert_eq!(starts(&february), ["2027-02-20 14:00"]);
    assert!(february[0].overridden);
    assert_eq!(february[0].occurrence_date, "2027-01-12");

    let current = fetch(&db, &event.id);
    assert!(delete(
        &mut db,
        request(json!({
            "id": event.id, "expectedRevision": current.revision, "scope": "occurrence",
            "occurrenceDate": "2027-01-13",
        })),
        NOW + 2,
    )
    .unwrap());
    assert_eq!(
        starts(&range(&db, "2027-01-11", "2027-01-14")),
        ["2027-01-11 09:00"]
    );

    let current = fetch(&db, &event.id);
    let bad = edit(
        &mut db,
        edit_of(
            &current,
            "occurrence",
            Some("2027-03-01"),
            json!({"title": "X"}),
        ),
        NOW,
    );
    assert_eq!(bad.unwrap_err().field, Some("occurrenceDate"));

    // Editing an override back to the generated values removes it.
    let restore = edit(
        &mut db,
        edit_of(
            &current,
            "occurrence",
            Some("2027-01-12"),
            json!({"timing": timed("2027-01-12", "09:00", "09:15")}),
        ),
        NOW + 3,
    )
    .unwrap();
    assert_eq!(
        restore.event.exceptions.len(),
        1,
        "only the cancellation remains"
    );
    assert!(restore.event.exceptions[0].cancelled);
    assert_eq!(
        starts(&range(&db, "2027-01-11", "2027-01-14")),
        ["2027-01-11 09:00", "2027-01-12 09:00"]
    );

    let single = create_ok(
        &mut db,
        "Once",
        timed("2027-01-11", "12:00", "13:00"),
        Value::Null,
    );
    let scoped = delete(
        &mut db,
        request(json!({
            "id": single.id, "expectedRevision": single.revision, "scope": "occurrence",
            "occurrenceDate": "2027-01-11",
        })),
        NOW,
    );
    assert_eq!(scoped.unwrap_err().field, Some("scope"));
}

#[test]
fn this_and_following_splits_the_series() {
    let (_temp, mut db) = setup();
    let event = create_ok(
        &mut db,
        "Class",
        timed("2027-01-04", "10:00", "11:00"),
        json!({"frequency": "weekly", "byDay": ["MO"], "count": 6}),
    );
    let mut current = event.clone();
    for date in ["2027-01-11", "2027-01-25"] {
        delete(
            &mut db,
            request(json!({
                "id": event.id, "expectedRevision": current.revision, "scope": "occurrence",
                "occurrenceDate": date,
            })),
            NOW,
        )
        .unwrap();
        current = fetch(&db, &event.id);
    }
    let new_id = id();
    let split = edit_of(
        &current,
        "following",
        Some("2027-01-18"),
        json!({"newId": new_id, "title": "Class (new room)", "location": "Room 2",
               "timing": timed("2027-01-18", "10:00", "11:00")}),
    );
    let retry = split.clone();
    let result = edit(&mut db, split, NOW + 1).unwrap();
    assert!(result.changed);
    assert_eq!(result.event.id, new_id);
    // 6 occurrences, 2 before the split: 4 remain in the new series.
    assert_eq!(result.event.recurrence.as_ref().unwrap().count, Some(4));
    assert_eq!(
        result.event.exceptions.len(),
        1,
        "the later cancellation moved"
    );
    assert_eq!(result.event.exceptions[0].occurrence_date, "2027-01-25");
    let old = fetch(&db, &event.id);
    assert_eq!(
        old.recurrence.as_ref().unwrap().until.as_deref(),
        Some("2027-01-17")
    );
    assert_eq!(old.recurrence.as_ref().unwrap().count, None);
    assert_eq!(old.exceptions.len(), 1);
    assert!(!edit(&mut db, retry, NOW + 2).unwrap().changed);

    let titles: Vec<_> = range(&db, "2027-01-01", "2027-03-01")
        .into_iter()
        .map(|o| format!("{} {}", o.start_date, o.title))
        .collect();
    assert_eq!(
        titles,
        [
            "2027-01-04 Class",
            "2027-01-18 Class (new room)",
            "2027-02-01 Class (new room)",
            "2027-02-08 Class (new room)"
        ]
    );

    let new_series = fetch(&db, &new_id);
    delete(
        &mut db,
        request(json!({
            "id": new_id, "expectedRevision": new_series.revision, "scope": "following",
            "occurrenceDate": "2027-02-01",
        })),
        NOW + 3,
    )
    .unwrap();
    assert_eq!(
        starts(&range(&db, "2027-01-15", "2027-03-01")),
        ["2027-01-18 10:00"]
    );
    let new_series = fetch(&db, &new_id);
    delete(
        &mut db,
        request(json!({
            "id": new_id, "expectedRevision": new_series.revision, "scope": "following",
            "occurrenceDate": "2027-01-18",
        })),
        NOW + 4,
    )
    .unwrap();
    assert!(get(&db, &new_id).unwrap().is_none());
}

#[test]
fn moving_a_series_moves_weekdays_and_exceptions() {
    let (_temp, mut db) = setup();
    let event = create_ok(
        &mut db,
        "Review",
        timed("2027-01-06", "15:00", "16:00"),
        json!({"frequency": "weekly", "byDay": ["WE"]}),
    );
    delete(
        &mut db,
        request(json!({
            "id": event.id, "expectedRevision": event.revision, "scope": "occurrence",
            "occurrenceDate": "2027-01-13",
        })),
        NOW,
    )
    .unwrap();
    let current = fetch(&db, &event.id);
    let moved = move_event(
        &mut db,
        request(json!({
            "id": event.id, "expectedRevision": current.revision, "scope": "series",
            "timing": timed("2027-01-07", "16:00", "17:00"),
        })),
        NOW + 1,
    )
    .unwrap()
    .event;
    assert_eq!(moved.recurrence.as_ref().unwrap().by_day, ["TH"]);
    assert_eq!(moved.exceptions[0].occurrence_date, "2027-01-14");
    assert_eq!(
        starts(&range(&db, "2027-01-01", "2027-01-22")),
        ["2027-01-07 16:00", "2027-01-21 16:00"]
    );
}

#[test]
fn all_day_events_span_dates_in_every_zone() {
    let (_temp, mut db) = setup();
    create_ok(
        &mut db,
        "Travel – Home",
        all_day("2027-12-24", "2027-12-27"),
        Value::Null,
    );
    create_ok(
        &mut db,
        "Birthday",
        all_day("2028-02-29", "2028-03-01"),
        json!({"frequency": "yearly"}),
    );
    assert_eq!(
        range(&db, "2027-12-26", "2027-12-27").len(),
        1,
        "last day included"
    );
    assert!(
        range(&db, "2027-12-27", "2027-12-28").is_empty(),
        "end is exclusive"
    );
    let other = list(
        &db,
        &RangeQuery {
            from: "2027-12-25".into(),
            to: "2027-12-26".into(),
            time_zone: "Asia/Tokyo".into(),
        },
    )
    .unwrap();
    assert_eq!(other.occurrences[0].start_date, "2027-12-24");
    assert_eq!(
        starts(&range(&db, "2032-02-01", "2032-03-15")),
        ["2032-02-29"]
    );
    assert!(range(&db, "2029-02-01", "2029-03-15").is_empty());
}

#[test]
fn links_tasks_and_areas_without_owning_them_and_is_searchable() {
    let (_temp, mut db) = setup();
    let area_id = id();
    tasks::create_area(
        &mut db,
        request(json!({"id": area_id, "name": "Classes", "color": "classes"})),
        NOW,
    )
    .unwrap();
    let task: tasks::NewTask =
        request(json!({"id": id(), "title": "Review lecture notes", "dueDate": "2027-01-15"}));
    let task = tasks::create(&mut db, task, NOW).unwrap().0;
    let mut new = new_event(
        "COMP 301 – Lecture",
        timed("2027-01-13", "09:00", "10:15"),
        Value::Null,
    );
    new.area_id = Some(area_id.clone());
    new.task_id = Some(task.id.clone());
    new.location = "Sci Building 101".into();
    let event = create(&mut db, new, NOW).unwrap().event;
    assert_eq!(for_task(&db, &task.id).unwrap().len(), 1);

    let hits = search::search(&db, &request(json!({"query": "building"}))).unwrap();
    assert!(hits
        .iter()
        .any(|hit| hit.entity_type == "calendar_event" && hit.entity_id == event.id));
    search::verify(&db).unwrap();

    db.execute("DELETE FROM tasks WHERE id = ?1", [&task.id])
        .unwrap();
    let kept = fetch(&db, &event.id);
    assert_eq!(kept.task_id, None);
    assert_eq!(kept.area_id.as_deref(), Some(area_id.as_str()));
    let mut bad = new_event("X", timed("2027-01-13", "09:00", "10:00"), Value::Null);
    bad.task_id = Some(task.id.clone());
    assert_eq!(create(&mut db, bad, NOW).unwrap_err().field, Some("taskId"));

    assert!(delete(
        &mut db,
        request(json!({"id": event.id, "expectedRevision": kept.revision})),
        NOW
    )
    .unwrap());
    search::verify(&db).unwrap();
    assert!(!delete(
        &mut db,
        request(json!({"id": event.id, "expectedRevision": kept.revision})),
        NOW
    )
    .unwrap());
}

const SAMPLE: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//Synthetic//Test//EN\r
BEGIN:VTIMEZONE\r
TZID:America/New_York\r
BEGIN:STANDARD\r
DTSTART:19701101T020000\r
TZOFFSETFROM:-0400\r
TZOFFSETTO:-0500\r
END:STANDARD\r
END:VTIMEZONE\r
BEGIN:VEVENT\r
UID:lecture-1@example.test\r
SUMMARY:COMP 301 – Lecture\r
DESCRIPTION:Lecture: Consensus &\\n Replication\\, part 2\r
LOCATION:Sci Building 101\r
CATEGORIES:Classes\r
DTSTART;TZID=America/New_York:20270301T090000\r
DTEND;TZID=America/New_York:20270301T101500\r
RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20270324T130000Z\r
EXDATE;TZID=America/New_York:20270303T090000\r
BEGIN:VALARM\r
TRIGGER:-PT15M\r
SUMMARY:ignored alarm\r
END:VALARM\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:lecture-1@example.test\r
RECURRENCE-ID;TZID=America/New_York:20270308T090000\r
SUMMARY:COMP 301 – Guest lecture\r
DTSTART;TZID=America/New_York:20270308T110000\r
DTEND;TZID=America/New_York:20270308T120000\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:fair@example.test\r
SUMMARY:Career fair\r
DTSTART:20270304T150000Z\r
DURATION:PT2H\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:holiday@example.test\r
SUMMARY:Spring break\r
DTSTART;VALUE=DATE:20270315\r
DTEND;VALUE=DATE:20270320\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:monthly-weird@example.test\r
SUMMARY:Second Tuesday\r
DTSTART;TZID=Europe/Berlin:20270309T180000\r
DTEND;TZID=Europe/Berlin:20270309T190000\r
RRULE:FREQ=MONTHLY;BYDAY=2TU\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:gone@example.test\r
SUMMARY:Cancelled thing\r
STATUS:CANCELLED\r
DTSTART;VALUE=DATE:20270305\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:bad@example.test\r
SUMMARY:Broken\r
DTSTART:not-a-date\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:odd-zone@example.test\r
SUMMARY:Windows zone\r
DTSTART;TZID=Eastern Standard Time:20270305T080000\r
DTEND;TZID=Eastern Standard Time:20270305T083000\r
END:VEVENT\r
BEGIN:VTODO\r
UID:todo@example.test\r
SUMMARY:Ignored todo\r
END:VTODO\r
END:VCALENDAR\r
";

fn import_text(db: &mut Connection, content: &str) -> ics::ImportReport {
    ics::import(
        db,
        ics::IcsImport {
            content: content.into(),
            time_zone: TZ.into(),
        },
        NOW + 10,
    )
    .unwrap()
}

fn codes(report: &ics::ImportReport) -> Vec<String> {
    let mut codes: Vec<String> = report.notes.iter().map(|note| note.code.clone()).collect();
    codes.sort();
    codes
}

#[test]
fn imports_ics_with_zones_rules_exceptions_and_reports() {
    let (_temp, mut db) = setup();
    tasks::create_area(
        &mut db,
        request(json!({"id": id(), "name": "classes"})),
        NOW,
    )
    .unwrap();
    let report = import_text(&mut db, SAMPLE);
    assert_eq!(report.created, 5, "{report:?}");
    assert_eq!(report.updated, 0);
    assert_eq!(
        codes(&report),
        [
            "cancelled",
            "invalid_event",
            "todo",
            "unknown_time_zone",
            "unsupported_rule"
        ]
    );

    let march = range(&db, "2027-03-01", "2027-03-26");
    let lectures: Vec<Occurrence> = march
        .iter()
        .filter(|o| o.title.starts_with("COMP"))
        .cloned()
        .collect();
    assert_eq!(
        starts(&lectures),
        [
            "2027-03-01 09:00",
            "2027-03-08 11:00",
            "2027-03-10 09:00",
            "2027-03-15 09:00",
            "2027-03-17 09:00",
            "2027-03-22 09:00",
            "2027-03-24 09:00",
        ],
        "EXDATE removes 03-03, the override moves 03-08, UNTIL includes 03-24"
    );
    assert_eq!(lectures[1].title, "COMP 301 – Guest lecture");
    assert_eq!(
        lectures[0].notes,
        "Lecture: Consensus &\n Replication, part 2"
    );
    assert!(
        lectures[0].area_id.is_some(),
        "CATEGORIES matched the area by name"
    );
    let fair = march.iter().find(|o| o.title == "Career fair").unwrap();
    assert_eq!(
        fair.start_time.as_deref(),
        Some("10:00"),
        "UTC shown in the import zone"
    );
    assert_eq!(fair.end_ms.unwrap() - fair.start_ms.unwrap(), 2 * 3_600_000);
    let weird: Vec<_> = march
        .iter()
        .filter(|o| o.title == "Second Tuesday")
        .collect();
    assert_eq!(weird.len(), 1, "unsupported rule imports one occurrence");
    assert_eq!(weird[0].time_zone, "Europe/Berlin");
    assert!(!weird[0].recurring);
    assert!(march
        .iter()
        .any(|o| o.title == "Spring break" && o.end_date == "2027-03-20"));

    let again = import_text(&mut db, SAMPLE);
    assert_eq!((again.created, again.updated, again.unchanged), (0, 0, 5));
    let changed = SAMPLE.replace("SUMMARY:Career fair", "SUMMARY:Career fair (moved)");
    let updated = import_text(&mut db, &changed);
    assert_eq!(
        (updated.created, updated.updated, updated.unchanged),
        (0, 1, 4)
    );
    search::verify(&db).unwrap();

    for bad in ["", "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n", "garbage"] {
        let error = ics::import(
            &mut db,
            ics::IcsImport {
                content: bad.into(),
                time_zone: TZ.into(),
            },
            NOW,
        )
        .unwrap_err();
        assert_eq!(error.field, Some("content"));
    }
}

#[test]
fn export_import_export_round_trips() {
    let (_temp, mut db) = setup();
    let series = create_ok(
        &mut db,
        "Weekly, sync; notes",
        timed("2027-03-01", "09:00", "09:30"),
        json!({"frequency": "weekly", "byDay": ["MO", "TH"], "until": "2027-04-29"}),
    );
    move_event(
        &mut db,
        request(json!({
            "id": series.id, "expectedRevision": series.revision, "scope": "occurrence",
            "occurrenceDate": "2027-03-04", "timing": timed("2027-03-05", "13:00", "14:00"),
        })),
        NOW,
    )
    .unwrap();
    let current = fetch(&db, &series.id);
    delete(
        &mut db,
        request(json!({
            "id": series.id, "expectedRevision": current.revision, "scope": "occurrence",
            "occurrenceDate": "2027-03-15",
        })),
        NOW,
    )
    .unwrap();
    create_ok(
        &mut db,
        "Trip",
        all_day("2027-03-20", "2027-03-23"),
        Value::Null,
    );
    create_ok(
        &mut db,
        "Rent",
        all_day("2027-01-31", "2027-02-01"),
        json!({"frequency": "monthly", "count": 12}),
    );
    let task: tasks::NewTask =
        request(json!({"id": id(), "title": "Essay, draft", "dueDate": "2027-03-10"}));
    tasks::create(&mut db, task, NOW).unwrap();

    let exported = ics::export(
        &db,
        &ics::IcsExport {
            tasks: ics::TaskExport::Events,
        },
        NOW,
    )
    .unwrap();
    assert!(exported.starts_with("BEGIN:VCALENDAR\r\n"));
    assert!(exported.contains("BEGIN:VTIMEZONE\r\nTZID:America/New_York"));
    assert!(
        exported.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,TH;UNTIL=20270429T130000Z"),
        "{exported}"
    );
    assert!(exported.contains("EXDATE;TZID=America/New_York:20270315T090000"));
    assert!(exported.contains("RECURRENCE-ID;TZID=America/New_York:20270304T090000"));
    assert!(exported.contains("SUMMARY:Weekly\\, sync\\; notes"));
    assert!(exported.contains("SUMMARY:Due: Essay\\, draft"));
    assert!(exported.split("\r\n").all(|line| line.len() <= 75));
    let todos = ics::export(
        &db,
        &ics::IcsExport {
            tasks: ics::TaskExport::Todos,
        },
        NOW,
    )
    .unwrap();
    assert!(todos.contains("BEGIN:VTODO") && todos.contains("DUE;VALUE=DATE:20270310"));

    // Same profile: everything matches; task deadlines are not re-imported.
    let report = import_text(&mut db, &exported);
    assert_eq!(
        (report.created, report.updated, report.unchanged),
        (0, 0, 3),
        "{report:?}"
    );
    assert_eq!(codes(&report), ["task_deadline"]);

    // A fresh profile reproduces the same occurrences and the same export.
    let (_other_temp, mut other) = setup();
    let report = import_text(&mut other, &exported);
    assert_eq!(report.created, 3, "{report:?}");
    type Shape = (String, String, Option<i64>, Option<i64>, String);
    let shape = |list: &[Occurrence]| -> Vec<Shape> {
        list.iter()
            .map(|o| {
                (
                    o.event_id.clone(),
                    o.title.clone(),
                    o.start_ms,
                    o.end_ms,
                    o.start_date.clone(),
                )
            })
            .collect()
    };
    assert_eq!(
        shape(&range(&db, "2027-03-01", "2027-04-30")),
        shape(&range(&other, "2027-03-01", "2027-04-30"))
    );
    let strip = |text: &str| -> String {
        text.split("\r\n")
            .filter(|line| !line.starts_with("DTSTAMP") && !line.starts_with("LAST-MODIFIED"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let first = ics::export(&db, &ics::IcsExport::default(), NOW).unwrap();
    let second = ics::export(&other, &ics::IcsExport::default(), NOW).unwrap();
    assert_eq!(strip(&first), strip(&second));
    let again = import_text(&mut other, &second);
    assert_eq!((again.created, again.updated, again.unchanged), (0, 0, 3));
}

#[test]
fn series_edits_from_an_occurrence_shift_the_whole_series() {
    let (_temp, mut db) = setup();
    let event = create_ok(
        &mut db,
        "Lab",
        timed("2027-01-04", "13:00", "14:00"),
        json!({"frequency": "weekly", "byDay": ["MO"]}),
    );
    // Dragging the 2027-01-18 occurrence to Tuesday 14:00 with "all events".
    let moved = move_event(
        &mut db,
        request(json!({
            "id": event.id, "expectedRevision": event.revision, "scope": "series",
            "occurrenceDate": "2027-01-18", "timing": timed("2027-01-19", "14:00", "15:00"),
        })),
        NOW,
    )
    .unwrap()
    .event;
    assert_eq!(moved.start_date, "2027-01-05");
    assert_eq!(moved.start_time.as_deref(), Some("14:00"));
    assert_eq!(moved.recurrence.as_ref().unwrap().by_day, ["TU"]);
    let edited = edit(
        &mut db,
        edit_of(
            &moved,
            "series",
            Some("2027-01-12"),
            json!({"title": "Lab 2", "timing": timed("2027-01-12", "15:00", "16:00")}),
        ),
        NOW,
    )
    .unwrap()
    .event;
    assert_eq!(edited.start_date, "2027-01-05", "same day: start date kept");
    assert_eq!(edited.start_time.as_deref(), Some("15:00"));
}

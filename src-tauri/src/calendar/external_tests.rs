//! Contract coverage for file-backed external calendar sync. No providers or
//! account data are needed for the workflow.

use serde_json::json;
use uuid::Uuid;

use super::{
    delete, edit,
    external::{
        connect, preview, refresh, remove, set_enabled, sources, Changes, Connect, Refresh,
        RefreshResult, Remove, SetEnabled, Snapshot, Source,
    },
    get, ics, list, EventDelete, Occurrence, RangeQuery, Scope,
};
use crate::{db::Profile, recovery, search, ErrorCode};
use rusqlite::Connection;

const NOW: i64 = 1_800_000_000_000;
const ZONE: &str = "America/New_York";

fn connect_source(db: &mut Connection, label: &str) -> Source {
    connect(
        db,
        Connect {
            id: Uuid::new_v4().to_string(),
            name: label.into(),
            time_zone: ZONE.into(),
            confirmed: true,
        },
    )
    .unwrap()
}

fn event(uid: &str, date: &str, title: &str) -> String {
    format!("BEGIN:VEVENT\nUID:{uid}\nDTSTART;VALUE=DATE:{date}\nSUMMARY:{title}\nEND:VEVENT\n")
}

fn calendar(events: &str) -> String {
    format!("BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//Homebase tests//EN\n{events}END:VCALENDAR\n")
}

fn snapshot(source: &Source, content: String) -> Snapshot {
    Snapshot {
        id: source.id.clone(),
        expected_revision: source.revision,
        content,
    }
}

fn apply(db: &mut Connection, source: &Source, content: String, now_ms: i64) -> RefreshResult {
    refresh(
        db,
        Refresh {
            snapshot: snapshot(source, content),
            confirmed: true,
        },
        now_ms,
    )
    .unwrap()
}

fn occurrences(db: &Connection) -> Vec<Occurrence> {
    list(
        db,
        &RangeQuery {
            from: "2027-03-01".into(),
            to: "2027-04-01".into(),
            time_zone: ZONE.into(),
        },
    )
    .unwrap()
    .occurrences
}

#[test]
fn refresh_previews_then_applies_only_its_source_and_preserves_provider_identity() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let first = connect_source(&mut db, "Workshop");
    let second = connect_source(&mut db, "Personal");
    let third = connect_source(&mut db, "Disabled from Settings later");
    let calendar_id = Uuid::new_v4().to_string();
    let locally_owned = event(
        &format!("{calendar_id}@homebase.local"),
        "20270312",
        "Only in Homebase",
    );
    let imported = ics::import(
        &mut db,
        ics::IcsImport {
            content: calendar(&locally_owned),
            time_zone: ZONE.into(),
        },
        NOW,
    )
    .unwrap();
    assert_eq!(imported.created, 1);

    let initial = calendar(&format!(
        "{}{}",
        event("same-uid@example.test", "20270312", "Externally scheduled"),
        event("removed@example.test", "20270312", "Old external event")
    ));
    assert_eq!(
        preview(&db, &snapshot(&first, initial.clone()))
            .unwrap()
            .added,
        2
    );
    assert_eq!(occurrences(&db).len(), 1);
    assert_eq!(
        refresh(
            &mut db,
            Refresh {
                snapshot: snapshot(&first, initial.clone()),
                confirmed: false
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("confirmed")
    );
    let first = apply(&mut db, &first, initial, NOW).source;
    let second = apply(
        &mut db,
        &second,
        calendar(&event(
            "same-uid@example.test",
            "20270312",
            "Second provider",
        )),
        NOW,
    )
    .source;
    apply(
        &mut db,
        &third,
        calendar(&event(
            &format!("{calendar_id}@homebase.local"),
            "20270318",
            "Same UID as local",
        )),
        NOW,
    );
    let result = occurrences(&db);
    let tracked = result
        .iter()
        .find(|value| value.title == "Externally scheduled")
        .unwrap();
    let tracked_id = tracked.event_id.clone();
    assert_eq!(tracked.external_source.as_deref(), Some("Workshop"));
    assert_ne!(
        result
            .iter()
            .find(|value| value.title == "Second provider")
            .unwrap()
            .event_id,
        tracked_id
    );

    let updated = calendar(&event(
        "same-uid@example.test",
        "20270318",
        "Rescheduled externally",
    ));
    assert_eq!(
        preview(&db, &snapshot(&first, updated.clone())).unwrap(),
        Changes {
            added: 0,
            updated: 1,
            removed: 1,
            unchanged: 0
        }
    );
    let applied = apply(&mut db, &first, updated.clone(), NOW + 1);
    assert_eq!(applied.changes.updated, 1);
    assert_eq!(applied.source.last_synced_at, Some(NOW + 1));
    let refreshed = get(&db, &tracked_id).unwrap().unwrap();
    assert_eq!(refreshed.title, "Rescheduled externally");
    assert_eq!(refreshed.start_date, "2027-03-18");
    assert_eq!(
        preview(&db, &snapshot(&applied.source, updated))
            .unwrap()
            .unchanged,
        1
    );
    assert_eq!(
        preview(&db, &snapshot(&first, calendar("")))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let read_only_edit = json!({
        "id": refreshed.id, "title": "Must stay unchanged", "expectedRevision": refreshed.revision,
        "notes": "", "location": "",
        "scope": "series", "timing": { "allDay": true, "startDate": "2027-03-18", "endDate": "2027-03-19", "timeZone": ZONE }
    });
    let attempted = edit(
        &mut db,
        serde_json::from_value(read_only_edit).unwrap(),
        NOW + 2,
    )
    .unwrap_err();
    assert_eq!(attempted.code, ErrorCode::NotFound);
    assert!(!delete(
        &mut db,
        EventDelete {
            id: tracked_id,
            expected_revision: refreshed.revision,
            scope: Scope::Series,
            occurrence_date: None
        },
        NOW
    )
    .unwrap());
    assert_eq!(
        sources(&db)
            .unwrap()
            .iter()
            .find(|value| value.id == second.id)
            .unwrap()
            .event_count,
        1
    );
    let exported = ics::export(&db, &ics::IcsExport::default(), NOW).unwrap();
    assert!(exported.contains("Only in Homebase"));
    assert!(!exported.contains("Rescheduled externally"));
    assert!(!exported.contains("Same UID as local"));
    let results = search::search(
        &db,
        &search::SearchRequest {
            query: "Rescheduled externally".into(),
            limit: None,
        },
    )
    .unwrap();
    assert!(results.is_empty());
}

#[test]
fn failures_and_disabling_preserve_the_last_snapshot_and_restore_keeps_it() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let denied = connect(
        &mut db,
        Connect {
            id: Uuid::new_v4().to_string(),
            name: "Pending".into(),
            time_zone: ZONE.into(),
            confirmed: false,
        },
    )
    .unwrap_err();
    assert_eq!(denied.field, Some("confirmed"));
    assert!(sources(&db).unwrap().is_empty());

    let source_id = connect_source(&mut db, "Synthetic schedules");
    let valid = calendar(&event("original@example.test", "20270321", "Workshop"));
    let source = apply(&mut db, &source_id, valid.clone(), NOW).source;
    for (content, field) in [
        ("This isn't a calendar".into(), "content"),
        (calendar("METHOD:CANCEL\n"), "snapshot"),
        (
            calendar(&event("same", "20270230", "Malformed event")),
            "event",
        ),
        (
            calendar(&format!(
                "{}{}",
                event("same", "20270321", "One"),
                event("same", "20270322", "Two")
            )),
            "uid",
        ),
    ] {
        let error = refresh(
            &mut db,
            Refresh {
                snapshot: snapshot(&source, content),
                confirmed: true,
            },
            NOW + 1,
        )
        .unwrap_err();
        assert_eq!(error.field, Some(field));
    }
    assert_eq!(occurrences(&db).len(), 1);
    assert_eq!(sources(&db).unwrap()[0].last_synced_at, Some(NOW));

    let disabled = set_enabled(
        &mut db,
        SetEnabled {
            id: source.id.clone(),
            expected_revision: source.revision,
            enabled: false,
        },
    )
    .unwrap();
    assert_eq!(disabled.event_count, 1);
    assert!(occurrences(&db).is_empty());
    assert_eq!(
        preview(&db, &snapshot(&disabled, valid)).unwrap_err().code,
        ErrorCode::Permission
    );
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    let restored = set_enabled(
        &mut db,
        SetEnabled {
            id: disabled.id.clone(),
            expected_revision: disabled.revision,
            enabled: true,
        },
    )
    .unwrap();
    assert_eq!(occurrences(&db).len(), 1);
    assert!(remove(
        &mut db,
        Remove {
            id: restored.id,
            expected_revision: restored.revision,
            confirmed: true
        }
    )
    .unwrap());
    assert!(sources(&db).unwrap().is_empty());
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let mut db = profile.open().unwrap();
    let source = sources(&db).unwrap().remove(0);
    assert!(!source.enabled);
    let source = set_enabled(
        &mut db,
        SetEnabled {
            id: source.id,
            expected_revision: source.revision,
            enabled: true,
        },
    )
    .unwrap();
    let empty = apply(&mut db, &source, calendar(""), NOW + 2);
    assert_eq!(empty.changes.removed, 1);
    assert!(occurrences(&db).is_empty());
}

#[test]
fn repeating_snapshots_use_time_zone_and_original_occurrence_keys() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let source = connect_source(&mut db, "Weekly appointments");
    let original = calendar(concat!(
        "BEGIN:VEVENT\nUID:series@example.test\nSUMMARY:Standing time\n",
        "DTSTART;TZID=America/New_York:20270307T090000\nDTEND;TZID=America/New_York:20270307T100000\n",
        "RRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n",
        "BEGIN:VEVENT\nUID:series@example.test\nRECURRENCE-ID;TZID=America/New_York:20270314T090000\n",
        "DTSTART;TZID=America/New_York:20270314T110000\nDTEND;TZID=America/New_York:20270314T120000\n",
        "SUMMARY:Different time\nEND:VEVENT\n",
        "BEGIN:VEVENT\nUID:series@example.test\nRECURRENCE-ID;TZID=America/New_York:20270321T090000\n",
        "STATUS:CANCELLED\nEND:VEVENT\n"
    ));
    let applied = apply(&mut db, &source, original.clone(), NOW);
    let result = occurrences(&db);
    assert_eq!(result.len(), 3);
    assert_eq!(result[1].occurrence_date, "2027-03-14");
    assert_eq!(result[1].start_time.as_deref(), Some("11:00"));
    assert!(result[1].overridden);
    assert_eq!(result[2].start_time.as_deref(), Some("09:00"));
    let unsupported = original.replace("FREQ=WEEKLY", "FREQ=HOURLY");
    assert_eq!(
        preview(&db, &snapshot(&applied.source, unsupported))
            .unwrap_err()
            .field,
        Some("recurrence")
    );
    assert_eq!(occurrences(&db), result);
}

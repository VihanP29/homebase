use jiff::{civil::Date, tz::TimeZone, Timestamp};
use rusqlite::Connection;
use serde_json::{json, Value};

use super::*;
use crate::{capture::attachments, db::Profile, recovery};

const NOW: i64 = 1_798_000_000_000;
const TRIP: &str = "6b1c2d3e-4f5a-4b60-8c1d-2e3f4a5b6c01";
const BIRTHDAY: &str = "6b1c2d3e-4f5a-4b60-8c1d-2e3f4a5b6c02";
const PHOTO: &str = "6b1c2d3e-4f5a-4b60-8c1d-2e3f4a5b6c03";
const FILE: &str = "6b1c2d3e-4f5a-4b60-8c1d-2e3f4a5b6c04";
const LINK: &str = "6b1c2d3e-4f5a-4b60-8c1d-2e3f4a5b6c05";
const OTHER: &str = "6b1c2d3e-4f5a-4b60-8c1d-2e3f4a5b6c06";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";

fn isolated(test: impl FnOnce(&Profile, Connection)) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::lock(dir.path()).unwrap();
    let db = profile.open().unwrap();
    test(&profile, db);
}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn instant(value: &str) -> i64 {
    value.parse::<Timestamp>().unwrap().as_millisecond()
}

fn revision(id: &str, expected_revision: i64) -> Revisioned {
    Revisioned {
        id: id.into(),
        expected_revision,
    }
}

fn travel(id: &str) -> NewCountdown {
    decode(json!({
        "id": id, "title": "Trip to Lisbon", "kind": "travel", "date": "2027-03-14",
        "time": "09:30", "timezone": "Europe/Lisbon", "notes": "Gate opens an hour before"
    }))
}

fn link(id: &str, url: &str) -> NewLink {
    decode(json!({ "id": id, "title": "Docs", "url": url }))
}

fn photo(id: &str, file: &str) -> NewPhoto {
    decode(json!({ "id": id, "attachmentId": file, "caption": "Summer" }))
}

fn field<T: std::fmt::Debug>(result: Result<T>, expected: &str) {
    let error = result.unwrap_err();
    assert_eq!(error.code, ErrorCode::Validation);
    assert_eq!(error.field, Some(expected));
}

#[test]
fn countdown_writes_validate_and_revision_check() {
    isolated(|_, mut db| {
        let (created, inserted) = create_countdown(&mut db, travel(TRIP), NOW).unwrap();
        assert!(inserted);
        assert_eq!(
            create_countdown(&mut db, travel(TRIP), NOW).unwrap(),
            (created.clone(), false)
        );
        let mut different = travel(TRIP);
        different.notes.clear();
        assert_eq!(
            create_countdown(&mut db, different, NOW).unwrap_err().code,
            ErrorCode::Conflict
        );

        let mut invalid = travel(OTHER);
        invalid.date = "2027-02-29".into();
        field(create_countdown(&mut db, invalid, NOW), "date");
        let mut invalid = travel(OTHER);
        invalid.timezone = "Mars/Station".into();
        field(create_countdown(&mut db, invalid, NOW), "timezone");
        let mut invalid = travel(OTHER);
        invalid.time = Some("24:00".into());
        field(create_countdown(&mut db, invalid, NOW), "time");
        let mut invalid = travel(OTHER);
        invalid.repeats_yearly = true;
        field(create_countdown(&mut db, invalid, NOW), "repeatsYearly");

        let edit = decode(json!({
            "id": TRIP, "expectedRevision": 1, "title": "Morning departure", "kind": "travel",
            "date": created.date, "time": created.time, "timezone": created.timezone, "repeatsYearly": false, "notes": ""
        }));
        let (edited, changed) = edit_countdown(&mut db, edit, NOW + 1).unwrap();
        assert!(changed);
        assert_eq!(
            (edited.title.as_str(), edited.revision),
            ("Morning departure", 2)
        );
        assert_eq!(
            delete_countdown(&mut db, revision(TRIP, 1))
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );

        for (archived, expected_revision) in [(true, 2), (false, 3)] {
            let (row, changed) = archive_countdown(
                &mut db,
                ArchiveChange {
                    id: TRIP.into(),
                    expected_revision,
                    archived,
                },
                NOW + 2,
            )
            .unwrap();
            assert!(changed);
            assert_eq!(row.archived_at.is_some(), archived);
        }
        assert!(delete_countdown(&mut db, revision(TRIP, 4)).unwrap());
        assert!(!delete_countdown(&mut db, revision(TRIP, 4)).unwrap());
        assert!(overview(&db, NOW).unwrap().countdowns.is_empty());
    });
}

#[test]
fn birthdays_handle_leap_years_local_days_and_dst() {
    let birthday: Date = "1996-02-29".parse().unwrap();
    let la = TimeZone::get("America/Los_Angeles").unwrap();
    let now = instant("2027-03-01T01:00:00Z");
    let west = next_occurrence(birthday, None, &la, true, now).unwrap();
    assert_eq!(
        (west.date.as_str(), west.days_away, west.years),
        ("2027-02-28", 0, Some(31))
    );
    let utc = next_occurrence(birthday, None, &TimeZone::UTC, true, now).unwrap();
    assert_eq!(
        (utc.date.as_str(), utc.days_away, utc.years),
        ("2028-02-29", 365, Some(32))
    );

    let spring = "2027-03-14".parse().unwrap();
    let gap = next_occurrence(
        spring,
        Some("02:30".parse().unwrap()),
        &la,
        false,
        instant("2027-03-15T02:00:00Z"),
    )
    .unwrap();
    assert_eq!(gap.at, instant("2027-03-14T10:30:00Z"));
    assert!(!gap.passed);
    assert!(
        next_occurrence(spring, None, &la, false, instant("2027-03-15T08:00:00Z"))
            .unwrap()
            .passed
    );
}

#[test]
fn links_validate_order_and_import_retries() {
    isolated(|_, mut db| {
        let url = "https://example.com/docs";
        for invalid in [
            "file:///tmp/test",
            "ftp://example.com",
            "http://user:pw@example.com",
            "https://example.com/a b",
            "https://",
        ] {
            field(create_link(&mut db, link(LINK, invalid), NOW), "url");
        }
        let (one, changed) = create_link(&mut db, link(LINK, url), NOW).unwrap();
        assert!(changed);
        assert_eq!(
            create_link(&mut db, link(LINK, url), NOW).unwrap(),
            (one, false)
        );
        let (imported, changed) = import_links(
            &mut db,
            LinkImport {
                links: vec![
                    link(OTHER, "HTTPS://EXAMPLE.COM/docs"),
                    link(BIRTHDAY, "http://example.org/"),
                ],
            },
            NOW,
        )
        .unwrap();
        assert!(changed);
        assert_eq!(
            imported
                .iter()
                .map(|link| link.id.as_str())
                .collect::<Vec<_>>(),
            [LINK, BIRTHDAY]
        );
        assert!(
            !import_links(
                &mut db,
                LinkImport {
                    links: vec![link(OTHER, url)]
                },
                NOW
            )
            .unwrap()
            .1
        );

        let old = vec![LINK.into(), BIRTHDAY.into()];
        let new = vec![BIRTHDAY.into(), LINK.into()];
        assert!(reorder_links(
            &mut db,
            Reorder {
                ids: new.clone(),
                expected_ids: old.clone()
            }
        )
        .unwrap());
        assert_eq!(
            reorder_links(
                &mut db,
                Reorder {
                    ids: old.clone(),
                    expected_ids: old
                }
            )
            .unwrap_err()
            .code,
            ErrorCode::Conflict
        );
        field(
            reorder_links(
                &mut db,
                Reorder {
                    ids: vec![LINK.into(), LINK.into()],
                    expected_ids: new,
                },
            ),
            "ids",
        );

        let edit =
            decode(json!({ "id": LINK, "expectedRevision": 1, "title": "Manual", "url": url }));
        let (updated, changed) = edit_link(&mut db, edit, NOW + 1).unwrap();
        assert!(changed);
        assert_eq!((updated.title.as_str(), updated.revision), ("Manual", 2));
        assert!(delete_link(&mut db, revision(LINK, 2)).unwrap());
    });
}

#[test]
fn photos_validate_managed_images_and_restrict_attachment_deletion() {
    isolated(|_, mut db| {
        field(
            create_photo(&mut db, photo(PHOTO, FILE), NOW),
            "attachmentId",
        );
        attachments::store(&mut db, FILE, "beach.png", PNG, NOW).unwrap();
        attachments::store(&mut db, OTHER, "text.txt", b"plain text", NOW).unwrap();
        field(
            create_photo(&mut db, photo(PHOTO, OTHER), NOW),
            "attachmentId",
        );
        let (created, changed) = create_photo(&mut db, photo(PHOTO, FILE), NOW).unwrap();
        assert!(changed);
        assert_eq!(
            create_photo(&mut db, photo(PHOTO, FILE), NOW).unwrap(),
            (created, false)
        );
        field(
            create_photo(&mut db, photo(OTHER, FILE), NOW),
            "attachmentId",
        );
        let delete_attachment = "DELETE FROM attachments WHERE id = ?1";
        assert!(db.execute(delete_attachment, [FILE]).is_err());

        let edit = decode(json!({ "id": PHOTO, "expectedRevision": 1, "caption": "Summer trip" }));
        let (edited, changed) = edit_photo(&mut db, edit, NOW + 1).unwrap();
        assert!(changed);
        assert_eq!(edited.caption, "Summer trip");
        assert_eq!(
            delete_photo(&mut db, revision(PHOTO, 1)).unwrap_err().code,
            ErrorCode::Conflict
        );
        assert!(delete_photo(&mut db, revision(PHOTO, 2)).unwrap());
        assert_eq!(db.execute(delete_attachment, [FILE]).unwrap(), 1);
    });
}

#[test]
fn all_utility_rows_and_image_bytes_survive_backup_restore() {
    isolated(|profile, mut db| {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/fixtures/utilities.json"))
                .unwrap();
        attachments::store(&mut db, FILE, "beach.png", PNG, NOW).unwrap();
        create_photo(&mut db, photo(PHOTO, FILE), NOW).unwrap();
        create_countdown(&mut db, travel(TRIP), NOW).unwrap();
        create_countdown(
            &mut db,
            decode(json!({
                "id": BIRTHDAY, "title": "Sam", "kind": "birthday", "date": "1996-02-29",
                "timezone": "UTC", "repeatsYearly": true,
            })),
            NOW,
        )
        .unwrap();
        create_link(&mut db, link(LINK, "https://example.com/docs"), NOW).unwrap();
        let original = overview(&db, NOW).unwrap();
        let actual = serde_json::to_value(&original).unwrap();
        assert_eq!(actual["countdowns"][1], fixture["countdown"]);
        assert_eq!(actual["countdowns"][0], fixture["birthday"]);
        assert_eq!(actual["photos"][0], fixture["photo"]);
        assert_eq!(actual["links"][0], fixture["link"]);
        let backup = recovery::create_backup(&db, profile.root()).unwrap();
        assert_eq!(backup.attachments, 1);
        delete_countdown(&mut db, revision(TRIP, 1)).unwrap();
        delete_photo(&mut db, revision(PHOTO, 1)).unwrap();
        delete_link(&mut db, revision(LINK, 1)).unwrap();
        recovery::restore_backup(profile, db, &backup.id).unwrap();
        let reopened = profile.open().unwrap();
        assert_eq!(overview(&reopened, NOW).unwrap(), original);
        assert_eq!(attachments::read(&reopened, FILE).unwrap().1, PNG);
    });
}

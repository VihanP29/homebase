//! Capture, Inbox, standalone notes, managed attachments and the global
//! capture shortcut. Owner: Agent B. Migration: `006_capture.sql`.
//!
//! Every surface (Inbox workspace, Quick Capture window, widgets) goes through
//! these use cases so captures and notes have one authoritative record.

pub mod attachments;
pub mod convert;
pub mod inbox;
pub mod notes;
pub mod shortcut;
pub mod url;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppError, ErrorCode, Result};

pub use attachments::{Attachment, ManagedFile};
pub use convert::{Conversion, ConvertRequest, ConvertResult, Target};
pub use inbox::{CaptureResult, InboxItem, InboxOverview, NewCapture, Source, State};
pub use notes::Note;

pub(crate) const MAX_REVISION: i64 = 9_007_199_254_740_991;
/// Upper bound for one bulk request (selection in the Inbox workspace).
pub const MAX_BULK_ITEMS: usize = 500;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Privacy {
    #[default]
    Standard,
    Private,
}

impl Privacy {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Private => "private",
        }
    }

    pub(crate) fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "standard" => Ok(Self::Standard),
            "private" => Ok(Self::Private),
            _ => Err(rusqlite::Error::InvalidColumnType(
                0,
                "privacy".into(),
                rusqlite::types::Type::Text,
            )),
        }
    }
}

/// Identifies an item plus the revision the caller last saw.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revisioned {
    pub id: String,
    pub expected_revision: i64,
}

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid> {
    Uuid::parse_str(value)
        .ok()
        .filter(|id| id.hyphenated().to_string() == value)
        .ok_or(AppError::validation(field))
}

pub(crate) fn bump_guard(revision: i64) -> Result<()> {
    if revision >= MAX_REVISION {
        Err(AppError::new(ErrorCode::Unavailable))
    } else {
        Ok(())
    }
}

/// Validates a bulk selection: bounded, unique, well-formed ids.
pub(crate) fn bulk(items: &[Revisioned]) -> Result<()> {
    if items.is_empty() || items.len() > MAX_BULK_ITEMS {
        return Err(AppError::validation("items"));
    }
    let mut seen = std::collections::HashSet::new();
    for item in items {
        uuid(&item.id, "items")?;
        if !seen.insert(item.id.as_str()) {
            return Err(AppError::validation("items"));
        }
    }
    Ok(())
}

/// Truncates to at most `max` characters on a character boundary.
pub(crate) fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

/// A task list Quick Capture can route to (migration 003 tables).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListDestination {
    pub id: String,
    pub area_id: String,
    pub area_name: String,
    pub name: String,
}

/// What the Quick Capture window offers: active lists and existing tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Destinations {
    pub lists: Vec<ListDestination>,
    pub tags: Vec<crate::tags::Tag>,
}

pub fn destinations(connection: &Connection) -> Result<Destinations> {
    let mut statement = connection.prepare(
        "SELECT l.id, l.area_id, a.name, l.name FROM task_lists l JOIN areas a ON a.id = l.area_id
         WHERE l.archived_at IS NULL AND a.archived_at IS NULL
         ORDER BY a.sort_order, a.name, l.sort_order, l.name",
    )?;
    let lists = statement
        .query_map([], |row| {
            Ok(ListDestination {
                id: row.get(0)?,
                area_id: row.get(1)?,
                area_name: row.get(2)?,
                name: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Destinations {
        lists,
        tags: crate::tags::list(connection)?,
    })
}

/// Checks the schema `006_capture.sql` introduced. Called by
/// `db::validate_profile` for every profile at or above version 6.
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, relative_path, original_name, mime_type, byte_size, sha256, created_at
         FROM attachments LIMIT 0",
        "SELECT id, title, body, privacy, created_at, updated_at, archived_at, revision
         FROM notes LIMIT 0",
        "SELECT id, raw_text, original_url, attachment_id, source, captured_at, state, privacy,
                duplicate_key, updated_at, archived_at, revision FROM inbox_items LIMIT 0",
        "SELECT inbox_item_id, tag_id FROM inbox_item_tags LIMIT 0",
        "SELECT id, inbox_item_id, target_type, task_id, note_id, converted_at, operation_id
         FROM inbox_conversions LIMIT 0",
        "SELECT task_id, attachment_id, created_at FROM task_attachments LIMIT 0",
        "SELECT note_id, attachment_id, created_at FROM note_attachments LIMIT 0",
        "SELECT id, enabled, accelerator, updated_at, revision FROM shortcuts LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let shortcut: i64 = connection.query_row(
        "SELECT count(*) FROM shortcuts WHERE id = 'quick_capture'",
        [],
        |row| row.get(0),
    )?;
    if shortcut != 1 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod test_support {
    use rusqlite::Connection;
    use uuid::Uuid;

    use crate::{
        db::Profile,
        settings::{self, SettingsUpdate, Theme},
    };

    pub const NOW: i64 = 1_800_000_000_000;

    pub fn id() -> String {
        Uuid::new_v4().to_string()
    }

    pub fn count(db: &Connection, sql: &str) -> i64 {
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    pub fn open() -> (tempfile::TempDir, Profile, Connection) {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let db = profile.open().unwrap();
        (temp, profile, db)
    }

    pub fn record_activity(db: &mut Connection) {
        let revision = settings::read(db).unwrap().revision;
        settings::update(
            db,
            SettingsUpdate {
                theme: Theme::System,
                record_activity: true,
                expected_revision: revision,
            },
        )
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn schema_validates_and_rejects_missing_rows() {
        let (_temp, _profile, db) = open();
        validate_schema(&db).unwrap();
        let destinations = destinations(&db).unwrap();
        assert_eq!(destinations.lists[0].id, crate::tasks::DEFAULT_LIST_ID);
        db.execute("DELETE FROM shortcuts", []).unwrap();
        assert_eq!(
            validate_schema(&db).unwrap_err().code,
            ErrorCode::Unavailable
        );
    }

    #[test]
    fn schema_enforces_payload_and_one_target_checks() {
        let (_temp, _profile, db) = open();
        let item = id();
        let no_payload = db.execute(
            "INSERT INTO inbox_items (id, source, captured_at, updated_at) VALUES (?1, 'inbox', 1, 1)",
            [&item],
        );
        assert!(no_payload.is_err());
        db.execute(
            "INSERT INTO inbox_items (id, raw_text, source, captured_at, updated_at)
             VALUES (?1, 'x', 'inbox', 1, 1)",
            [&item],
        )
        .unwrap();
        let (task, note) = (id(), id());
        db.execute(
            "INSERT INTO tasks (id, list_id, title, created_at, updated_at) VALUES (?1, ?2, 't', 1, 1)",
            rusqlite::params![task, crate::tasks::DEFAULT_LIST_ID],
        )
        .unwrap();
        db.execute(
            "INSERT INTO notes (id, created_at, updated_at) VALUES (?1, 1, 1)",
            [&note],
        )
        .unwrap();
        let insert = |target: &str, task: Option<&str>, note: Option<&str>| {
            db.execute(
                "INSERT INTO inbox_conversions (id, inbox_item_id, target_type, task_id, note_id, converted_at, operation_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)",
                rusqlite::params![id(), item, target, task, note, id()],
            )
        };
        assert!(insert("note", Some(&task), Some(&note)).is_err());
        assert!(insert("task", None, Some(&note)).is_err());
        // A nulled target (later permanent delete) keeps the provenance row valid.
        insert("task", None, None).unwrap();
        assert!(insert("task", Some(&task), None).is_err(), "single use");
        let archived_without_time = db.execute(
            "UPDATE inbox_items SET state = 'archived' WHERE id = ?1",
            [&item],
        );
        assert!(archived_without_time.is_err());
        assert_eq!(truncate("héllo", 2), "hé");
    }

    #[test]
    fn upgrades_a_populated_v5_profile_without_losing_data() {
        let temp = tempfile::tempdir().unwrap();
        let profile = crate::db::Profile::lock(temp.path()).unwrap();
        let legacy = Connection::open(profile.database_path()).unwrap();
        for script in [
            include_str!("../../migrations/001_settings.sql"),
            include_str!("../../migrations/002_activity.sql"),
            include_str!("../../migrations/003_tasks.sql"),
            include_str!("../../migrations/004_shared.sql"),
            include_str!("../../migrations/005_task_details.sql"),
        ] {
            legacy.execute_batch(script).unwrap();
        }
        legacy.pragma_update(None, "user_version", 5).unwrap();
        legacy
            .pragma_update(None, "application_id", 0x484F_4D45)
            .unwrap();
        let task = id();
        legacy
            .execute(
                "INSERT INTO tasks (id, list_id, title, created_at, updated_at) VALUES (?1, ?2, 'Existing', 1, 1)",
                rusqlite::params![task, crate::tasks::DEFAULT_LIST_ID],
            )
            .unwrap();
        legacy
            .execute(
                "INSERT INTO tags (id, name, normalized_name, created_at) VALUES (?1, 'Home', 'home', 1)",
                [id()],
            )
            .unwrap();
        drop(legacy);

        let mut db = profile.open().unwrap();
        assert_eq!(
            crate::db::schema_version(&db).unwrap(),
            crate::db::SCHEMA_VERSION
        );
        assert_eq!(
            count(&db, "SELECT count(*) FROM tasks WHERE title = 'Existing'"),
            1
        );
        assert_eq!(
            std::fs::read_dir(profile.root().join("backups"))
                .unwrap()
                .count(),
            1
        );
        validate_schema(&db).unwrap();
        let saved = inbox::capture(
            &mut db,
            NewCapture {
                id: id(),
                text: Some("After upgrade".into()),
                url: None,
                attachment_id: None,
                source: Source::Inbox,
                privacy: Privacy::Standard,
                tags: vec!["home".into()],
                convert: None,
            },
            NOW,
        )
        .unwrap();
        assert_eq!(saved.item.tags[0].name, "Home", "existing tag reused");
        assert_eq!(
            shortcut::read(&db).unwrap().accelerator,
            shortcut::DEFAULT_ACCELERATOR
        );
    }

    fn keys(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }

    #[test]
    fn wire_shapes_match_the_shared_fixture() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../../../contracts/fixtures/capture.json")).unwrap();
        let new: NewCapture = serde_json::from_value(fixtures["newCapture"].clone()).unwrap();
        assert_eq!(new.source, Source::QuickCapture);
        for patch in fixtures["invalidNewCaptures"].as_array().unwrap() {
            let mut request = fixtures["newCapture"].clone();
            for (key, value) in patch.as_object().unwrap() {
                request[key] = value.clone();
            }
            assert!(
                serde_json::from_value::<NewCapture>(request).is_err(),
                "{patch}"
            );
        }
        let convert: ConvertRequest =
            serde_json::from_value(fixtures["convertRequest"].clone()).unwrap();
        assert_eq!(convert.target, Target::Note);
        for pair in fixtures["accelerators"].as_array().unwrap() {
            assert_eq!(
                shortcut::normalize_accelerator(pair[0].as_str().unwrap()).unwrap(),
                pair[1].as_str().unwrap()
            );
        }
        for bad in fixtures["invalidAccelerators"].as_array().unwrap() {
            assert!(shortcut::normalize_accelerator(bad.as_str().unwrap()).is_err());
        }

        let (_temp, _profile, mut db) = open();
        let file = id();
        attachments::store(&mut db, &file, "a.png", b"\x89PNG\r\n\x1a\n", NOW).unwrap();
        let saved = inbox::capture(
            &mut db,
            NewCapture {
                id: id(),
                attachment_id: Some(file),
                tags: vec!["Reading".into()],
                ..serde_json::from_value(fixtures["newCapture"].clone()).unwrap()
            },
            NOW,
        )
        .unwrap();
        let item = serde_json::to_value(&saved.item).unwrap();
        assert_eq!(keys(&item), keys(&fixtures["inboxItem"]));
        assert_eq!(
            keys(&item["conversion"]),
            keys(&fixtures["inboxItem"]["conversion"])
        );
        assert_eq!(keys(&item["attachment"]), keys(&fixtures["attachment"]));
        let task_id = saved.item.conversion.unwrap().task_id;
        assert!(task_id.is_some(), "fixture capture classifies as a task");
        let (note, _) = notes::create(
            &mut db,
            serde_json::from_value(serde_json::json!({ "id": id(), "body": "x" })).unwrap(),
            NOW,
        )
        .unwrap();
        assert_eq!(
            keys(&serde_json::to_value(note).unwrap()),
            keys(&fixtures["note"])
        );
        let status = serde_json::to_value(shortcut::read(&db).unwrap()).unwrap();
        for key in keys(&status) {
            assert!(fixtures["shortcutStatus"].get(&key).is_some());
        }
    }
}

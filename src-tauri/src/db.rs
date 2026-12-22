use std::{
    fs::{self, File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use crate::{recovery, settings, AppError, ErrorCode, Result};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_settings.sql"),
    include_str!("../migrations/002_activity.sql"),
    include_str!("../migrations/003_tasks.sql"),
    include_str!("../migrations/004_shared.sql"),
    include_str!("../migrations/005_task_details.sql"),
    include_str!("../migrations/006_capture.sql"),
    include_str!("../migrations/007_layout.sql"),
    include_str!("../migrations/008_search.sql"),
    include_str!("../migrations/009_schedule.sql"),
    include_str!("../migrations/010_calendar.sql"),
    include_str!("../migrations/011_planner.sql"),
    include_str!("../migrations/012_reminders.sql"),
    include_str!("../migrations/013_workspace.sql"),
    include_str!("../migrations/014_projects.sql"),
    include_str!("../migrations/015_boards.sql"),
    include_str!("../migrations/016_resources.sql"),
    include_str!("../migrations/017_m4_core.sql"),
    include_str!("../migrations/018_learning.sql"),
    include_str!("../migrations/019_explore.sql"),
    include_str!("../migrations/020_recommendations.sql"),
    include_str!("../migrations/021_library.sql"),
    include_str!("../migrations/022_m5_core.sql"),
    include_str!("../migrations/023_journal.sql"),
    include_str!("../migrations/024_timeline.sql"),
    include_str!("../migrations/025_reviews.sql"),
    include_str!("../migrations/026_goals.sql"),
    include_str!("../migrations/027_m6_core.sql"),
    include_str!("../migrations/028_finance.sql"),
    include_str!("../migrations/029_shopping.sql"),
    include_str!("../migrations/030_weather.sql"),
    include_str!("../migrations/031_utilities.sql"),
    include_str!("../migrations/032_m6_finalize.sql"),
    include_str!("../migrations/033_journal_rediscovery.sql"),
    include_str!("../migrations/034_external_calendars.sql"),
];
pub const SCHEMA_VERSION: u32 = 34;
pub const DATABASE_NAME: &str = "homebase.sqlite3";
const APPLICATION_ID: i64 = 0x484F4D45;

pub struct Profile {
    root: PathBuf,
    _lock: File,
}

impl Profile {
    pub fn lock(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(".profile.lock"))?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => AppError::busy(),
            TryLockError::Error(error) => error.into(),
        })?;
        Ok(Self {
            root: fs::canonicalize(root)?,
            _lock: lock,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn database_path(&self) -> PathBuf {
        self.root.join(DATABASE_NAME)
    }

    pub fn open(&self) -> Result<Connection> {
        let db_path = self.database_path();
        let mut connection = open_connection(&db_path, OpenFlags::default())?;
        let version = schema_version(&connection)?;
        if version > SCHEMA_VERSION {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
        if version == 0 {
            let objects: i64 = connection.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )?;
            if objects != 0 || application_id(&connection)? != 0 {
                return Err(AppError::new(ErrorCode::Unavailable));
            }
        } else {
            validate_profile(&connection, version)?;
        }

        connection.pragma_update(None, "journal_mode", "DELETE")?;
        let mode: String = connection.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        if mode != "delete" {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
        connection.pragma_update(None, "synchronous", "FULL")?;
        if version < SCHEMA_VERSION {
            if version > 0 {
                recovery::snapshot(&connection, &self.root.join("backups"), "upgrade")?;
            }
            apply_migrations(&mut connection, version)?;
        }
        // The search index is derived data: repair drift instead of refusing
        // to open (for example after an interrupted write or a restore).
        crate::search::repair_if_needed(&connection)?;
        Ok(connection)
    }
}

pub(crate) fn open_connection(path: &Path, flags: OpenFlags) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, flags)?;
    connection.busy_timeout(Duration::from_millis(500))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    let enabled: bool = connection.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    if !enabled {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(connection)
}

pub(crate) fn schema_version(connection: &Connection) -> Result<u32> {
    Ok(connection.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

fn application_id(connection: &Connection) -> Result<i64> {
    Ok(connection.pragma_query_value(None, "application_id", |row| row.get(0))?)
}

pub(crate) fn validate_profile(connection: &Connection, expected_version: u32) -> Result<()> {
    if schema_version(connection)? != expected_version
        || application_id(connection)? != APPLICATION_ID
    {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    settings::read(connection)?;
    if expected_version >= 2 {
        connection.prepare(
            "SELECT id, event_type, occurred_at, entity_type, entity_id, privacy,
                    metadata_json, hidden_at, operation_id FROM activity_events LIMIT 0",
        )?;
    }
    if expected_version >= 3 {
        // Only columns that exist at version 3: an older profile is validated
        // before its pending migrations run.
        connection.prepare(
            "SELECT id, list_id, title, notes, status, priority, due_date, planned_date,
                    completed_at, sort_order, created_at, updated_at, archived_at, revision
             FROM tasks LIMIT 0",
        )?;
        connection.prepare(
            "SELECT id, task_id, from_status, to_status, changed_at, operation_id
             FROM task_transitions LIMIT 0",
        )?;
    }
    // Each owning module checks the schema its migration introduced.
    if expected_version >= 4 {
        crate::tags::validate_schema(connection)?;
    }
    if expected_version >= 5 {
        crate::tasks::validate_details_schema(connection)?;
    }
    if expected_version >= 6 {
        crate::capture::validate_schema(connection)?;
    }
    if expected_version >= 7 {
        crate::layout::validate_schema(connection)?;
    }
    if expected_version >= 8 {
        crate::search::validate_schema(connection)?;
    }
    if expected_version >= 9 {
        crate::schedule::validate_schema(connection)?;
    }
    // M2 owners add their checks here: 10 calendar (E), 11 planner (F),
    // 12 recurrence and reminders (G).
    if expected_version >= 10 {
        crate::calendar::validate_schema(connection)?;
        crate::search::validate_triggers(connection, crate::search::CALENDAR_TRIGGERS)?;
    }
    if expected_version >= 11 {
        crate::planner::validate_schema(connection)?;
    }
    if expected_version >= 12 {
        crate::recurrence::validate_schema(connection)?;
        crate::reminders::validate_schema(connection)?;
    }
    if expected_version >= 13 {
        crate::workspace::validate_schema(connection)?;
    }
    // M3 owners add their checks here: 14 projects (H), 15 boards (I),
    // 16 resources (J).
    if expected_version >= 14 {
        crate::projects::validate_schema(connection)?;
    }
    if expected_version >= 15 {
        crate::boards::validate_schema(connection)?;
    }
    if expected_version >= 16 {
        crate::resources::validate_schema(connection)?;
    }
    if expected_version >= 17 {
        crate::workspace::validate_m4_schema(connection)?;
    }
    if expected_version >= 18 {
        crate::learning::validate_schema(connection)?;
    }
    // M4 owners add their checks here: 18 learning (K), 19 explore (L),
    // 20 recommendations (M), 21 library (N).
    if expected_version >= 19 {
        crate::explore::validate_schema(connection)?;
    }
    if expected_version >= 20 {
        crate::recommend::validate_schema(connection)?;
    }
    if expected_version >= 21 {
        crate::library::validate_schema(connection)?;
    }
    if expected_version >= 22 {
        crate::workspace::validate_m5_schema(connection)?;
    }
    // M5 owners add their checks here, in version order: 23 journal (O),
    // 24 timeline (P), 25 reviews (Q), 26 goals (R).
    if expected_version >= 23 {
        crate::journal::validate_schema(connection)?;
    }
    if expected_version >= 24 {
        crate::timeline::validate_schema(connection)?;
    }
    if expected_version >= 25 {
        crate::reviews::validate_schema(connection)?;
    }
    if expected_version >= 26 {
        crate::goals::validate_schema(connection)?;
    }
    if expected_version >= 27 {
        crate::workspace::validate_m6_schema(connection)?;
    }
    // ADR-056: before finalization, a checkpoint may have empty slots.
    if expected_version >= 28 && (expected_version >= 32 || slot_present(connection, 28)?) {
        crate::finance::validate_schema(connection)?;
    }
    if expected_version >= 29 && (expected_version >= 32 || slot_present(connection, 29)?) {
        crate::shopping::validate_schema(connection)?;
    }
    if expected_version >= 30 && (expected_version >= 32 || slot_present(connection, 30)?) {
        crate::weather::validate_schema(connection)?;
    }
    if expected_version >= 31 && (expected_version >= 32 || slot_present(connection, 31)?) {
        crate::utilities::validate_schema(connection)?;
    }
    if expected_version >= 33 {
        crate::recommend::validate_journal_rediscovery(connection)?;
    }
    if expected_version >= 34 {
        crate::calendar::external::validate_schema(connection)?;
    }
    validate_integrity(connection)
}

pub(crate) fn validate_integrity(connection: &Connection) -> Result<()> {
    let status: String =
        connection.pragma_query_value(None, "integrity_check", |row| row.get(0))?;
    let mut foreign_keys = connection.prepare("PRAGMA foreign_key_check")?;
    if status != "ok" || foreign_keys.query([])?.next()?.is_some() {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

// Each checkpoint applied either a whole additive slice or SELECT 1. Even
// one table means the slice is present and must pass its full schema guard.
fn slot_present(connection: &Connection, slot: u32) -> Result<bool> {
    let names: &[&str] = match slot {
        28 => &[
            "finance_state",
            "bill_anchors",
            "bill_payments",
            "savings_goals",
            "savings_contributions",
            "purchase_plans",
            "finance_import_batches",
            "finance_import_rows",
        ],
        29 => &[
            "shopping_purchases",
            "shopping_rediscovery",
            "shopping_inbox_conversions",
        ],
        30 => &["weather_settings", "weather_cache"],
        31 => &["countdowns", "utility_photos", "quick_links"],
        _ => return Err(AppError::new(ErrorCode::Unexpected)),
    };
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name IN (SELECT value FROM json_each(?1)))",
        [serde_json::to_string(names)?], |row| row.get(0),
    )?)
}

pub(crate) fn apply_migrations(connection: &mut Connection, from: u32) -> Result<()> {
    migrate(connection, from, MIGRATIONS)
}

fn migrate(connection: &mut Connection, from: u32, scripts: &[&str]) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let target = u32::try_from(scripts.len()).map_err(|_| AppError::new(ErrorCode::Unexpected))?;
    // Finalize placeholders in the same transaction as the ordinary
    // migration chain. Applies equally to opening and staged backup restore.
    if target >= 32 && (28..=31).contains(&from) {
        for slot in 28..=from {
            if !slot_present(&transaction, slot)? {
                transaction.execute_batch(scripts[slot as usize - 1])?;
            }
        }
    }
    for script in scripts.iter().skip(from as usize) {
        transaction.execute_batch(script)?;
    }
    transaction.pragma_update(None, "user_version", target)?;
    transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
    validate_profile(&transaction, target)?;
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn populated_m6_backup_restores_through_journal_rediscovery_migration() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = open_connection(&profile.database_path(), OpenFlags::default()).unwrap();
        migrate(&mut db, 0, &MIGRATIONS[..32]).unwrap();
        let resource = uuid::Uuid::new_v4().to_string();
        let feedback = uuid::Uuid::new_v4().to_string();
        db.execute(
            "INSERT INTO recommendation_excluded_categories VALUES ('video',1)",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO recommendation_feedback (id,entity_type,entity_id,kind,surface,occurred_at)
             VALUES (?1,'resource',?2,'hidden','rediscovery',1)",
            rusqlite::params![feedback, resource],
        ).unwrap();
        let archive = recovery::create_backup(&db, profile.root()).unwrap();
        drop(db);

        let upgraded = profile.open().unwrap();
        assert_eq!(schema_version(&upgraded).unwrap(), SCHEMA_VERSION);
        upgraded
            .execute("DELETE FROM recommendation_feedback", [])
            .unwrap();
        recovery::restore_backup(&profile, upgraded, &archive.id).unwrap();

        let restored = profile.open().unwrap();
        assert_eq!(
            crate::recommend::settings(&restored)
                .unwrap()
                .excluded_categories,
            [crate::recommend::Category::Video]
        );
        assert_eq!(
            crate::recommend::hidden(&restored).unwrap()[0]
                .entity
                .entity_id,
            resource
        );
        assert_eq!(
            restored
                .query_row("SELECT id FROM recommendation_feedback", [], |row| row
                    .get::<_, String>(
                    0
                ))
                .unwrap(),
            feedback
        );
    }

    #[test]
    fn m6_placeholder_checkpoints_upgrade_and_restore_without_resetting_data() {
        for weather_present in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let profile = Profile::lock(dir.path()).unwrap();
            let mut db = open_connection(&profile.database_path(), OpenFlags::default()).unwrap();
            let mut checkpoint = MIGRATIONS[..31].to_vec();
            checkpoint[27..].fill("SELECT 1;");
            if weather_present {
                checkpoint[29] = MIGRATIONS[29];
            }
            migrate(&mut db, 0, &checkpoint).unwrap();
            db.execute("UPDATE finance_settings SET default_currency='JPY'", [])
                .unwrap();
            if weather_present {
                db.execute("UPDATE weather_settings SET units='imperial'", [])
                    .unwrap();
            }
            let backup = recovery::create_backup(&db, profile.root()).unwrap();
            drop(db);
            let upgraded = profile.open().unwrap();
            assert_eq!(schema_version(&upgraded).unwrap(), SCHEMA_VERSION);
            upgraded
                .execute("UPDATE finance_settings SET default_currency='EUR'", [])
                .unwrap();
            recovery::restore_backup(&profile, upgraded, &backup.id).unwrap();
            let restored = profile.open().unwrap();
            validate_profile(&restored, SCHEMA_VERSION).unwrap();
            assert_eq!(
                crate::finance::read_settings(&restored)
                    .unwrap()
                    .default_currency,
                "JPY"
            );
            assert_eq!(
                crate::weather::settings(&restored).unwrap().units
                    == crate::weather::Units::Imperial,
                weather_present
            );
        }
    }

    #[test]
    fn incomplete_m6_slice_is_not_an_empty_checkpoint_slot() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&mut db, 0, &MIGRATIONS[..31]).unwrap();
        db.execute("DROP TABLE weather_cache", []).unwrap();
        assert!(validate_profile(&db, 31).is_err());
    }

    #[test]
    fn failed_migration_rolls_back_schema_and_version() {
        let mut connection = Connection::open_in_memory().unwrap();
        let scripts = [
            MIGRATIONS[0],
            "CREATE TABLE partial (id INTEGER); SELECT missing;",
        ];
        assert!(migrate(&mut connection, 0, &scripts).is_err());
        assert_eq!(schema_version(&connection).unwrap(), 0);
        let count: u32 = connection
            .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// Every released or shipped-to-dev schema version must validate as it
    /// is and then upgrade to the current version. Validation before an
    /// upgrade must only demand objects that version already has.
    #[test]
    fn every_older_version_validates_and_upgrades() {
        for version in 1..SCHEMA_VERSION {
            let temporary = tempfile::tempdir().unwrap();
            let profile = Profile::lock(temporary.path()).unwrap();
            let mut connection =
                open_connection(&profile.database_path(), OpenFlags::default()).unwrap();
            migrate(&mut connection, 0, &MIGRATIONS[..version as usize]).unwrap();
            validate_profile(&connection, version)
                .unwrap_or_else(|error| panic!("version {version} fails its own check: {error:?}"));
            drop(connection);
            let upgraded = profile
                .open()
                .unwrap_or_else(|error| panic!("upgrade from version {version} failed: {error:?}"));
            assert_eq!(schema_version(&upgraded).unwrap(), SCHEMA_VERSION);
        }
    }

    #[test]
    fn m5_core_keeps_journal_text_out_of_search_and_freezes_completed_reviews() {
        let temporary = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temporary.path()).unwrap();
        let connection = profile.open().unwrap();
        let id = |n: u8| format!("00000000-0000-4000-8000-0000000000{n:02}");
        connection
            .execute_batch(&format!(
                "INSERT INTO journal_entries (id, local_date, title, body, created_at, updated_at)
                     VALUES ('{}', '2026-12-14', 'Hard week', 'zanzibar feelings', 1, 1);
                 INSERT INTO journal_entries (id, local_date, title, body, privacy, created_at, updated_at)
                     VALUES ('{}', '2026-12-15', 'Shared plans', 'quokka notes', 'standard', 1, 1);
                 INSERT INTO goals (id, title, description, created_at, updated_at)
                     VALUES ('{}', 'Run a half marathon', 'Build up slowly', 1, 1);",
                id(1),
                id(2),
                id(3)
            ))
            .unwrap();
        let find = |text: &str| {
            crate::search::search(
                &connection,
                &crate::search::SearchRequest {
                    query: text.into(),
                    limit: None,
                },
            )
            .unwrap()
        };
        // Journal bodies never match, and a private entry's title is hidden.
        assert!(find("zanzibar").is_empty());
        assert!(find("quokka").is_empty());
        assert!(find("Hard").is_empty());
        let by_date = find("Journal");
        assert_eq!(
            by_date.len(),
            1,
            "only the private entry has the generic title"
        );
        assert_eq!(by_date[0].title, "Journal entry · 2026-12-14");
        assert!(by_date[0].snippet.is_none());
        let shared = find("Shared");
        assert_eq!(shared.len(), 1);
        assert!(shared[0].snippet.is_none());
        assert_eq!(find("marathon")[0].entity_type, "goal");

        // A completed review needs its snapshot; drafts are not searchable.
        let review = |state: &str, snapshot: &str| {
            connection.execute(
                &format!(
                    "INSERT INTO weekly_reviews (id, week_start, timezone, state, snapshot_json,
                         started_at, completed_at, updated_at)
                     VALUES ('{}', '2026-12-14', 'UTC', '{state}', {snapshot}, 1, {}, 1)",
                    id(4),
                    if state == "completed" { "2" } else { "NULL" }
                ),
                [],
            )
        };
        assert!(review("completed", "NULL").is_err());
        review("draft", "NULL").unwrap();
        assert!(find("Weekly").is_empty());
        connection
            .execute(
                "UPDATE weekly_reviews SET state = 'completed', snapshot_json = '{}',
                     completed_at = 2, updated_at = 2",
                [],
            )
            .unwrap();
        assert_eq!(find("Weekly")[0].title, "Weekly Reset · week of 2026-12-14");
    }

    #[test]
    fn upgrading_v16_boards_keeps_cards_containers_and_connectors() {
        // Migration 017 rebuilds board_items (ADR-045); nothing may be lost.
        let temporary = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temporary.path()).unwrap();
        let mut connection =
            open_connection(&profile.database_path(), OpenFlags::default()).unwrap();
        migrate(&mut connection, 0, &MIGRATIONS[..16]).unwrap();
        let id = |n: u8| format!("00000000-0000-4000-8000-0000000000{n:02}");
        let (board, task, group, card, other, connector) =
            (id(1), id(2), id(3), id(4), id(5), id(6));
        connection.execute_batch(&format!(
            "INSERT INTO boards (id, title, kind, created_at, updated_at) VALUES ('{board}', 'Ideas', 'space', 1, 1);
             INSERT INTO areas (id, name, sort_order, created_at, updated_at) VALUES ('{area}', 'Personal', 0, 1, 1);
             INSERT INTO task_lists (id, area_id, name, sort_order, created_at, updated_at) VALUES ('{list}', '{area}', 'Inbox', 0, 1, 1);
             INSERT INTO tasks (id, list_id, title, created_at, updated_at) VALUES ('{task}', '{list}', 'Write notes', 1, 1);
             INSERT INTO board_items (id, board_id, kind, x, y, width, height, created_at, updated_at, revision)
                 VALUES ('{group}', '{board}', 'group', 0, 0, 600, 400, 1, 1, 3);
             INSERT INTO board_items (id, board_id, kind, task_id, parent_item_id, x, y, width, height, z, created_at, updated_at, revision)
                 VALUES ('{card}', '{board}', 'task', '{task}', '{group}', 32, 48, 240, 96, 2, 1, 2, 5);
             INSERT INTO board_items (id, board_id, kind, content, x, y, width, height, created_at, updated_at)
                 VALUES ('{other}', '{board}', 'label', '{{\"text\":\"Later\"}}', 700, 0, 160, 48, 1, 1);
             INSERT INTO board_connectors (id, board_id, from_item_id, to_item_id, label, style, created_at, updated_at, revision)
                 VALUES ('{connector}', '{board}', '{card}', '{other}', 'next', 'dashed', 1, 1, 4);",
            area = id(7),
            list = id(8),
        ))
        .unwrap();
        drop(connection);

        let upgraded = profile.open().unwrap();
        assert_eq!(schema_version(&upgraded).unwrap(), SCHEMA_VERSION);
        let row: (String, Option<String>, Option<String>, i64, i64, i64, i64, i64, i64) = upgraded
            .query_row(
                "SELECT kind, task_id, parent_item_id, x, y, width, height, z, revision FROM board_items WHERE id = ?1",
                [&card],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "task".into(),
                Some(task.clone()),
                Some(group.clone()),
                32,
                48,
                240,
                96,
                2,
                5
            )
        );
        let items: i64 = upgraded
            .query_row("SELECT count(*) FROM board_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(items, 3);
        let link: (String, String, String, String, i64) = upgraded
            .query_row(
                "SELECT from_item_id, to_item_id, label, style, revision FROM board_connectors WHERE id = ?1",
                [&connector],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            link,
            (
                card.clone(),
                other.clone(),
                "next".into(),
                "dashed".into(),
                4
            )
        );
        // Foreign keys and the recreated rules still hold.
        assert!(upgraded
            .execute(&format!("DELETE FROM board_items WHERE id = '{other}'"), [])
            .is_ok());
        let left: i64 = upgraded
            .query_row("SELECT count(*) FROM board_connectors", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0, "connectors still cascade with their endpoint");
        assert!(
            upgraded
                .execute(
                    &format!(
                        "UPDATE board_items SET parent_item_id = '{card}' WHERE id = '{group}'"
                    ),
                    [],
                )
                .is_err(),
            "only containers hold items"
        );
        assert!(upgraded
            .execute(
                &format!("INSERT INTO board_items (id, board_id, kind, learning_topic_id, x, y, width, height, created_at, updated_at)
                          VALUES ('{x}', '{board}', 'task', NULL, 0, 0, 100, 50, 1, 1)", x = id(9)),
                [],
            )
            .is_ok());
        let stale: bool = upgraded
            .query_row("SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name LIKE '%m4_copy%' OR name = 'board_items_new')", [], |r| r.get(0))
            .unwrap();
        assert!(!stale, "no rebuild leftovers");
        let sql: String = upgraded
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE name = 'board_items'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            sql.contains("REFERENCES \"board_items\"") || sql.contains("REFERENCES board_items "),
            "self-reference renamed: {sql}"
        );
    }

    #[test]
    fn upgrades_populated_v1_and_preserves_settings() {
        let temporary = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temporary.path()).unwrap();
        let mut connection = Connection::open(profile.database_path()).unwrap();
        migrate(&mut connection, 0, &MIGRATIONS[..1]).unwrap();
        connection
            .execute("UPDATE settings SET revision = 7", [])
            .unwrap();
        drop(connection);
        let upgraded = profile.open().unwrap();
        assert_eq!(schema_version(&upgraded).unwrap(), SCHEMA_VERSION);
        assert_eq!(settings::read(&upgraded).unwrap().revision, 7);
        let backup_root = profile.root().join("backups");
        assert_eq!(fs::read_dir(&backup_root).unwrap().count(), 1);
        let upgrade_backup = fs::read_dir(backup_root)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        drop(upgraded);
        let mut changed = profile.open().unwrap();
        settings::update(
            &mut changed,
            settings::SettingsUpdate {
                theme: settings::Theme::Dark,
                record_activity: true,
                expected_revision: 7,
            },
        )
        .unwrap();
        drop(changed);
        recovery::restore_profile(&profile, &upgrade_backup, true).unwrap();
        assert_eq!(
            settings::read(&profile.open().unwrap()).unwrap().revision,
            7
        );
        assert_eq!(
            schema_version(&profile.open().unwrap()).unwrap(),
            SCHEMA_VERSION
        );
    }
}

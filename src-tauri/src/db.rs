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
];
pub const SCHEMA_VERSION: u32 = 16;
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

pub(crate) fn apply_migrations(connection: &mut Connection, from: u32) -> Result<()> {
    migrate(connection, from, MIGRATIONS)
}

fn migrate(connection: &mut Connection, from: u32, scripts: &[&str]) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let target = u32::try_from(scripts.len()).map_err(|_| AppError::new(ErrorCode::Unexpected))?;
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

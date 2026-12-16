use std::{fs, time::Duration};

use homebase::{
    db::{Profile, SCHEMA_VERSION},
    recovery,
    settings::{self, SettingsUpdate, Theme},
    ErrorCode,
};
use rusqlite::Connection;
use serde_json::{json, Value};

fn profile(temp: &tempfile::TempDir) -> Profile {
    Profile::lock(temp.path()).unwrap()
}

#[test]
fn preference_contract_survives_reopen_and_rejects_conflicts() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../contracts/fixtures/settings.json")).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    let mut db = profile.open().unwrap();
    assert_eq!(
        serde_json::to_value(settings::read(&db).unwrap()).unwrap(),
        fixtures["default"]
    );
    assert_eq!(
        db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .unwrap(),
        SCHEMA_VERSION
    );

    for invalid in fixtures["invalidUpdates"].as_array().unwrap() {
        if let Ok(update) = serde_json::from_value::<SettingsUpdate>(invalid.clone()) {
            assert_eq!(
                settings::update(&mut db, update).unwrap_err().code,
                ErrorCode::Validation
            );
        }
    }
    let (saved, changed) = settings::update(
        &mut db,
        serde_json::from_value(fixtures["update"].clone()).unwrap(),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(serde_json::to_value(saved).unwrap(), fixtures["updated"]);
    let conflict = settings::update(
        &mut db,
        serde_json::from_value(fixtures["update"].clone()).unwrap(),
    )
    .unwrap_err();
    assert_eq!(
        serde_json::to_value(conflict).unwrap(),
        fixtures["conflict"]
    );

    let (same, changed) = settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::Dark,
            record_activity: true,
            expected_revision: 1,
        },
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(same, saved);
    drop(db);
    assert_eq!(settings::read(&profile.open().unwrap()).unwrap(), saved);
}

#[test]
fn bundled_sqlite_supports_full_text_search() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE VIRTUAL TABLE search_probe USING fts5(body);
         INSERT INTO search_probe VALUES ('stored locally');",
        )
        .unwrap();
    let result: String = connection
        .query_row(
            "SELECT body FROM search_probe WHERE search_probe MATCH 'locally'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(result, "stored locally");
}

#[test]
fn refuses_locked_and_future_profiles() {
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    let mut db = profile.open().unwrap();
    assert!(matches!(Profile::lock(temp.path()), Err(error) if error.retryable));

    let connection = Connection::open(profile.database_path()).unwrap();
    connection.busy_timeout(Duration::from_millis(5)).unwrap();
    connection.execute_batch("BEGIN IMMEDIATE").unwrap();
    let error = settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::Dark,
            record_activity: false,
            expected_revision: 0,
        },
    )
    .unwrap_err();
    assert!(error.retryable);
    connection.execute_batch("ROLLBACK").unwrap();
    db.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    drop(db);
    assert!(profile.open().is_err());
    assert_eq!(
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .unwrap(),
        SCHEMA_VERSION + 1
    );
}

#[test]
fn staged_restore_preserves_old_generation_and_rejects_invalid_snapshot() {
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    let snapshot = recovery::snapshot_profile(&profile).unwrap();
    let mut db = profile.open().unwrap();
    settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::Dark,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();
    drop(db);

    assert_eq!(
        recovery::restore_profile(&profile, &snapshot, false)
            .unwrap_err()
            .code,
        ErrorCode::Permission
    );
    recovery::restore_profile(&profile, &snapshot, true).unwrap();
    assert_eq!(
        settings::read(&profile.open().unwrap())
            .unwrap()
            .preferences
            .theme,
        Theme::System
    );
    let previous = fs::read_dir(profile.root())
        .unwrap()
        .filter_map(std::result::Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("previous-"))
        .unwrap();
    assert_eq!(
        settings::read(&Connection::open(previous.path()).unwrap())
            .unwrap()
            .preferences
            .theme,
        Theme::Dark
    );

    let original = fs::read(snapshot.join("manifest.json")).unwrap();
    let mut manifest: Value = serde_json::from_slice(&original).unwrap();
    manifest["schemaVersion"] = json!(SCHEMA_VERSION + 1);
    fs::write(
        snapshot.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    assert!(recovery::restore_profile(&profile, &snapshot, true).is_err());
    fs::write(snapshot.join("manifest.json"), original).unwrap();
    fs::write(snapshot.join("homebase.sqlite3"), b"corrupt").unwrap();
    assert!(recovery::restore_profile(&profile, &snapshot, true).is_err());
    assert_eq!(
        settings::read(&profile.open().unwrap()).unwrap().revision,
        0
    );
}

#[test]
fn refuses_a_nonempty_unknown_schema() {
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    let connection = Connection::open(profile.database_path()).unwrap();
    connection
        .execute_batch("CREATE TABLE other_app (data TEXT); INSERT INTO other_app VALUES ('kept');")
        .unwrap();
    drop(connection);
    assert!(profile.open().is_err());
    let reopened = Connection::open(profile.database_path()).unwrap();
    let data: String = reopened
        .query_row("SELECT data FROM other_app", [], |row| row.get(0))
        .unwrap();
    assert_eq!(data, "kept");
}

#[test]
fn read_only_or_failed_write_preserves_revision() {
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    drop(profile.open().unwrap());
    let mut readonly = Connection::open_with_flags(
        profile.database_path(),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let update = || SettingsUpdate {
        theme: Theme::Light,
        record_activity: true,
        expected_revision: 0,
    };
    assert_eq!(
        settings::update(&mut readonly, update()).unwrap_err().code,
        ErrorCode::Unavailable
    );
    drop(readonly);

    let mut db = profile.open().unwrap();
    db.execute_batch(
        "CREATE TEMP TRIGGER fixture_reject BEFORE UPDATE ON settings
                      BEGIN SELECT RAISE(ABORT, 'synthetic write failure'); END;",
    )
    .unwrap();
    assert!(settings::update(&mut db, update()).is_err());
    assert_eq!(settings::read(&db).unwrap().revision, 0);
    assert_eq!(
        settings::read(&db).unwrap().preferences.theme,
        Theme::System
    );
}

#[test]
fn full_storage_rolls_back_settings_write_and_allows_retry() {
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    let mut db = profile.open().unwrap();
    db.execute_batch(
        "CREATE TABLE capacity_fixture (data BLOB);
         CREATE TEMP TRIGGER grow_fixture AFTER UPDATE ON settings
         BEGIN INSERT INTO capacity_fixture VALUES (zeroblob(1048576)); END;",
    )
    .unwrap();
    let pages: i64 = db
        .pragma_query_value(None, "page_count", |row| row.get(0))
        .unwrap();
    db.pragma_update(None, "max_page_count", pages).unwrap();
    let update = || SettingsUpdate {
        theme: Theme::Dark,
        record_activity: true,
        expected_revision: 0,
    };
    assert_eq!(
        settings::update(&mut db, update()).unwrap_err().code,
        ErrorCode::Unavailable
    );
    assert!(db.is_autocommit());
    assert_eq!(settings::read(&db).unwrap().revision, 0);
    assert_eq!(
        settings::read(&db).unwrap().preferences.theme,
        Theme::System
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM capacity_fixture", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    db.execute_batch("DROP TRIGGER grow_fixture").unwrap();
    let (updated, changed) = settings::update(&mut db, update()).unwrap();
    assert!(changed);
    drop(db);
    assert_eq!(settings::read(&profile.open().unwrap()).unwrap(), updated);
}

#[test]
fn uncommitted_write_child() {
    let Some(root) = std::env::var_os("HOMEBASE_TEST_CRASH_PROFILE") else {
        return;
    };
    let profile = Profile::lock(std::path::Path::new(&root)).unwrap();
    let connection = profile.open().unwrap();
    connection
        .execute_batch(
            "BEGIN IMMEDIATE;
         UPDATE settings SET revision = 9;
         CREATE TABLE crash_fixture (value BLOB);
         INSERT INTO crash_fixture VALUES (zeroblob(4194304));",
        )
        .unwrap();
    // Exit skips Rust destructors and leaves SQLite to recover the hot journal.
    std::process::exit(83);
}

#[test]
fn reopens_after_abrupt_exit_without_committing() {
    let temp = tempfile::tempdir().unwrap();
    {
        let profile = profile(&temp);
        drop(profile.open().unwrap());
    }
    let exit = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "uncommitted_write_child"])
        .env("HOMEBASE_TEST_CRASH_PROFILE", temp.path())
        .status()
        .unwrap();
    assert_eq!(exit.code(), Some(83));
    let profile = profile(&temp);
    let reopened = profile.open().unwrap();
    assert_eq!(settings::read(&reopened).unwrap().revision, 0);
    let count: i64 = reopened
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name = 'crash_fixture'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn task_contract_matches_shared_fixture() {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../contracts/fixtures/tasks.json")).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let profile = profile(&temp);
    let mut db = profile.open().unwrap();
    let new: homebase::tasks::NewTask =
        serde_json::from_value(fixtures["newTask"].clone()).unwrap();
    let (task, created) = homebase::tasks::create(&mut db, new, 1_800_000_000_000).unwrap();
    assert!(created);
    assert_eq!(serde_json::to_value(task).unwrap(), fixtures["task"]);
    let overview = serde_json::to_value(homebase::tasks::overview(&db).unwrap()).unwrap();
    assert_eq!(overview["tasks"][0], fixtures["task"]);
    assert_eq!(overview["lists"][0]["name"], json!("Tasks"));
    let mut unknown = fixtures["newTask"].clone();
    unknown["extra"] = json!(true);
    assert!(serde_json::from_value::<homebase::tasks::NewTask>(unknown).is_err());
    drop(db);
    // Persisted across reopen.
    let reopened = profile.open().unwrap();
    assert_eq!(homebase::tasks::overview(&reopened).unwrap().tasks.len(), 1);
}

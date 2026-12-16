use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{backup::Backup, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    db::{self, Profile, DATABASE_NAME, SCHEMA_VERSION},
    AppError, ErrorCode, Result,
};

const MANIFEST_NAME: &str = "manifest.json";
const MAX_MANIFEST: u64 = 4096;
// The M0 harness handles a single synthetic SQLite database.
const MAX_DATABASE: u64 = 256 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: u32,
    schema_version: u32,
    created_at_ms: u64,
    database: String,
    bytes: u64,
    sha256: String,
}

fn sync_directory(path: &Path) -> Result<()> {
    File::open(path)?.sync_all()?;
    Ok(())
}

fn regular_file(path: &Path, limit: u64) -> Result<u64> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(metadata.len())
}

fn checksum(path: &Path) -> Result<String> {
    let mut reader = File::open(path)?.take(MAX_DATABASE + 1);
    let mut hasher = Sha256::new();
    let mut buffer = [0; 16 * 1024];
    let mut bytes = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        hasher.update(&buffer[..read]);
    }
    if bytes > MAX_DATABASE {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub(crate) fn snapshot(source: &Connection, directory: &Path, kind: &str) -> Result<PathBuf> {
    fs::create_dir_all(directory)?;
    let staging = tempfile::tempdir_in(directory)?;
    let file = staging.path().join(DATABASE_NAME);
    let mut destination = db::open_connection(&file, OpenFlags::default())?;
    // Source is exclusively owned by the caller. One step bounds busy handling
    // by the connection timeout and cannot loop if the destination is locked.
    let status = Backup::new(source, &mut destination)?.step(-1)?;
    if !matches!(status, rusqlite::backup::StepResult::Done) {
        return Err(AppError::busy());
    }
    db::validate_integrity(&destination)?;
    let version = db::schema_version(&destination)?;
    drop(destination);
    File::open(&file)?.sync_all()?;
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    let manifest = Manifest {
        format: 1,
        schema_version: version,
        created_at_ms: elapsed.as_millis() as u64,
        database: DATABASE_NAME.to_owned(),
        bytes: regular_file(&file, MAX_DATABASE)?,
        sha256: checksum(&file)?,
    };
    let mut output = File::create(staging.path().join(MANIFEST_NAME))?;
    output.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    output.sync_all()?;
    sync_directory(staging.path())?;
    let target = directory.join(format!("{kind}-{}", Uuid::new_v4()));
    fs::rename(staging.path(), &target)?;
    sync_directory(directory)?;
    if let Some(parent) = directory.parent() {
        sync_directory(parent)?;
    }
    Ok(target)
}

pub fn snapshot_profile(profile: &Profile) -> Result<PathBuf> {
    let source = profile.open()?;
    snapshot(&source, &profile.root().join("backups"), "snapshot")
}

fn validate_staged(file: &Path, manifest: &Manifest) -> Result<()> {
    if manifest.bytes != regular_file(file, MAX_DATABASE)? || manifest.sha256 != checksum(file)? {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let connection = db::open_connection(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mode: String = connection.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
    if mode != "delete" {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    db::validate_profile(&connection, manifest.schema_version)
}

/// Replace a closed profile atomically with a verified SQLite file. The caller
/// owns the profile lock throughout. Both generations remain on the same volume.
pub fn restore_profile(profile: &Profile, backup: &Path, confirmed: bool) -> Result<()> {
    restore_with_checkpoints(profile, backup, confirmed, |_| {})
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplacementStage {
    PreviousSynced,
    ActiveReplaced,
}

fn restore_with_checkpoints(
    profile: &Profile,
    backup: &Path,
    confirmed: bool,
    checkpoint: impl Fn(ReplacementStage),
) -> Result<()> {
    if !confirmed {
        return Err(AppError::new(ErrorCode::Permission));
    }
    let manifest_path = backup.join(MANIFEST_NAME);
    regular_file(&manifest_path, MAX_MANIFEST)?;
    let manifest: Manifest =
        serde_json::from_reader(File::open(manifest_path)?.take(MAX_MANIFEST + 1))?;
    if manifest.format != 1
        || !(1..=SCHEMA_VERSION).contains(&manifest.schema_version)
        || manifest.database != DATABASE_NAME
        || manifest.bytes > MAX_DATABASE
    {
        return Err(AppError::new(ErrorCode::Unavailable));
    }

    let source = backup.join(DATABASE_NAME);
    regular_file(&source, MAX_DATABASE)?;
    let staging = tempfile::NamedTempFile::new_in(profile.root())?;
    let mut limited = File::open(source)?.take(MAX_DATABASE + 1);
    let mut destination = staging.as_file();
    std::io::copy(&mut limited, &mut destination)?;
    staging.as_file().sync_all()?;
    validate_staged(staging.path(), &manifest)?;
    if manifest.schema_version < SCHEMA_VERSION {
        let mut connection =
            db::open_connection(staging.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        db::apply_migrations(&mut connection, manifest.schema_version)?;
        db::validate_profile(&connection, SCHEMA_VERSION)?;
        drop(connection);
        staging.as_file().sync_all()?;
    }

    // Reopen the active file first so SQLite resolves any hot rollback journal.
    // No restore proceeds over an unsupported or invalid active profile.
    drop(profile.open()?);
    let active = profile.database_path();
    for suffix in ["-journal", "-wal", "-shm"] {
        if profile
            .root()
            .join(format!("{DATABASE_NAME}{suffix}"))
            .try_exists()?
        {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
    }
    let rollback = profile
        .root()
        .join(format!("previous-{}.sqlite3", Uuid::new_v4()));
    // A process can stop before replacing the active file. Keep the previous
    // generation independent so writes after restart cannot mutate the copy.
    let mut retained = tempfile::NamedTempFile::new_in(profile.root())?;
    std::io::copy(&mut File::open(&active)?, retained.as_file_mut())?;
    retained.as_file().sync_all()?;
    retained
        .persist_noclobber(&rollback)
        .map_err(|error| error.error)?;
    sync_directory(profile.root())?;
    checkpoint(ReplacementStage::PreviousSynced);
    fs::rename(staging.path(), &active)?;
    checkpoint(ReplacementStage::ActiveReplaced);
    let reopened = sync_directory(profile.root()).and_then(|()| profile.open());
    if let Err(error) = reopened {
        fs::rename(&rollback, &active)?;
        sync_directory(profile.root())?;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{self, SettingsUpdate, Theme};
    use std::process::Command;

    #[test]
    fn restore_interruption_child() {
        let Some(root) = std::env::var_os("HOMEBASE_TEST_RESTORE_ROOT") else {
            return;
        };
        let stop = match std::env::var("HOMEBASE_TEST_RESTORE_STOP")
            .unwrap()
            .as_str()
        {
            "before" => ReplacementStage::PreviousSynced,
            "after" => ReplacementStage::ActiveReplaced,
            _ => panic!("unknown restore checkpoint"),
        };
        let profile = Profile::lock(Path::new(&root)).unwrap();
        let backup = PathBuf::from(std::env::var_os("HOMEBASE_TEST_RESTORE_BACKUP").unwrap());
        restore_with_checkpoints(&profile, &backup, true, |stage| {
            if stage == stop {
                // Leave the files as they were at interruption, without Drop cleanup.
                std::process::exit(84);
            }
        })
        .unwrap();
        panic!("restore did not reach interruption checkpoint");
    }

    #[test]
    fn restart_preserves_complete_generations_around_restore_rename() {
        for (stop, expected) in [("before", Theme::Dark), ("after", Theme::System)] {
            let dir = tempfile::tempdir().unwrap();
            let backup = {
                let profile = Profile::lock(dir.path()).unwrap();
                let backup = snapshot_profile(&profile).unwrap();
                let mut connection = profile.open().unwrap();
                settings::update(
                    &mut connection,
                    SettingsUpdate {
                        theme: Theme::Dark,
                        record_activity: true,
                        expected_revision: 0,
                    },
                )
                .unwrap();
                backup
            };
            let exit = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "recovery::tests::restore_interruption_child"])
                .env("HOMEBASE_TEST_RESTORE_ROOT", dir.path())
                .env("HOMEBASE_TEST_RESTORE_STOP", stop)
                .env("HOMEBASE_TEST_RESTORE_BACKUP", &backup)
                .status()
                .unwrap();
            assert_eq!(exit.code(), Some(84), "{stop}");

            let profile = Profile::lock(dir.path()).unwrap();
            let mut active = profile.open().unwrap();
            let restored = settings::read(&active).unwrap();
            assert_eq!(restored.preferences.theme, expected, "{stop}");
            assert_eq!(restored.revision, u64::from(expected == Theme::Dark));
            assert_eq!(
                restored.preferences.record_activity,
                expected == Theme::Dark
            );
            settings::update(
                &mut active,
                SettingsUpdate {
                    theme: Theme::Light,
                    record_activity: false,
                    expected_revision: restored.revision,
                },
            )
            .unwrap();

            let previous = fs::read_dir(dir.path())
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("previous-")
                })
                .expect("previous generation");
            let previous =
                db::open_connection(&previous, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            db::validate_profile(&previous, SCHEMA_VERSION).unwrap();
            let previous = settings::read(&previous).unwrap();
            assert_eq!(previous.preferences.theme, Theme::Dark);
            assert!(previous.preferences.record_activity);
            assert_eq!(previous.revision, 1);
        }
    }
}

use std::{
    collections::BTreeMap,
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
// Format 2 lists every managed attachment, so it can exceed the M0 size.
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
pub const ATTACHMENTS_DIR: &str = "attachments";
const MAX_ATTACHMENT: u64 = 64 * 1024 * 1024;
const BACKUP_KINDS: &[&str] = &["snapshot", "upgrade", "manual", "pre-restore"];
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
    /// Managed files referenced by the database at snapshot time (format 2).
    #[serde(default)]
    attachments: Vec<FileEntry>,
    /// Referenced files that were absent or damaged when the snapshot ran.
    #[serde(default)]
    missing_attachments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileEntry {
    path: String,
    bytes: u64,
    sha256: String,
}

/// A backup as listed in Settings. `id` is the directory name inside the
/// profile's `backups/` folder; the webview never supplies a path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub kind: String,
    pub created_at_ms: u64,
    pub schema_version: u32,
    pub bytes: u64,
    pub attachments: u32,
    pub attachment_bytes: u64,
    pub missing_attachments: u32,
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
    checksum_limited(path, MAX_DATABASE)
}

fn checksum_limited(path: &Path, limit: u64) -> Result<String> {
    let mut reader = File::open(path)?.take(limit + 1);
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
    if bytes > limit {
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
    // Enumerate from the snapshot itself so files and records match.
    let referenced = referenced_attachments(&destination)?;
    drop(destination);
    File::open(&file)?.sync_all()?;
    let (attachments, missing_attachments) =
        copy_attachments(source_root(source)?, staging.path(), referenced)?;
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    let manifest = Manifest {
        format: 2,
        schema_version: version,
        created_at_ms: elapsed.as_millis() as u64,
        database: DATABASE_NAME.to_owned(),
        bytes: regular_file(&file, MAX_DATABASE)?,
        sha256: checksum(&file)?,
        attachments,
        missing_attachments,
    };
    let bytes = serde_json::to_vec_pretty(&manifest)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let mut output = File::create(staging.path().join(MANIFEST_NAME))?;
    output.write_all(&bytes)?;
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

/// Accepts only flat opaque names (no separators, no dot segments).
fn safe_attachment_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
}

fn source_root(connection: &Connection) -> Result<PathBuf> {
    connection
        .path()
        .and_then(|path| Path::new(path).parent().map(Path::to_path_buf))
        .ok_or(AppError::new(ErrorCode::Unavailable))
}

/// `(relative_path, byte_size, sha256)` for every managed attachment row.
/// Profiles from before migration 006 have none.
fn referenced_attachments(connection: &Connection) -> Result<Vec<FileEntry>> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'attachments')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(Vec::new());
    }
    let mut statement = connection.prepare(
        "SELECT relative_path, byte_size, sha256 FROM attachments ORDER BY relative_path",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(FileEntry {
                path: row.get(0)?,
                bytes: u64::try_from(row.get::<_, i64>(1)?).unwrap_or(u64::MAX),
                sha256: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if rows.iter().any(|entry| !safe_attachment_name(&entry.path)) {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(rows)
}

fn verified(path: &Path, entry: &FileEntry) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.len() == entry.bytes => {
            Ok(checksum_limited(path, MAX_ATTACHMENT)? == entry.sha256)
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Copies referenced files into the staged backup, verifying each against its
/// record. A missing or damaged file is listed instead of failing every backup.
fn copy_attachments(
    root: PathBuf,
    staging: &Path,
    referenced: Vec<FileEntry>,
) -> Result<(Vec<FileEntry>, Vec<String>)> {
    let (mut copied, mut missing) = (Vec::new(), Vec::new());
    if referenced.is_empty() {
        return Ok((copied, missing));
    }
    let target = staging.join(ATTACHMENTS_DIR);
    fs::create_dir_all(&target)?;
    for entry in referenced {
        let source = root.join(ATTACHMENTS_DIR).join(&entry.path);
        if entry.bytes > MAX_ATTACHMENT || !verified(&source, &entry)? {
            missing.push(entry.path);
            continue;
        }
        let destination = target.join(&entry.path);
        fs::copy(&source, &destination)?;
        File::open(&destination)?.sync_all()?;
        if !verified(&destination, &entry)? {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
        copied.push(entry);
    }
    sync_directory(&target)?;
    Ok((copied, missing))
}

/// Installs a backup's files into the live attachment folder before the
/// database swap, so every restored record finds its file. Files are immutable
/// and named by opaque id: an existing file must match, nothing is deleted.
fn install_attachments(profile: &Profile, backup: &Path, manifest: &Manifest) -> Result<()> {
    if manifest.attachments.is_empty() {
        return Ok(());
    }
    let live = profile.root().join(ATTACHMENTS_DIR);
    fs::create_dir_all(&live)?;
    for entry in &manifest.attachments {
        let source = backup.join(ATTACHMENTS_DIR).join(&entry.path);
        if !safe_attachment_name(&entry.path) || !verified(&source, entry)? {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
    }
    for entry in &manifest.attachments {
        let destination = live.join(&entry.path);
        if destination.try_exists()? {
            if verified(&destination, entry)? {
                continue;
            }
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let mut staged = tempfile::NamedTempFile::new_in(&live)?;
        let mut source =
            File::open(backup.join(ATTACHMENTS_DIR).join(&entry.path))?.take(entry.bytes + 1);
        std::io::copy(&mut source, staged.as_file_mut())?;
        if !verified(staged.path(), entry)? {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
        staged.as_file().sync_all()?;
        staged
            .persist_noclobber(&destination)
            .map_err(|error| error.error)?;
    }
    sync_directory(&live)
}

fn read_manifest(backup: &Path) -> Result<Manifest> {
    let manifest_path = backup.join(MANIFEST_NAME);
    regular_file(&manifest_path, MAX_MANIFEST)?;
    let manifest: Manifest =
        serde_json::from_reader(File::open(manifest_path)?.take(MAX_MANIFEST + 1))?;
    let paths_safe = manifest
        .attachments
        .iter()
        .all(|entry| safe_attachment_name(&entry.path) && entry.bytes <= MAX_ATTACHMENT);
    if !matches!(manifest.format, 1 | 2)
        || !(1..=SCHEMA_VERSION).contains(&manifest.schema_version)
        || manifest.database != DATABASE_NAME
        || manifest.bytes > MAX_DATABASE
        || !paths_safe
    {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(manifest)
}

fn info(id: String, manifest: &Manifest) -> BackupInfo {
    BackupInfo {
        kind: backup_kind(&id).unwrap_or("snapshot").to_owned(),
        created_at_ms: manifest.created_at_ms,
        schema_version: manifest.schema_version,
        bytes: manifest.bytes,
        attachments: manifest.attachments.len() as u32,
        attachment_bytes: manifest.attachments.iter().map(|entry| entry.bytes).sum(),
        missing_attachments: manifest.missing_attachments.len() as u32,
        id,
    }
}

/// Creates a user-requested backup of the open profile (database + files).
pub fn create_backup(connection: &Connection, root: &Path) -> Result<BackupInfo> {
    let path = snapshot(connection, &root.join("backups"), "manual")?;
    let id = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(AppError::new(ErrorCode::Unexpected))?
        .to_owned();
    Ok(info(id, &read_manifest(&path)?))
}

/// Readable backups, newest first. Unreadable folders are skipped.
pub fn list_backups(root: &Path) -> Result<Vec<BackupInfo>> {
    let directory = root.join("backups");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !entry.file_type()?.is_dir() || backup_kind(&name).is_none() {
            continue;
        }
        if let Ok(manifest) = read_manifest(&entry.path()) {
            backups.push(info(name, &manifest));
        }
    }
    backups.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms).then(a.id.cmp(&b.id)));
    Ok(backups)
}

/// `{kind}-{uuid}` folder names written by `snapshot`.
fn backup_kind(id: &str) -> Option<&'static str> {
    BACKUP_KINDS.iter().copied().find(|kind| {
        id.strip_prefix(kind)
            .and_then(|rest| rest.strip_prefix('-'))
            .and_then(|uuid| Uuid::parse_str(uuid).ok().map(|parsed| (parsed, uuid)))
            .is_some_and(|(parsed, uuid)| parsed.hyphenated().to_string() == uuid)
    })
}

/// Resolves a listed backup id to its folder, rejecting anything else.
pub fn backup_path(root: &Path, id: &str) -> Result<PathBuf> {
    if backup_kind(id).is_none() {
        return Err(AppError::validation("id"));
    }
    let path = root.join("backups").join(id);
    if !fs::symlink_metadata(&path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
    {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    Ok(path)
}

/// In-app restore. The caller holds the profile lock and hands over its only
/// connection. The current state is saved as a `pre-restore` backup first.
/// The caller reopens the profile afterwards whatever the result.
pub fn restore_backup(profile: &Profile, current: Connection, id: &str) -> Result<()> {
    let backup = backup_path(profile.root(), id)?;
    read_manifest(&backup)?;
    snapshot(&current, &profile.root().join("backups"), "pre-restore")?;
    drop(current);
    restore_profile(profile, &backup, true)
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
    db::validate_profile(&connection, manifest.schema_version)?;
    validate_attachment_inventory(&connection, manifest)
}

/// Every managed file in the snapshot must be accounted for exactly once.
/// A declared missing file is allowed so an honestly partial backup can
/// still recover its database and any surviving files.
fn validate_attachment_inventory(connection: &Connection, manifest: &Manifest) -> Result<()> {
    let mut inventory = BTreeMap::new();
    for (path, entry) in manifest
        .attachments
        .iter()
        .map(|entry| (entry.path.as_str(), Some(entry)))
        .chain(
            manifest
                .missing_attachments
                .iter()
                .map(|path| (path.as_str(), None)),
        )
    {
        if inventory.insert(path, entry).is_some() {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
    }
    for expected in referenced_attachments(connection)? {
        match inventory.remove(expected.path.as_str()) {
            Some(None) => {}
            Some(Some(entry)) if entry == &expected => {}
            _ => return Err(AppError::new(ErrorCode::Unavailable)),
        }
    }
    if !inventory.is_empty() {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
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
    let manifest = read_manifest(backup)?;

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

    install_attachments(profile, backup, &manifest)?;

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

    /// Registers a synthetic managed file in the migration 006 table.
    fn add_attachment(db: &Connection, root: &Path, name: &str, body: &[u8]) {
        let directory = root.join(ATTACHMENTS_DIR);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(name), body).unwrap();
        let digest = format!("{:x}", Sha256::digest(body));
        db.execute(
            "INSERT INTO attachments (id, relative_path, original_name, mime_type, byte_size, sha256, created_at)
             VALUES (?1, ?1, 'synthetic.txt', 'text/plain', ?2, ?3, 0)",
            rusqlite::params![name, body.len() as i64, digest],
        )
        .unwrap();
    }

    fn set_theme(db: &mut Connection, theme: Theme) {
        let revision = settings::read(db).unwrap().revision;
        settings::update(
            db,
            SettingsUpdate {
                theme,
                record_activity: false,
                expected_revision: revision,
            },
        )
        .unwrap();
    }

    #[test]
    fn backup_includes_attachments_and_in_app_restore_reinstalls_them() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::lock(dir.path()).unwrap();
        let mut db = profile.open().unwrap();
        add_attachment(
            &db,
            profile.root(),
            "6f1d2b40-3c4e-4c8b-9a51-0d2b7f1e9a10",
            b"synthetic image bytes",
        );
        set_theme(&mut db, Theme::Dark);
        let backup = create_backup(&db, profile.root()).unwrap();
        assert_eq!(
            (
                backup.kind.as_str(),
                backup.attachments,
                backup.missing_attachments
            ),
            ("manual", 1, 0)
        );
        assert_eq!(backup.attachment_bytes, 21);
        assert_eq!(list_backups(profile.root()).unwrap(), vec![backup.clone()]);

        // Later changes: the file disappears and the theme changes.
        fs::remove_file(
            profile
                .root()
                .join(ATTACHMENTS_DIR)
                .join("6f1d2b40-3c4e-4c8b-9a51-0d2b7f1e9a10"),
        )
        .unwrap();
        set_theme(&mut db, Theme::Light);
        restore_backup(&profile, db, &backup.id).unwrap();

        let db = profile.open().unwrap();
        assert_eq!(settings::read(&db).unwrap().preferences.theme, Theme::Dark);
        assert_eq!(
            fs::read(
                profile
                    .root()
                    .join(ATTACHMENTS_DIR)
                    .join("6f1d2b40-3c4e-4c8b-9a51-0d2b7f1e9a10")
            )
            .unwrap(),
            b"synthetic image bytes"
        );
        let kinds: Vec<_> = list_backups(profile.root())
            .unwrap()
            .into_iter()
            .map(|info| info.kind)
            .collect();
        assert!(kinds.contains(&"pre-restore".to_owned()), "{kinds:?}");
    }

    #[test]
    fn damaged_or_unsafe_backups_are_rejected_without_changing_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::lock(dir.path()).unwrap();
        let mut db = profile.open().unwrap();
        add_attachment(
            &db,
            profile.root(),
            "0b9e3c55-8f2a-4d61-b7c3-2e4f6a8d1c90",
            b"one",
        );
        let backup = create_backup(&db, profile.root()).unwrap();
        let folder = backup_path(profile.root(), &backup.id).unwrap();
        fs::write(
            folder
                .join(ATTACHMENTS_DIR)
                .join("0b9e3c55-8f2a-4d61-b7c3-2e4f6a8d1c90"),
            b"two",
        )
        .unwrap();
        set_theme(&mut db, Theme::Light);
        assert!(restore_backup(&profile, db, &backup.id).is_err());
        let db = profile.open().unwrap();
        assert_eq!(settings::read(&db).unwrap().preferences.theme, Theme::Light);

        for id in ["../backups", "manual-nope", "manual-../../x", ""] {
            assert!(backup_path(profile.root(), id).is_err(), "{id}");
        }
        // A missing live file is listed, not fatal.
        fs::remove_file(
            profile
                .root()
                .join(ATTACHMENTS_DIR)
                .join("0b9e3c55-8f2a-4d61-b7c3-2e4f6a8d1c90"),
        )
        .unwrap();
        let partial = create_backup(&db, profile.root()).unwrap();
        assert_eq!((partial.attachments, partial.missing_attachments), (0, 1));
        // Names that could leave the folder are never accepted (the schema
        // also requires the opaque id as the path).
        for name in ["../escape", "a/b", ".hidden", ""] {
            assert!(!safe_attachment_name(name), "{name}");
        }
    }

    #[test]
    fn restore_checks_the_attachment_inventory_against_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::lock(dir.path()).unwrap();
        let mut db = profile.open().unwrap();
        let name = "6f1d2b40-3c4e-4c8b-9a51-0d2b7f1e9a10";
        add_attachment(&db, profile.root(), name, b"synthetic file");
        set_theme(&mut db, Theme::Dark);
        let backup = create_backup(&db, profile.root()).unwrap();
        let folder = backup_path(profile.root(), &backup.id).unwrap();
        let manifest_path = folder.join(MANIFEST_NAME);
        let original = fs::read(&manifest_path).unwrap();

        set_theme(&mut db, Theme::Light);
        drop(db);
        let invalid_manifests: [fn(&mut Manifest); 4] = [
            |manifest| manifest.attachments.clear(),
            |manifest| manifest.attachments.push(manifest.attachments[0].clone()),
            |manifest| {
                manifest
                    .missing_attachments
                    .push(manifest.attachments[0].path.clone())
            },
            |manifest| manifest.attachments[0].bytes += 1,
        ];
        for invalid in invalid_manifests {
            let mut manifest: Manifest = serde_json::from_slice(&original).unwrap();
            invalid(&mut manifest);
            fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
            assert!(restore_profile(&profile, &folder, true).is_err());
            let db = profile.open().unwrap();
            assert_eq!(settings::read(&db).unwrap().preferences.theme, Theme::Light);
        }

        fs::remove_file(profile.root().join(ATTACHMENTS_DIR).join(name)).unwrap();
        let db = profile.open().unwrap();
        let partial = create_backup(&db, profile.root()).unwrap();
        assert_eq!((partial.attachments, partial.missing_attachments), (0, 1));
        restore_backup(&profile, db, &partial.id).unwrap();
    }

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

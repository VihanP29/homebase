//! Managed attachment storage. Files live in `<profile>/attachments/` under
//! their opaque attachment id. Caller-supplied names are display metadata
//! only; no supplied path is ever used for storage.
//!
//! Write order: temporary file, fsync, rename to the id, fsync the directory,
//! then commit the row. A crash between rename and commit leaves an unowned
//! file that startup cleanup removes after the safety window.

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::uuid;
use crate::{AppError, ErrorCode, Result};

pub const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_NAME_CHARS: usize = 255;
/// Unreferenced files and rows younger than this are never removed, so an
/// upload whose capture is still being composed survives cleanup.
pub const ORPHAN_SAFETY_MS: i64 = 24 * 60 * 60 * 1000;
pub const DIRECTORY: &str = "attachments";
const UPLOAD_PREFIX: &str = ".upload-";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub byte_size: i64,
    pub created_at: i64,
}

/// A managed file for backup: path relative to the attachment root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFile {
    pub relative_path: String,
    pub byte_size: i64,
    pub sha256: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CleanupReport {
    pub removed_rows: usize,
    pub removed_files: usize,
}

/// The attachment root for a profile directory (backup contract).
pub fn root_for_profile(profile_root: &Path) -> PathBuf {
    profile_root.join(DIRECTORY)
}

/// The attachment root next to the connection's database file.
pub fn root(connection: &Connection) -> Result<PathBuf> {
    let database = connection
        .path()
        .filter(|path| !path.is_empty())
        .ok_or(AppError::new(ErrorCode::Unavailable))?;
    let parent = Path::new(database)
        .parent()
        .ok_or(AppError::new(ErrorCode::Unavailable))?;
    Ok(root_for_profile(parent))
}

/// Every attachment row, referenced or pending, with its checksum (backup
/// contract). Paths are relative to [`root`].
pub fn managed_files(connection: &Connection) -> Result<Vec<ManagedFile>> {
    let mut statement = connection.prepare(
        "SELECT relative_path, byte_size, sha256 FROM attachments ORDER BY relative_path",
    )?;
    let files = statement
        .query_map([], |row| {
            Ok(ManagedFile {
                relative_path: row.get(0)?,
                byte_size: row.get(1)?,
                sha256: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(files)
}

/// Identifies content from its leading bytes. Anything not recognized is an
/// opaque binary; SVG and HTML are treated as text, never as renderable types.
pub fn sniff(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"%PDF-") {
        "application/pdf"
    } else if !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok() {
        "text/plain"
    } else {
        "application/octet-stream"
    }
}

/// Keeps only the final path component as a display name and strips control
/// characters. Never used to build a path.
pub fn display_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "Attachment".into()
    } else {
        super::truncate(trimmed, MAX_NAME_CHARS)
    }
}

const COLUMNS: &str = "id, original_name, mime_type, byte_size, created_at";

pub(crate) fn from_row(row: &Row<'_>, offset: usize) -> rusqlite::Result<Option<Attachment>> {
    let id: Option<String> = row.get(offset)?;
    id.map(|id| {
        Ok(Attachment {
            id,
            name: row.get(offset + 1)?,
            mime_type: row.get(offset + 2)?,
            byte_size: row.get(offset + 3)?,
            created_at: row.get(offset + 4)?,
        })
    })
    .transpose()
}

pub(crate) fn get(connection: &Connection, id: &str) -> Result<Option<Attachment>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM attachments WHERE id = ?1"),
            [id],
            |row| from_row(row, 0),
        )
        .optional()?
        .flatten())
}

pub(crate) fn require(
    connection: &Connection,
    id: &str,
    field: &'static str,
) -> Result<Attachment> {
    uuid(id, field)?;
    get(connection, id)?.ok_or(AppError::validation(field))
}

fn ensure_root(root: &Path) -> Result<()> {
    match fs::symlink_metadata(root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(AppError::new(ErrorCode::Unavailable)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(root)?;
        }
        Err(error) => return Err(error.into()),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn sync_directory(path: &Path) -> Result<()> {
    File::open(path)?.sync_all()?;
    Ok(())
}

fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Stores a user-initiated file (paste, drop or picker). The client supplies
/// the id so a retried upload returns the same attachment; the same id with
/// different content is a conflict. Returns `(attachment, created)`.
pub fn store(
    connection: &mut Connection,
    id: &str,
    name: &str,
    bytes: &[u8],
    now_ms: i64,
) -> Result<(Attachment, bool)> {
    uuid(id, "id")?;
    if bytes.is_empty() || bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(AppError::validation("file"));
    }
    let sha256 = checksum(bytes);
    if let Some(existing) = connection
        .query_row(
            "SELECT sha256 FROM attachments WHERE id = ?1",
            [id],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        return if existing == sha256 {
            Ok((require(connection, id, "id")?, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let name = display_name(name);
    let mime = sniff(bytes);
    let root = root(connection)?;
    ensure_root(&root)?;
    let final_path = root.join(id);
    let temporary = root.join(format!("{UPLOAD_PREFIX}{}", Uuid::new_v4()));
    let written = (|| -> Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &final_path)?;
        sync_directory(&root)
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    let committed = (|| -> Result<Attachment> {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(
            "INSERT INTO attachments (id, relative_path, original_name, mime_type, byte_size, sha256, created_at)
             VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, name, mime, bytes.len() as i64, sha256, now_ms],
        )?;
        let attachment = require(&transaction, id, "id")?;
        transaction.commit()?;
        Ok(attachment)
    })();
    match committed {
        Ok(attachment) => Ok((attachment, true)),
        Err(error) => {
            let _ = fs::remove_file(&final_path);
            Err(error)
        }
    }
}

/// Reads a managed file back, verifying its recorded size and checksum.
pub fn read(connection: &Connection, id: &str) -> Result<(Attachment, Vec<u8>)> {
    uuid(id, "id")?;
    let (relative, sha256): (String, String) = connection
        .query_row(
            "SELECT relative_path, sha256 FROM attachments WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    let attachment = require(connection, id, "id")?;
    uuid(&relative, "id")?;
    let path = root(connection)?.join(&relative);
    let metadata = fs::symlink_metadata(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => AppError::new(ErrorCode::NotFound),
        _ => error.into(),
    })?;
    if !metadata.is_file() || metadata.len() != attachment.byte_size as u64 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    File::open(&path)?
        .take(MAX_ATTACHMENT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if checksum(&bytes) != sha256 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok((attachment, bytes))
}

/// Removes attachment rows that nothing references and files that no row
/// owns, but only when older than `safety_ms`. Referenced files are never
/// touched, and only names Homebase writes (ids, upload temporaries) are
/// considered, so unrelated files in the folder survive.
pub fn cleanup_orphans(
    connection: &mut Connection,
    now_ms: i64,
    safety_ms: i64,
) -> Result<CleanupReport> {
    let cutoff = now_ms.saturating_sub(safety_ms);
    let root = root(connection)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let unreferenced = {
        let mut statement = transaction.prepare(
            "SELECT a.id, a.relative_path FROM attachments a
             WHERE a.created_at < ?1
               AND NOT EXISTS (SELECT 1 FROM inbox_items i WHERE i.attachment_id = a.id)
               AND NOT EXISTS (SELECT 1 FROM task_attachments t WHERE t.attachment_id = a.id)
               AND NOT EXISTS (SELECT 1 FROM note_attachments n WHERE n.attachment_id = a.id)
               -- M3 references (ADR-041): library files, project covers and
               -- board image or file cards keep their attachment.
               AND NOT EXISTS (SELECT 1 FROM resources r WHERE r.attachment_id = a.id)
               AND NOT EXISTS (SELECT 1 FROM projects p WHERE p.cover_attachment_id = a.id)
               AND NOT EXISTS (SELECT 1 FROM board_items b WHERE b.attachment_id = a.id)
               -- M4 (ADR-045): Explore item images.
               AND NOT EXISTS (SELECT 1 FROM explore_items e WHERE e.image_attachment_id = a.id)
               -- M5 (Agent O): journal entry attachments.
               AND NOT EXISTS (SELECT 1 FROM journal_entry_attachments j WHERE j.attachment_id = a.id)
               AND NOT EXISTS (SELECT 1 FROM utility_photos p WHERE p.attachment_id = a.id)",
        )?;
        let rows = statement
            .query_map([cutoff], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    for (id, _) in &unreferenced {
        transaction.execute("DELETE FROM attachments WHERE id = ?1", [id])?;
    }
    let owned: HashSet<String> = {
        let mut statement = transaction.prepare("SELECT relative_path FROM attachments")?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        rows
    };
    transaction.commit()?;

    let mut report = CleanupReport {
        removed_rows: unreferenced.len(),
        removed_files: 0,
    };
    for (_, relative) in &unreferenced {
        if uuid(relative, "file").is_ok() && fs::remove_file(root.join(relative)).is_ok() {
            report.removed_files += 1;
        }
    }
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(report),
        Err(error) => return Err(error.into()),
    };
    let cutoff_time = SystemTime::UNIX_EPOCH + Duration::from_millis(cutoff.max(0) as u64);
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let ours = name.starts_with(UPLOAD_PREFIX) || uuid(&name, "file").is_ok();
        if !ours || owned.contains(&name) {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path())?;
        let old = metadata
            .modified()
            .is_ok_and(|modified| modified < cutoff_time);
        if metadata.is_file() && old && fs::remove_file(entry.path()).is_ok() {
            report.removed_files += 1;
        }
    }
    if report.removed_files > 0 {
        sync_directory(&root)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000rest";

    #[test]
    fn stores_validates_and_reads_back_files() {
        let (_temp, profile, mut db) = open();
        assert_eq!(root(&db).unwrap(), root_for_profile(profile.root()));
        let file = id();
        assert_eq!(
            store(&mut db, &file, "a.png", &[], NOW).unwrap_err().field,
            Some("file")
        );
        let too_big = vec![b'a'; MAX_ATTACHMENT_BYTES + 1];
        assert_eq!(
            store(&mut db, &file, "a.txt", &too_big, NOW)
                .unwrap_err()
                .field,
            Some("file")
        );
        assert_eq!(
            store(&mut db, "../../etc/passwd", "x", PNG, NOW)
                .unwrap_err()
                .field,
            Some("id")
        );
        let (stored, created) =
            store(&mut db, &file, "../../Secret/\u{7}photo.png", PNG, NOW).unwrap();
        assert!(created);
        assert_eq!(stored.name, "photo.png");
        assert_eq!(stored.mime_type, "image/png");
        let path = root(&db).unwrap().join(&file);
        assert_eq!(fs::read(&path).unwrap(), PNG);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        // Retry after a lost reply returns the same row; other bytes conflict.
        assert!(!store(&mut db, &file, "other.png", PNG, NOW + 1).unwrap().1);
        assert_eq!(
            store(&mut db, &file, "a.txt", b"different", NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );
        let (read_back, bytes) = read(&db, &file).unwrap();
        assert_eq!((read_back, bytes.as_slice()), (stored.clone(), PNG));
        assert_eq!(
            managed_files(&db).unwrap(),
            vec![ManagedFile {
                relative_path: file.clone(),
                byte_size: PNG.len() as i64,
                sha256: checksum(PNG),
            }]
        );
        // Damage is detected rather than served.
        fs::write(&path, b"\x89PNG\r\n\x1a\n0000resT").unwrap();
        assert_eq!(read(&db, &file).unwrap_err().code, ErrorCode::Unavailable);
        fs::remove_file(&path).unwrap();
        assert_eq!(read(&db, &file).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(read(&db, &id()).unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn sniffs_content_and_cleans_names() {
        assert_eq!(sniff(b"\xFF\xD8\xFF\xE0"), "image/jpeg");
        assert_eq!(sniff(b"GIF89a.."), "image/gif");
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(sniff(b"%PDF-1.7"), "application/pdf");
        assert_eq!(sniff(b"<svg onload=alert(1)>"), "text/plain");
        assert_eq!(sniff(&[0, 159, 146, 150]), "application/octet-stream");
        assert_eq!(display_name("C:\\Users\\x\\report.pdf"), "report.pdf");
        assert_eq!(display_name("  "), "Attachment");
        assert_eq!(display_name("dir/.."), "Attachment");
        assert_eq!(display_name(&"é".repeat(300)).chars().count(), 255);
    }

    #[test]
    fn cleanup_removes_only_old_unowned_files_and_rows() {
        let (_temp, _profile, mut db) = open();
        // File ages come from the real clock, so this test uses it too.
        let now = i64::try_from(
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap();
        let old = now - 2 * ORPHAN_SAFETY_MS;
        let (referenced, pending_old, pending_new) = (id(), id(), id());
        store(&mut db, &referenced, "a.txt", b"kept", old).unwrap();
        store(&mut db, &pending_old, "b.txt", b"stale upload", old).unwrap();
        store(&mut db, &pending_new, "c.txt", b"fresh upload", now).unwrap();
        db.execute(
            "INSERT INTO inbox_items (id, attachment_id, source, captured_at, updated_at)
             VALUES (?1, ?2, 'drop', ?3, ?3)",
            params![id(), referenced, old],
        )
        .unwrap();
        let root = root(&db).unwrap();
        let stray = root.join(id());
        fs::write(&stray, b"crash between rename and commit").unwrap();
        fs::write(root.join(".upload-partial"), b"x").unwrap();
        fs::write(root.join("notes.txt"), b"not ours").unwrap();
        fs::create_dir(root.join(id())).unwrap();

        let report = cleanup_orphans(&mut db, now, ORPHAN_SAFETY_MS).unwrap();
        assert_eq!(
            report,
            CleanupReport {
                removed_rows: 1,
                removed_files: 1
            }
        );
        assert!(
            !root.join(&pending_old).exists(),
            "row and file go together"
        );
        assert!(stray.exists(), "recent stray file is kept");
        assert!(root.join(&referenced).exists() && root.join(&pending_new).exists());

        let later = now + 2 * ORPHAN_SAFETY_MS;
        let report = cleanup_orphans(&mut db, later, ORPHAN_SAFETY_MS).unwrap();
        assert_eq!(
            report,
            CleanupReport {
                removed_rows: 1,
                removed_files: 3
            },
            "pending upload ages out with the stray and partial files"
        );
        assert!(root.join(&referenced).exists());
        assert!(root.join("notes.txt").exists());
        assert_eq!(managed_files(&db).unwrap().len(), 1);
        assert_eq!(read(&db, &referenced).unwrap().1, b"kept");
    }

    #[test]
    fn cleanup_keeps_files_used_by_resources_covers_boards_and_explore() {
        let (_temp, _profile, mut db) = open();
        let now = i64::try_from(
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap();
        let old = now - 2 * ORPHAN_SAFETY_MS;
        let (library, cover, card) = (id(), id(), id());
        for (file, name) in [
            (&library, "paper.pdf"),
            (&cover, "cover.png"),
            (&card, "diagram.png"),
        ] {
            store(&mut db, file, name, b"%PDF-1.4 synthetic", old).unwrap();
        }
        let board = id();
        db.execute(
            "INSERT INTO boards (id, title, kind, created_at, updated_at) VALUES (?1, 'Board', 'project', ?2, ?2)",
            params![board, old],
        )
        .unwrap();
        db.execute(
            "INSERT INTO projects (id, name, board_id, cover_attachment_id, created_at, updated_at)
             VALUES (?1, 'Synthetic', ?2, ?3, ?4, ?4)",
            params![id(), board, cover, old],
        )
        .unwrap();
        db.execute(
            "INSERT INTO resources (id, kind, title, attachment_id, created_at, updated_at)
             VALUES (?1, 'file', 'Paper', ?2, ?3, ?3)",
            params![id(), library, old],
        )
        .unwrap();
        db.execute(
            "INSERT INTO board_items (id, board_id, kind, attachment_id, x, y, width, height, created_at, updated_at)
             VALUES (?1, ?2, 'attachment', ?3, 0, 0, 200, 160, ?4, ?4)",
            params![id(), board, card, old],
        )
        .unwrap();
        let image = id();
        store(
            &mut db,
            &image,
            "place.png",
            b"\x89PNG\r\n\x1a\nsynthetic",
            old,
        )
        .unwrap();
        db.execute(
            "INSERT INTO explore_items (id, title, category, image_attachment_id, created_at, updated_at)
             VALUES (?1, 'Somi Cafe', 'restaurant', ?2, ?3, ?3)",
            params![id(), image, old],
        )
        .unwrap();
        let photo = id();
        store(
            &mut db,
            &photo,
            "home.png",
            b"\x89PNG\r\n\x1a\nsynthetic",
            old,
        )
        .unwrap();
        db.execute(
            "INSERT INTO utility_photos (id,attachment_id,sort_order,created_at,updated_at) VALUES (?1,?2,0,?3,?3)",
            params![id(), photo, old],
        ).unwrap();
        let report = cleanup_orphans(&mut db, now, ORPHAN_SAFETY_MS).unwrap();
        assert_eq!(report.removed_rows, 0);
        assert_eq!(managed_files(&db).unwrap().len(), 5);
    }
}

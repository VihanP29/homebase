//! Explicit, local interchange projections. Backups use a separate format.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Write,
    path::Path,
};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{capture::attachments, db, AppError, ErrorCode, Result};

const MAX_RECORDS: u32 = 50_000;
const MAX_DATA_BYTES: usize = 32 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_RELATIONSHIPS: usize = 100_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Tasks,
    Journal,
    Transactions,
}

impl Scope {
    fn query(self) -> (&'static str, &'static str) {
        match self {
            Self::Tasks => (
                "SELECT count(*) FROM tasks WHERE archived_at IS NULL",
                "SELECT id, json_object('title',title,'status',status,'stage',stage,
                         'priority',priority,'dueDate',due_date,'plannedDate',planned_date,
                         'completedAtMs',completed_at)
                 FROM tasks WHERE archived_at IS NULL ORDER BY id",
            ),
            Self::Journal => (
                "SELECT count(*) FROM journal_entries WHERE archived_at IS NULL",
                "SELECT id, json_object('localDate',local_date,'entryType',entry_type,
                         'title',title,'body',body,'privacy',privacy,'mood',mood,'energy',energy)
                 FROM journal_entries WHERE archived_at IS NULL ORDER BY id",
            ),
            Self::Transactions => (
                "SELECT count(*) FROM transactions WHERE archived_at IS NULL",
                "SELECT id, json_object('localDate',local_date,'kind',kind,'currency',currency,
                         'amountMinor',cast(amount_minor AS TEXT),'description',description,'notes',notes)
                 FROM transactions WHERE archived_at IS NULL ORDER BY id",
            ),
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::Tasks => "task",
            Self::Journal => "journal_entry",
            Self::Transactions => "transaction",
        }
    }

    fn sensitive(self) -> bool {
        matches!(self, Self::Journal | Self::Transactions)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub scopes: Vec<Scope>,
    #[serde(default)]
    pub include_attachments: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Count {
    pub scope: Scope,
    pub records: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportRequest {
    pub selection: Selection,
    pub expected_preview: Preview,
    pub confirmed: bool,
    pub include_sensitive: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub directory: String,
    pub records: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preview {
    pub counts: Vec<Count>,
    pub files: u32,
    pub file_bytes: u64,
}

#[derive(Serialize)]
struct Endpoint {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
}

#[derive(Serialize)]
struct Relationship {
    kind: &'static str,
    from: Endpoint,
    to: Endpoint,
}

struct FileInfo {
    bytes: u64,
    sha256: String,
}

#[derive(Default)]
struct AttachmentSelection {
    files: BTreeMap<String, FileInfo>,
    links: Vec<Relationship>,
    bytes: u64,
}

fn attachments_selected(db: &Connection, selection: &Selection) -> Result<AttachmentSelection> {
    validated_scopes(selection)?;
    let mut included = AttachmentSelection::default();
    if !selection.include_attachments {
        return Ok(included);
    }
    if !selection
        .scopes
        .iter()
        .any(|scope| matches!(scope, Scope::Tasks | Scope::Journal))
    {
        return Err(AppError::validation("attachments"));
    }
    for scope in &selection.scopes {
        let (kind, sql) = match scope {
            Scope::Tasks => (
                "task_attachment",
                "SELECT t.id, a.id, a.byte_size, a.sha256
                 FROM tasks t JOIN task_attachments link ON link.task_id=t.id
                 JOIN attachments a ON a.id=link.attachment_id
                 WHERE t.archived_at IS NULL ORDER BY t.id, a.id",
            ),
            Scope::Journal => (
                "journal_attachment",
                "SELECT j.id, a.id, a.byte_size, a.sha256
                 FROM journal_entries j JOIN journal_entry_attachments link ON link.entry_id=j.id
                 JOIN attachments a ON a.id=link.attachment_id
                 WHERE j.archived_at IS NULL ORDER BY j.id, link.position, a.id",
            ),
            Scope::Transactions => continue,
        };
        let mut statement = db.prepare(sql)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            if included.links.len() >= MAX_RELATIONSHIPS {
                return Err(AppError::validation("attachments"));
            }
            let id: String = row.get(1)?;
            if !included.files.contains_key(&id) {
                let bytes = u64::from(row.get::<_, u32>(2)?);
                included.bytes += bytes;
                if included.bytes > MAX_FILE_BYTES || included.files.len() >= MAX_RECORDS as usize {
                    return Err(AppError::validation("attachments"));
                }
                included.files.insert(
                    id.clone(),
                    FileInfo {
                        bytes,
                        sha256: row.get(3)?,
                    },
                );
            }
            included.links.push(Relationship {
                kind,
                from: Endpoint {
                    kind: scope.kind(),
                    id: row.get(0)?,
                },
                to: Endpoint {
                    kind: "attachment",
                    id,
                },
            });
        }
    }
    Ok(included)
}

fn relationships(
    db: &Connection,
    selection: &Selection,
    mut links: Vec<Relationship>,
) -> Result<Vec<Relationship>> {
    if !selection.scopes.contains(&Scope::Tasks) {
        return Ok(links);
    }
    let pairs = [
        (
            "task_parent",
            "task",
            "SELECT c.id,p.id FROM tasks c JOIN tasks p ON p.id=c.parent_task_id
          WHERE c.archived_at IS NULL AND p.archived_at IS NULL ORDER BY c.id",
        ),
        (
            "task_dependency",
            "task",
            "SELECT t.id,p.id FROM task_dependencies d JOIN tasks t ON t.id=d.task_id
          JOIN tasks p ON p.id=d.depends_on_task_id
          WHERE t.archived_at IS NULL AND p.archived_at IS NULL ORDER BY t.id,p.id",
        ),
        (
            "journal_task",
            "journal_entry",
            "SELECT j.id,t.id FROM journal_entry_links l JOIN journal_entries j ON j.id=l.entry_id
          JOIN tasks t ON t.id=l.task_id
          WHERE j.archived_at IS NULL AND t.archived_at IS NULL ORDER BY j.id,l.position,t.id",
        ),
    ];
    for (kind, from, sql) in pairs {
        if from == "journal_entry" && !selection.scopes.contains(&Scope::Journal) {
            continue;
        }
        let mut statement = db.prepare(sql)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            if links.len() >= MAX_RELATIONSHIPS {
                return Err(AppError::validation("scopes"));
            }
            links.push(Relationship {
                kind,
                from: Endpoint {
                    kind: from,
                    id: row.get(0)?,
                },
                to: Endpoint {
                    kind: "task",
                    id: row.get(1)?,
                },
            });
        }
    }
    Ok(links)
}

pub fn preview(connection: &Connection, selection: &Selection) -> Result<Preview> {
    let selected_files = attachments_selected(connection, selection)?;
    count_preview(connection, selection, &selected_files)
}

fn validated_scopes(selection: &Selection) -> Result<BTreeSet<Scope>> {
    let scopes: BTreeSet<_> = selection.scopes.iter().copied().collect();
    if scopes.is_empty() || scopes.len() != selection.scopes.len() {
        return Err(AppError::validation("scopes"));
    }
    Ok(scopes)
}

fn count_preview(
    connection: &Connection,
    selection: &Selection,
    attachments: &AttachmentSelection,
) -> Result<Preview> {
    let scopes = validated_scopes(selection)?;
    let mut counts = Vec::with_capacity(scopes.len());
    let mut total = attachments.files.len() as u64;
    for scope in scopes {
        let records: u32 = connection.query_row(scope.query().0, [], |row| row.get(0))?;
        total += u64::from(records);
        if total > u64::from(MAX_RECORDS) {
            return Err(AppError::validation("scopes"));
        }
        counts.push(Count { scope, records });
    }
    Ok(Preview {
        counts,
        files: attachments.files.len() as u32,
        file_bytes: attachments.bytes,
    })
}

pub fn write(
    connection: &mut Connection,
    exports: &Path,
    request: &ExportRequest,
    now_ms: i64,
) -> Result<Exported> {
    if !request.confirmed
        || ((request.selection.include_attachments
            || request
                .selection
                .scopes
                .iter()
                .any(|scope| scope.sensitive()))
            && !request.include_sensitive)
    {
        return Err(AppError::new(ErrorCode::Permission));
    }
    let transaction = connection.transaction()?;
    let selected_files = attachments_selected(&transaction, &request.selection)?;
    let preview = count_preview(&transaction, &request.selection, &selected_files)?;
    if preview != request.expected_preview {
        return Err(AppError::new(ErrorCode::Conflict));
    }

    let links = relationships(&transaction, &request.selection, selected_files.links)?;
    fs::create_dir_all(exports)?;
    let staging = tempfile::tempdir_in(exports)?;
    let mut data = File::create(staging.path().join("data.json"))?;
    let header = json!({
        "format": "homebase.portable-export", "version": 1, "exportedAtMs": now_ms,
        "sourceSchemaVersion": db::schema_version(&transaction)?,
        "relationships": links, "attachmentManifest": "attachments.json"
    });
    let prefix = serde_json::to_vec(&header)?;
    data.write_all(&prefix[..prefix.len() - 1])?;
    data.write_all(b",\"records\":[")?;
    let mut written = prefix.len() + 16;
    let mut records = 0;
    for Count { scope, .. } in preview.counts {
        let mut statement = transaction.prepare(scope.query().1)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let payload: String = row.get(1)?;
            let payload: Value = serde_json::from_str(&payload)?;
            write_record(
                &mut data,
                &mut written,
                &mut records,
                json!({
                    "type": scope.kind(), "id": id, "version": 1, "data": payload
                }),
            )?;
        }
    }

    let mut manifest = Vec::with_capacity(selected_files.files.len());
    if !selected_files.files.is_empty() {
        fs::create_dir(staging.path().join("files"))?;
    }
    for (id, info) in selected_files.files {
        let (attachment, bytes) = attachments::read(&transaction, &id).map_err(|error| {
            if error.code == ErrorCode::NotFound || error.code == ErrorCode::Unavailable {
                AppError::validation("attachmentFile")
            } else {
                error
            }
        })?;
        let path = format!("files/{id}");
        let mut file = File::create(staging.path().join(&path))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        manifest.push(
            json!({ "id": id, "path": path, "byteLength": info.bytes, "sha256": info.sha256 }),
        );
        write_record(
            &mut data,
            &mut written,
            &mut records,
            json!({
                "type": "attachment", "id": id, "version": 1,
                "data": { "name": attachment.name, "mimeType": attachment.mime_type }
            }),
        )?;
    }
    if !manifest.is_empty() {
        File::open(staging.path().join("files"))?.sync_all()?;
    }
    data.write_all(b"]}\n")?;
    data.sync_all()?;
    let mut attachments = File::create(staging.path().join("attachments.json"))?;
    let bytes = serde_json::to_vec(&json!({
        "format": "homebase.attachment-manifest", "version": 1, "files": manifest
    }))?;
    attachments.write_all(&bytes)?;
    attachments.sync_all()?;
    File::open(staging.path())?.sync_all()?;
    transaction.commit()?;

    let directory = format!("export-{}", Uuid::new_v4());
    fs::rename(staging.path(), exports.join(&directory))?;
    File::open(exports)?.sync_all()?;
    Ok(Exported { directory, records })
}

fn write_record(
    file: &mut File,
    written: &mut usize,
    records: &mut u32,
    record: Value,
) -> Result<()> {
    let bytes = serde_json::to_vec(&record)?;
    *written += bytes.len() + 1;
    if *written > MAX_DATA_BYTES {
        return Err(AppError::validation("scopes"));
    }
    if *records > 0 {
        file.write_all(b",")?;
    }
    file.write_all(&bytes)?;
    *records += 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_verified_shared_files_and_links_between_selected_records() {
        let temp = tempfile::tempdir().unwrap();
        let profile = db::Profile::lock(&temp.path().join("profile")).unwrap();
        let mut db = profile.open().unwrap();
        let parent = Uuid::new_v4().to_string();
        let child = Uuid::new_v4().to_string();
        let archived = Uuid::new_v4().to_string();
        let journal = Uuid::new_v4().to_string();
        for (id, parent, archived_at) in [
            (&parent, None, None),
            (&child, Some(&parent), None),
            (&archived, None, Some(2i64)),
        ] {
            db.execute(
                "INSERT INTO tasks (id,list_id,title,parent_task_id,archived_at,created_at,updated_at)
                 VALUES (?1,?2,'Synthetic task',?3,?4,1,1)",
                rusqlite::params![id, crate::tasks::DEFAULT_LIST_ID, parent, archived_at],
            ).unwrap();
        }
        db.execute(
            "INSERT INTO task_dependencies VALUES (?1,?2,1)",
            [&child, &archived],
        )
        .unwrap();
        db.execute(
            "INSERT INTO journal_entries (id,local_date,body,created_at,updated_at)
             VALUES (?1,'2027-01-15','Private entry',1,1)",
            [&journal],
        )
        .unwrap();
        db.execute(
            "INSERT INTO journal_entry_links (id,entry_id,target_type,target_id,task_id,position,created_at)
             VALUES (?1,?2,'task',?3,?3,0,1)",
            [&Uuid::new_v4().to_string(), &journal, &child],
        ).unwrap();
        let shared = Uuid::new_v4().to_string();
        let journal_only = Uuid::new_v4().to_string();
        attachments::store(&mut db, &shared, "shared.txt", b"shared", 1).unwrap();
        attachments::store(&mut db, &journal_only, "journal.txt", b"private file", 1).unwrap();
        db.execute(
            "INSERT INTO task_attachments VALUES (?1,?2,1)",
            [&child, &shared],
        )
        .unwrap();
        for (file, position) in [(&shared, 0), (&journal_only, 1)] {
            db.execute(
                "INSERT INTO journal_entry_attachments VALUES (?1,?2,?3,1)",
                rusqlite::params![journal, file, position],
            )
            .unwrap();
        }
        let exports = profile.root().join("exports");
        let selection = Selection {
            scopes: vec![Scope::Tasks],
            include_attachments: true,
        };
        let expected_preview = preview(&db, &selection).unwrap();
        assert_eq!(
            (expected_preview.files, expected_preview.file_bytes),
            (1, 6)
        );
        let mut request = ExportRequest {
            selection,
            expected_preview,
            confirmed: true,
            include_sensitive: false,
        };
        assert_eq!(
            write(&mut db, &exports, &request, 2).unwrap_err().code,
            ErrorCode::Permission
        );
        assert!(!exports.exists());
        request.include_sensitive = true;
        let result = write(&mut db, &exports, &request, 2).unwrap();
        let folder = exports.join(result.directory);
        let text = fs::read_to_string(folder.join("data.json")).unwrap();
        let data: Value = serde_json::from_str(&text).unwrap();
        let manifest: Value =
            serde_json::from_slice(&fs::read(folder.join("attachments.json")).unwrap()).unwrap();
        assert_eq!(data["records"].as_array().unwrap().len(), 3);
        assert_eq!(data["relationships"].as_array().unwrap().len(), 2);
        assert_eq!(
            data["relationships"][1],
            json!({
                "kind": "task_parent", "from": {"type":"task","id": child},
                "to": {"type":"task","id": parent}
            })
        );
        assert_eq!(manifest["files"][0]["path"], format!("files/{shared}"));
        assert_eq!(manifest["files"][0]["byteLength"], 6);
        assert_eq!(
            fs::read(folder.join("files").join(&shared)).unwrap(),
            b"shared"
        );
        for excluded in [
            journal.as_str(),
            journal_only.as_str(),
            archived.as_str(),
            "Private entry",
        ] {
            assert!(!text.contains(excluded), "excluded content in export");
        }

        request.selection.scopes.push(Scope::Journal);
        request.expected_preview = preview(&db, &request.selection).unwrap();
        assert_eq!(
            (
                request.expected_preview.files,
                request.expected_preview.file_bytes
            ),
            (2, 18)
        );
        let result = write(&mut db, &exports, &request, 3).unwrap();
        let folder = exports.join(result.directory);
        let data: Value =
            serde_json::from_slice(&fs::read(folder.join("data.json")).unwrap()).unwrap();
        assert_eq!(data["records"].as_array().unwrap().len(), 5);
        assert_eq!(data["relationships"].as_array().unwrap().len(), 5);
        assert_eq!(fs::read_dir(folder.join("files")).unwrap().count(), 2);

        let source = attachments::root_for_profile(profile.root()).join(journal_only);
        for bytes in [Some(b"changed file".as_slice()), None] {
            match bytes {
                Some(bytes) => fs::write(&source, bytes).unwrap(),
                None => fs::remove_file(&source).unwrap(),
            }
            assert_eq!(
                write(&mut db, &exports, &request, 4).unwrap_err().field,
                Some("attachmentFile")
            );
            assert_eq!(
                exports.read_dir().unwrap().count(),
                2,
                "no partial export should be published"
            );
        }
    }

    #[test]
    fn exports_only_previewed_scopes_and_requires_sensitive_consent() {
        let temp = tempfile::tempdir().unwrap();
        let profile = db::Profile::lock(&temp.path().join("profile")).unwrap();
        let mut connection = profile.open().unwrap();
        let task = Uuid::new_v4().to_string();
        let journal = Uuid::new_v4().to_string();
        let expense = Uuid::new_v4().to_string();
        connection
            .execute(
                "INSERT INTO tasks (id,list_id,title,notes,created_at,updated_at)
             VALUES (?1,?2,'Local task','Excluded task notes',1,1)",
                rusqlite::params![task, crate::tasks::DEFAULT_LIST_ID],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO journal_entries (id,local_date,title,body,created_at,updated_at)
             VALUES (?1,'2027-01-15','Private day','Synthetic journal text',1,1)",
                [&journal],
            )
            .unwrap();
        connection.execute(
            "INSERT INTO transactions (id, local_date, kind, amount_minor, currency, created_at, updated_at)
             VALUES (?1,'2027-01-15','expense',1500,'JPY',1,1)",
            [&expense],
        ).unwrap();

        let exports = profile.root().join("exports");
        let selection = Selection {
            scopes: vec![Scope::Tasks, Scope::Transactions],
            include_attachments: false,
        };
        let expected_preview = preview(&connection, &selection).unwrap();
        assert_eq!(
            expected_preview
                .counts
                .iter()
                .map(|entry| entry.records)
                .collect::<Vec<_>>(),
            vec![1, 1]
        );
        let mut request = ExportRequest {
            selection,
            expected_preview,
            confirmed: false,
            include_sensitive: false,
        };
        assert_eq!(
            write(&mut connection, &exports, &request, 10)
                .unwrap_err()
                .code,
            ErrorCode::Permission
        );
        request.confirmed = true;
        assert_eq!(
            write(&mut connection, &exports, &request, 10)
                .unwrap_err()
                .code,
            ErrorCode::Permission
        );
        assert!(!exports.exists());
        request.include_sensitive = true;
        request.expected_preview.counts[0].records = 0;
        assert_eq!(
            write(&mut connection, &exports, &request, 10)
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );
        assert!(!exports.exists());
        request.expected_preview = preview(&connection, &request.selection).unwrap();

        let result = write(&mut connection, &exports, &request, 10).unwrap();
        assert_eq!(result.records, 2);
        let directory = exports.join(result.directory);
        let data = fs::read_to_string(directory.join("data.json")).unwrap();
        let export: Value = serde_json::from_str(&data).unwrap();
        assert_eq!(export["format"], "homebase.portable-export");
        assert_eq!(export["records"][0]["id"], task);
        assert_eq!(export["records"][1]["id"], expense);
        assert_eq!(export["records"][1]["data"]["amountMinor"], "1500");
        assert!(!data.contains("Synthetic journal text") && !data.contains("Excluded task notes"));
        let attachments: Value =
            serde_json::from_slice(&fs::read(directory.join("attachments.json")).unwrap()).unwrap();
        assert_eq!(attachments["files"], json!([]));

        request.selection.scopes = vec![Scope::Journal];
        request.expected_preview = preview(&connection, &request.selection).unwrap();
        let journal_export = write(&mut connection, &exports, &request, 11).unwrap();
        let data: Value = serde_json::from_slice(
            &fs::read(exports.join(journal_export.directory).join("data.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(data["records"][0]["id"], journal);
        assert_eq!(data["records"][0]["data"]["body"], "Synthetic journal text");
        assert_eq!(data["records"][0]["data"]["privacy"], "private");
        assert!(!exports.read_dir().unwrap().any(|item| item
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with('.')));
    }
}

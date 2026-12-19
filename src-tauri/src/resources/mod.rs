//! Library resources (M3 Agent J). Migration `016_resources.sql` on top of
//! 013's canonical `resources` and `project_resources` rows (ADR-041).
//!
//! One resource per normalized URL or managed file, shared by every project
//! and board that refers to it. Creating a resource for a URL or file already
//! in the Library returns the existing resource instead of a copy. Homebase
//! never fetches anything for a resource: the user marks broken links.

pub mod inbox;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::{
    activity::{self, Activity, ActivityKind},
    capture::{attachments, bump_guard, truncate, url, Attachment},
    tags::{self, Tag},
    tasks::uuid,
    AppError, ErrorCode, Result,
};

pub use inbox::{convert_inbox_item, convert_inbox_item_in, InboxConversion, InboxToResource};

pub const MAX_TITLE_CHARS: usize = 300;
pub const MAX_NOTES_CHARS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Link,
    File,
}

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            fn parse(value: &str) -> rusqlite::Result<Self> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(rusqlite::Error::InvalidColumnType(
                        0,
                        stringify!($name).into(),
                        rusqlite::types::Type::Text,
                    )),
                }
            }
        }
    };
}

text_enum!(ContentType {
    Article => "article",
    Video => "video",
    Website => "website",
    Pdf => "pdf",
    Image => "image",
    File => "file",
    Documentation => "documentation",
    Repository => "repository",
    Podcast => "podcast",
    Course => "course",
    Book => "book",
    Other => "other",
});

text_enum!(ReadingStatus {
    Unread => "unread",
    InProgress => "in_progress",
    Done => "done",
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    /// The URL as entered (links only).
    pub url: Option<String>,
    /// Lowercase host of a link, for display.
    pub host: Option<String>,
    /// The managed file (file resources only).
    pub attachment: Option<Attachment>,
    pub notes: String,
    pub content_type: ContentType,
    pub favorite: bool,
    pub reading_status: ReadingStatus,
    pub last_opened_at: Option<i64>,
    /// When the user marked the link as broken.
    pub link_broken_at: Option<i64>,
    pub tags: Vec<Tag>,
    /// Linked projects (013 `project_resources`), by link time.
    pub project_ids: Vec<String>,
    /// The first Inbox capture converted into this resource, if any.
    pub source_inbox_item_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

/// A project a resource can be linked to (read from 013's `projects`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOption {
    pub id: String,
    pub name: String,
    pub archived: bool,
}

/// Everything the Library, the picker and the project link controls need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    /// Every resource, archived ones included, most recently updated first.
    pub resources: Vec<Resource>,
    pub projects: Vec<ProjectOption>,
    /// Tags used by at least one resource.
    pub tags: Vec<Tag>,
    /// Inbox captures converted into resources (for the Inbox's converted
    /// state; 006's `inbox_conversions` holds only tasks and notes).
    pub inbox_conversions: Vec<ConvertedItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedItem {
    pub item_id: String,
    /// Null once the resource is permanently deleted.
    pub resource_id: Option<String>,
    pub converted_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewResource {
    /// Client-generated so a retried create returns the same resource.
    pub id: String,
    /// Exactly one of `url` and `attachmentId`.
    #[serde(default)]
    pub url: Option<String>,
    /// A file already stored through `upload_attachment`.
    #[serde(default)]
    pub attachment_id: Option<String>,
    /// Derived from the URL or file name when omitted or blank.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    /// Inferred from the URL or file type when omitted.
    #[serde(default)]
    pub content_type: Option<ContentType>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Links the resource (new or existing) to this project in the same
    /// transaction.
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub resource: Resource,
    /// Whether this call inserted the resource.
    pub created: bool,
    /// The URL or file was already in the Library; `resource` is that one.
    pub duplicate: bool,
    /// Whether this call linked the resource to the requested project.
    pub linked: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    /// Links only: the new URL. A URL another resource already uses is a
    /// conflict on field `url`.
    #[serde(default)]
    pub url: Option<String>,
    pub notes: String,
    pub content_type: ContentType,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceFlags {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub favorite: Option<bool>,
    #[serde(default)]
    pub reading_status: Option<ReadingStatus>,
    /// User-initiated broken-link state (links only).
    #[serde(default)]
    pub link_broken: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceId {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectLink {
    pub resource_id: String,
    pub project_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectRef {
    pub project_id: String,
}

// ---- Validation ----

pub fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

fn notes(value: Option<String>) -> Result<String> {
    let value = value.unwrap_or_default();
    if value.chars().count() > MAX_NOTES_CHARS {
        return Err(AppError::validation("notes"));
    }
    Ok(value)
}

fn web_url(value: &str) -> Result<url::WebUrl> {
    url::parse(value).ok_or(AppError::validation("url"))
}

/// The lowercase host (with a non-default port) of a normalized URL.
pub fn host(normalized: &str) -> Option<String> {
    let rest = normalized.split_once("://")?.1;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

/// `host/path` without the query, for a link without a title.
fn link_title(link: &url::WebUrl) -> String {
    let rest = link
        .normalized
        .split_once("://")
        .map_or(link.normalized.as_str(), |(_, rest)| rest);
    let path = rest.split('?').next().unwrap_or(rest).trim_end_matches('/');
    truncate(path, MAX_TITLE_CHARS)
}

/// A conservative guess from the URL alone; the user can change it.
pub fn infer_link_type(normalized: &str) -> ContentType {
    let host = host(normalized).unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let path = normalized
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|index| &rest[index..]))
        .unwrap_or("/");
    let path = path.split('?').next().unwrap_or(path).to_ascii_lowercase();
    let on = |domains: &[&str]| {
        domains
            .iter()
            .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
    };
    if path.ends_with(".pdf") {
        ContentType::Pdf
    } else if on(&["youtube.com", "youtu.be", "vimeo.com"]) {
        ContentType::Video
    } else if on(&["github.com", "gitlab.com", "codeberg.org"]) {
        ContentType::Repository
    } else if on(&["podcasts.apple.com"]) || (on(&["spotify.com"]) && path.contains("/episode")) {
        ContentType::Podcast
    } else if on(&["coursera.org", "udemy.com", "edx.org"]) {
        ContentType::Course
    } else if host.starts_with("docs.") || path.starts_with("/docs") {
        ContentType::Documentation
    } else if path == "/" {
        ContentType::Website
    } else {
        ContentType::Article
    }
}

pub fn infer_file_type(mime_type: &str) -> ContentType {
    if mime_type == "application/pdf" {
        ContentType::Pdf
    } else if mime_type.starts_with("image/") {
        ContentType::Image
    } else {
        ContentType::File
    }
}

fn require_project(connection: &Connection, project_id: &str) -> Result<()> {
    uuid(project_id, "projectId")?;
    let active: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE id = ?1 AND archived_at IS NULL)",
        [project_id],
        |row| row.get(0),
    )?;
    if active {
        Ok(())
    } else {
        Err(AppError::validation("projectId"))
    }
}

// ---- Reads ----

const SELECT: &str =
    "SELECT r.id, r.kind, r.title, r.url, r.normalized_url, r.notes, r.content_type,
        r.favorite, r.reading_status, r.last_opened_at, r.link_broken_at, r.created_at,
        r.updated_at, r.archived_at, r.revision,
        (SELECT c.inbox_item_id FROM resource_inbox_conversions c WHERE c.resource_id = r.id
         ORDER BY c.converted_at, c.inbox_item_id LIMIT 1),
        a.id, a.original_name, a.mime_type, a.byte_size, a.created_at
    FROM resources r LEFT JOIN attachments a ON a.id = r.attachment_id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Resource> {
    let kind: String = row.get(1)?;
    let normalized: Option<String> = row.get(4)?;
    Ok(Resource {
        id: row.get(0)?,
        kind: match kind.as_str() {
            "link" => Kind::Link,
            "file" => Kind::File,
            _ => {
                return Err(rusqlite::Error::InvalidColumnType(
                    1,
                    "kind".into(),
                    rusqlite::types::Type::Text,
                ))
            }
        },
        title: row.get(2)?,
        url: row.get(3)?,
        host: normalized.as_deref().and_then(host),
        notes: row.get(5)?,
        content_type: ContentType::parse(&row.get::<_, String>(6)?)?,
        favorite: row.get(7)?,
        reading_status: ReadingStatus::parse(&row.get::<_, String>(8)?)?,
        last_opened_at: row.get(9)?,
        link_broken_at: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        archived_at: row.get(13)?,
        revision: row.get(14)?,
        source_inbox_item_id: row.get(15)?,
        attachment: attachments::from_row(row, 16)?,
        tags: Vec::new(),
        project_ids: Vec::new(),
    })
}

fn load(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Resource>> {
    let mut statement = connection.prepare(&format!(
        "{SELECT} {filter} ORDER BY r.updated_at DESC, r.id"
    ))?;
    let mut resources = statement
        .query_map(args, from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if resources.is_empty() {
        return Ok(resources);
    }
    let wanted: HashSet<&str> = resources.iter().map(|r| r.id.as_str()).collect();
    let mut tags: HashMap<String, Vec<Tag>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT rt.resource_id, t.id, t.name FROM resource_tags rt JOIN tags t ON t.id = rt.tag_id
         ORDER BY t.normalized_name",
    )?;
    for row in statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Tag {
                id: row.get(1)?,
                name: row.get(2)?,
            },
        ))
    })? {
        let (resource, tag) = row?;
        if wanted.contains(resource.as_str()) {
            tags.entry(resource).or_default().push(tag);
        }
    }
    let mut projects: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT resource_id, project_id FROM project_resources ORDER BY created_at, project_id",
    )?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (resource, project) = row?;
        if wanted.contains(resource.as_str()) {
            projects.entry(resource).or_default().push(project);
        }
    }
    for resource in &mut resources {
        resource.tags = tags.remove(&resource.id).unwrap_or_default();
        resource.project_ids = projects.remove(&resource.id).unwrap_or_default();
    }
    Ok(resources)
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<Resource>> {
    uuid(id, "id")?;
    Ok(load(connection, "WHERE r.id = ?1", &[&id])?.pop())
}

pub fn require(connection: &Connection, id: &str) -> Result<Resource> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub fn library(connection: &Connection) -> Result<Library> {
    let resources = load(connection, "", &[])?;
    let mut statement = connection.prepare(
        "SELECT id, name, archived_at IS NOT NULL FROM projects ORDER BY archived_at IS NOT NULL, sort_order, name",
    )?;
    let projects = statement
        .query_map([], |row| {
            Ok(ProjectOption {
                id: row.get(0)?,
                name: row.get(1)?,
                archived: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT DISTINCT t.id, t.name, t.normalized_name FROM tags t
         JOIN resource_tags rt ON rt.tag_id = t.id ORDER BY t.normalized_name",
    )?;
    let tags = statement
        .query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT inbox_item_id, resource_id, converted_at FROM resource_inbox_conversions
         ORDER BY converted_at DESC, inbox_item_id",
    )?;
    let inbox_conversions = statement
        .query_map([], |row| {
            Ok(ConvertedItem {
                item_id: row.get(0)?,
                resource_id: row.get(1)?,
                converted_at: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Library {
        resources,
        projects,
        tags,
        inbox_conversions,
    })
}

/// Active resources linked to a project, most recently updated first.
pub fn list_by_project(connection: &Connection, project_id: &str) -> Result<Vec<Resource>> {
    uuid(project_id, "projectId")?;
    load(
        connection,
        "WHERE r.archived_at IS NULL AND EXISTS (SELECT 1 FROM project_resources p
             WHERE p.resource_id = r.id AND p.project_id = ?1)",
        &[&project_id],
    )
}

// ---- Writes ----

fn write_tags(
    transaction: &Transaction<'_>,
    resource_id: &str,
    names: &[String],
    now_ms: i64,
) -> Result<bool> {
    let wanted = tags::normalize_set(names)?;
    let mut ids = HashSet::new();
    for (display, _) in &wanted {
        ids.insert(tags::ensure(transaction, display, now_ms)?.id);
    }
    let current: HashSet<String> = {
        let mut statement =
            transaction.prepare("SELECT tag_id FROM resource_tags WHERE resource_id = ?1")?;
        let rows = statement
            .query_map([resource_id], |row| row.get(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        rows
    };
    if current == ids {
        return Ok(false);
    }
    for removed in current.difference(&ids) {
        transaction.execute(
            "DELETE FROM resource_tags WHERE resource_id = ?1 AND tag_id = ?2",
            params![resource_id, removed],
        )?;
    }
    for added in ids.difference(&current) {
        transaction.execute(
            "INSERT INTO resource_tags (resource_id, tag_id, created_at) VALUES (?1, ?2, ?3)",
            params![resource_id, added, now_ms],
        )?;
    }
    Ok(true)
}

/// Links inside the caller's transaction. Returns whether a link was added.
fn link_in(
    transaction: &Transaction<'_>,
    resource: &Resource,
    project_id: &str,
    now_ms: i64,
) -> Result<bool> {
    require_project(transaction, project_id)?;
    if resource.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(transaction.execute(
        "INSERT INTO project_resources (project_id, resource_id, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (project_id, resource_id) DO NOTHING",
        params![project_id, resource.id, now_ms],
    )? == 1)
}

/// The existing resource for a URL or file, if any (duplicate detection).
fn existing_for(
    transaction: &Transaction<'_>,
    link: Option<&url::WebUrl>,
    attachment: Option<&Attachment>,
) -> Result<Option<String>> {
    if let Some(link) = link {
        return Ok(transaction
            .query_row(
                "SELECT id FROM resources WHERE normalized_url = ?1",
                [&link.normalized],
                |row| row.get(0),
            )
            .optional()?);
    }
    if let Some(attachment) = attachment {
        // The same stored file, or another upload of identical content.
        return Ok(transaction
            .query_row(
                "SELECT r.id FROM resources r JOIN attachments a ON a.id = r.attachment_id
                 WHERE r.attachment_id = ?1
                    OR a.sha256 = (SELECT sha256 FROM attachments WHERE id = ?1)
                 ORDER BY r.attachment_id = ?1 DESC, r.created_at LIMIT 1",
                [&attachment.id],
                |row| row.get(0),
            )
            .optional()?);
    }
    Ok(None)
}

/// Creates a resource inside the caller's transaction (also used by the
/// Inbox conversion). A URL or file already in the Library returns that
/// resource with `duplicate`. An archived duplicate is returned unlinked so
/// the caller can offer to restore it.
pub fn create_in(
    transaction: &Transaction<'_>,
    new: NewResource,
    now_ms: i64,
) -> Result<CreateResult> {
    uuid(&new.id, "id")?;
    let (link, attachment) = match (&new.url, &new.attachment_id) {
        (Some(value), None) => (Some(web_url(value)?), None),
        (None, Some(id)) => (
            None,
            Some(attachments::require(transaction, id, "attachmentId")?),
        ),
        (Some(_), Some(_)) => return Err(AppError::validation("attachmentId")),
        (None, None) => return Err(AppError::validation("url")),
    };
    let title = match new.title.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => title(value)?,
        _ => match (&link, &attachment) {
            (Some(link), _) => link_title(link),
            (_, Some(file)) => truncate(&file.name, MAX_TITLE_CHARS),
            _ => unreachable!("one source is required above"),
        },
    };
    let notes = notes(new.notes)?;
    let tag_names = tags::normalize_set(&new.tags)?;
    if let Some(project) = &new.project_id {
        require_project(transaction, project)?;
    }

    let found = if let Some(existing) = get(transaction, &new.id)? {
        // A retried create after a lost reply. Another source is a conflict.
        let same = match (&link, &attachment) {
            (Some(link), _) => {
                existing
                    .url
                    .as_deref()
                    .and_then(url::parse)
                    .map(|u| u.normalized)
                    == Some(link.normalized.clone())
            }
            (_, Some(file)) => existing.attachment.as_ref().map(|a| &a.id) == Some(&file.id),
            _ => false,
        };
        if !same {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        Some((existing, false))
    } else {
        existing_for(transaction, link.as_ref(), attachment.as_ref())?
            .map(|id| require(transaction, &id).map(|resource| (resource, true)))
            .transpose()?
    };
    if let Some((resource, duplicate)) = found {
        let linked = match &new.project_id {
            Some(project) if resource.archived_at.is_none() => {
                link_in(transaction, &resource, project, now_ms)?
            }
            _ => false,
        };
        return Ok(CreateResult {
            resource: require(transaction, &resource.id)?,
            created: false,
            duplicate,
            linked,
        });
    }

    let content_type = new
        .content_type
        .unwrap_or_else(|| match (&link, &attachment) {
            (Some(link), _) => infer_link_type(&link.normalized),
            (_, Some(file)) => infer_file_type(&file.mime_type),
            _ => ContentType::Other,
        });
    transaction.execute(
        "INSERT INTO resources (id, kind, title, url, normalized_url, attachment_id, notes,
             content_type, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            new.id,
            if link.is_some() { "link" } else { "file" },
            title,
            link.as_ref().map(|l| &l.original),
            link.as_ref().map(|l| &l.normalized),
            attachment.as_ref().map(|a| &a.id),
            notes,
            content_type.as_str(),
            now_ms
        ],
    )?;
    let names: Vec<String> = tag_names.into_iter().map(|(display, _)| display).collect();
    write_tags(transaction, &new.id, &names, now_ms)?;
    // Timeline (M5): one "saved" event per resource, even across retries.
    let saved = uuid(&new.id, "id")?;
    activity::record(
        transaction,
        Activity {
            kind: ActivityKind::ResourceSaved,
            entity_id: saved,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(saved),
        },
    )?;
    let mut resource = require(transaction, &new.id)?;
    let linked = match &new.project_id {
        Some(project) => link_in(transaction, &resource, project, now_ms)?,
        None => false,
    };
    if linked {
        resource = require(transaction, &new.id)?;
    }
    Ok(CreateResult {
        resource,
        created: true,
        duplicate: false,
        linked,
    })
}

pub fn create(connection: &mut Connection, new: NewResource, now_ms: i64) -> Result<CreateResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = create_in(&transaction, new, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

fn current(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<Resource> {
    let resource = require(transaction, id)?;
    if resource.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(resource.revision)?;
    Ok(resource)
}

pub fn edit(
    connection: &mut Connection,
    edit: ResourceEdit,
    now_ms: i64,
) -> Result<(Resource, bool)> {
    uuid(&edit.id, "id")?;
    let title = title(&edit.title)?;
    let notes = notes(Some(edit.notes))?;
    tags::normalize_set(&edit.tags)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let resource = current(&transaction, &edit.id, edit.expected_revision)?;
    if resource.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let link = match (resource.kind, &edit.url) {
        (Kind::File, Some(_)) => return Err(AppError::validation("url")),
        (Kind::File, None) => None,
        (Kind::Link, Some(value)) => Some(web_url(value)?),
        (Kind::Link, None) => None,
    };
    if let Some(link) = &link {
        let other: Option<String> = transaction
            .query_row(
                "SELECT id FROM resources WHERE normalized_url = ?1 AND id <> ?2",
                params![link.normalized, edit.id],
                |row| row.get(0),
            )
            .optional()?;
        if other.is_some() {
            return Err(AppError {
                field: Some("url"),
                ..AppError::new(ErrorCode::Conflict)
            });
        }
    }
    let url_changed = link
        .as_ref()
        .is_some_and(|link| resource.url.as_deref() != Some(link.original.as_str()));
    let tags_changed = write_tags(&transaction, &edit.id, &edit.tags, now_ms)?;
    let fields_changed = resource.title != title
        || resource.notes != notes
        || resource.content_type != edit.content_type
        || url_changed;
    if !fields_changed && !tags_changed {
        return Ok((resource, false));
    }
    transaction.execute(
        "UPDATE resources SET title = ?2, notes = ?3, content_type = ?4,
             url = coalesce(?5, url), normalized_url = coalesce(?6, normalized_url),
             updated_at = ?7, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            title,
            notes,
            edit.content_type.as_str(),
            link.as_ref().map(|l| &l.original),
            link.as_ref().map(|l| &l.normalized),
            now_ms
        ],
    )?;
    // A user-marked broken link is cleared when its URL changes.
    if url_changed {
        transaction.execute(
            "UPDATE resources SET link_broken_at = NULL WHERE id = ?1",
            [&edit.id],
        )?;
    }
    let resource = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((resource, true))
}

/// Favorite, reading status and the user-set broken-link state.
pub fn set_flags(
    connection: &mut Connection,
    flags: ResourceFlags,
    now_ms: i64,
) -> Result<(Resource, bool)> {
    uuid(&flags.id, "id")?;
    if flags.favorite.is_none() && flags.reading_status.is_none() && flags.link_broken.is_none() {
        return Err(AppError::validation("request"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let resource = current(&transaction, &flags.id, flags.expected_revision)?;
    if flags.link_broken.is_some() && resource.kind != Kind::Link {
        return Err(AppError::validation("linkBroken"));
    }
    let favorite = flags.favorite.unwrap_or(resource.favorite);
    let status = flags.reading_status.unwrap_or(resource.reading_status);
    let broken = match flags.link_broken {
        Some(true) => resource.link_broken_at.or(Some(now_ms)),
        Some(false) => None,
        None => resource.link_broken_at,
    };
    if favorite == resource.favorite
        && status == resource.reading_status
        && broken == resource.link_broken_at
    {
        return Ok((resource, false));
    }
    transaction.execute(
        "UPDATE resources SET favorite = ?2, reading_status = ?3, link_broken_at = ?4,
             updated_at = ?5, revision = revision + 1
         WHERE id = ?1",
        params![flags.id, favorite, status.as_str(), broken, now_ms],
    )?;
    if status == ReadingStatus::Done && resource.reading_status != ReadingStatus::Done {
        activity::record(
            &transaction,
            Activity {
                kind: ActivityKind::ResourceConsumed,
                entity_id: uuid(&flags.id, "id")?,
                area_id: None,
                occurred_at_ms: now_ms,
                operation_id: None,
            },
        )?;
    }
    let resource = require(&transaction, &flags.id)?;
    transaction.commit()?;
    Ok((resource, true))
}

/// Archives or restores. Archived resources keep their links, tags and file.
pub fn set_archived(
    connection: &mut Connection,
    change: ResourceArchive,
    now_ms: i64,
) -> Result<(Resource, bool)> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let resource = current(&transaction, &change.id, change.expected_revision)?;
    if resource.archived_at.is_some() == change.archived {
        return Ok((resource, false));
    }
    transaction.execute(
        "UPDATE resources SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    let resource = require(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((resource, true))
}

/// Records that the user opened the resource. Tracking only: no revision
/// change, so it never conflicts with an edit in progress.
pub fn record_opened(connection: &mut Connection, id: &str, now_ms: i64) -> Result<Resource> {
    uuid(id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if transaction.execute(
        "UPDATE resources SET last_opened_at = ?2 WHERE id = ?1",
        params![id, now_ms],
    )? != 1
    {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    let resource = require(&transaction, id)?;
    transaction.commit()?;
    Ok(resource)
}

/// Links a resource to an active project. Idempotent: returns whether a link
/// was added. Links do not change the resource's revision.
pub fn link_project(
    connection: &mut Connection,
    link: ProjectLink,
    now_ms: i64,
) -> Result<(Resource, bool)> {
    uuid(&link.resource_id, "resourceId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let resource = require(&transaction, &link.resource_id)?;
    let added = link_in(&transaction, &resource, &link.project_id, now_ms)?;
    let resource = require(&transaction, &link.resource_id)?;
    transaction.commit()?;
    Ok((resource, added))
}

/// Removes a project link (archived projects included). Idempotent.
pub fn unlink_project(connection: &mut Connection, link: ProjectLink) -> Result<(Resource, bool)> {
    uuid(&link.resource_id, "resourceId")?;
    uuid(&link.project_id, "projectId")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let removed = transaction.execute(
        "DELETE FROM project_resources WHERE project_id = ?1 AND resource_id = ?2",
        params![link.project_id, link.resource_id],
    )? == 1;
    let resource = require(&transaction, &link.resource_id)?;
    transaction.commit()?;
    Ok((resource, removed))
}

/// Checks the schema `016_resources.sql` introduced (from version 16 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT content_type, favorite, reading_status, last_opened_at, link_broken_at
         FROM resources LIMIT 0",
        "SELECT resource_id, tag_id, created_at FROM resource_tags LIMIT 0",
        "SELECT inbox_item_id, resource_id, operation_id, created_resource, converted_at
         FROM resource_inbox_conversions LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    Ok(())
}

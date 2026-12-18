//! Per-resource enrichment: estimated minutes and resume position,
//! annotations, note references, topic links, duplicate hints, recently
//! accessed resources and the Continue list.

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{metadata, require_active_resource, resource_state};
use crate::{
    capture::{bump_guard, uuid},
    resources::{self, ContentType},
    AppError, ErrorCode, Result,
};

pub const MAX_MINUTES: i64 = 100_000;
pub const MAX_POSITION_CHARS: usize = 100;
pub const MAX_ANNOTATION_CHARS: usize = 5000;
pub const MAX_ANNOTATIONS: i64 = 500;
pub const MAX_RECENT: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceDetails {
    pub resource_id: String,
    pub estimated_minutes: Option<i64>,
    /// Where the user stopped, as they wrote it (`12:30`, `page 42`).
    pub resume_position: Option<String>,
    pub resume_updated_at: Option<i64>,
    /// `details_revision`, separate from the resource's own revision.
    pub revision: i64,
}

/// Replaces both values; `null` clears one.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DetailsEdit {
    pub resource_id: String,
    pub expected_revision: i64,
    pub estimated_minutes: Option<i64>,
    pub resume_position: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    pub id: String,
    pub resource_id: String,
    pub body: String,
    pub position_label: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAnnotation {
    /// Client-generated so a retried create returns the same annotation.
    pub id: String,
    pub resource_id: String,
    pub body: String,
    #[serde(default)]
    pub position_label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnnotationEdit {
    pub id: String,
    pub expected_revision: i64,
    pub body: String,
    pub position_label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnnotationRef {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopicLink {
    pub topic_id: String,
    pub resource_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteLink {
    pub note_id: String,
    pub resource_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HintReason {
    /// Two links on the same site with the same title.
    SameTitleAndHost,
    /// Addresses that differ only by `www.`, `http`/`https`, a trailing slash
    /// or tracking parameters.
    SimilarAddress,
    /// Two files with the same file name (different content).
    SameFileName,
}

/// A possible duplicate. Only a hint: the same normalized URL or file
/// content is already refused at create time (ADR-042).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateHint {
    pub resource_id: String,
    pub title: String,
    pub reason: HintReason,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DuplicateDismissal {
    pub resource_id: String,
    pub other_resource_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Enrichment {
    pub resource_id: String,
    /// Oldest first.
    pub annotations: Vec<Annotation>,
    pub duplicate_hints: Vec<DuplicateHint>,
    pub metadata: metadata::Metadata,
    /// A better local title when the current one is the raw `host/path`.
    pub suggested_title: Option<String>,
    /// Collections this resource is in, in collection order.
    pub collection_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentResource {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub url: Option<String>,
    pub host: Option<String>,
    pub content_type: ContentType,
    pub last_opened_at: i64,
    pub resume_position: Option<String>,
    pub estimated_minutes: Option<i64>,
}

// ---- Validation ----

fn minutes(value: Option<i64>) -> Result<Option<i64>> {
    match value {
        Some(value) if !(1..=MAX_MINUTES).contains(&value) => {
            Err(AppError::validation("estimatedMinutes"))
        }
        value => Ok(value),
    }
}

/// Trimmed short label; blank means none.
fn label(value: Option<&str>, field: &'static str) -> Result<Option<String>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > MAX_POSITION_CHARS || value.chars().any(char::is_control) {
        return Err(AppError::validation(field));
    }
    Ok(Some(value.to_owned()))
}

fn body(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_ANNOTATION_CHARS {
        return Err(AppError::validation("body"));
    }
    Ok(trimmed.to_owned())
}

// ---- Details ----

const DETAILS: &str = "SELECT id, estimated_minutes, resume_position, resume_updated_at,
    details_revision FROM resources";

fn details_row(row: &Row<'_>) -> rusqlite::Result<ResourceDetails> {
    Ok(ResourceDetails {
        resource_id: row.get(0)?,
        estimated_minutes: row.get(1)?,
        resume_position: row.get(2)?,
        resume_updated_at: row.get(3)?,
        revision: row.get(4)?,
    })
}

pub fn all_details(connection: &Connection) -> Result<Vec<ResourceDetails>> {
    let mut statement = connection.prepare(&format!("{DETAILS} ORDER BY id"))?;
    let details = statement
        .query_map([], details_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(details)
}

pub fn details(connection: &Connection, resource_id: &str) -> Result<ResourceDetails> {
    uuid(resource_id, "resourceId")?;
    connection
        .query_row(
            &format!("{DETAILS} WHERE id = ?1"),
            [resource_id],
            details_row,
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))
}

/// Sets the estimated minutes and resume position. Revision-checked against
/// `details_revision`; the resource's own revision is untouched.
pub fn set_details(
    connection: &mut Connection,
    edit: DetailsEdit,
    now_ms: i64,
) -> Result<(ResourceDetails, bool)> {
    uuid(&edit.resource_id, "resourceId")?;
    let estimate = minutes(edit.estimated_minutes)?;
    let position = label(edit.resume_position.as_deref(), "resumePosition")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = details(&transaction, &edit.resource_id)?;
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    require_active_resource(&transaction, &edit.resource_id, "resourceId")?;
    bump_guard(current.revision)?;
    if current.estimated_minutes == estimate && current.resume_position == position {
        return Ok((current, false));
    }
    let resumed_at = match &position {
        None => None,
        Some(_) if current.resume_position == position => current.resume_updated_at,
        Some(_) => Some(now_ms),
    };
    transaction.execute(
        "UPDATE resources SET estimated_minutes = ?2, resume_position = ?3, resume_updated_at = ?4,
             details_revision = details_revision + 1 WHERE id = ?1",
        params![edit.resource_id, estimate, position, resumed_at],
    )?;
    let details = details(&transaction, &edit.resource_id)?;
    transaction.commit()?;
    Ok((details, true))
}

/// Active, unfinished resources with a resume position, latest first.
pub fn continue_ids(connection: &Connection) -> Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT id FROM resources
         WHERE resume_position IS NOT NULL AND archived_at IS NULL AND reading_status <> 'done'
         ORDER BY resume_updated_at DESC, id",
    )?;
    let ids = statement
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

/// Active resources the user opened, most recently opened first.
pub fn recently_accessed(connection: &Connection, limit: usize) -> Result<Vec<RecentResource>> {
    if limit == 0 || limit > MAX_RECENT {
        return Err(AppError::validation("limit"));
    }
    let mut statement = connection.prepare(
        "SELECT id, title, kind, url, normalized_url, content_type, last_opened_at,
             resume_position, estimated_minutes
         FROM resources WHERE last_opened_at IS NOT NULL AND archived_at IS NULL
         ORDER BY last_opened_at DESC, id LIMIT ?1",
    )?;
    let recent = statement
        .query_map([limit as i64], |row| {
            let normalized: Option<String> = row.get(4)?;
            let content_type: String = row.get(5)?;
            Ok((
                RecentResource {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    kind: row.get(2)?,
                    url: row.get(3)?,
                    host: normalized.as_deref().and_then(resources::host),
                    content_type: ContentType::Other,
                    last_opened_at: row.get(6)?,
                    resume_position: row.get(7)?,
                    estimated_minutes: row.get(8)?,
                },
                content_type,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    recent
        .into_iter()
        .map(|(mut resource, content_type)| {
            resource.content_type = serde_json::from_value(serde_json::Value::String(content_type))
                .map_err(|_| AppError::new(ErrorCode::Unexpected))?;
            Ok(resource)
        })
        .collect()
}

// ---- Annotations ----

const ANNOTATIONS: &str = "SELECT id, resource_id, body, position_label, created_at, updated_at,
    revision FROM resource_annotations";

fn annotation_row(row: &Row<'_>) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        id: row.get(0)?,
        resource_id: row.get(1)?,
        body: row.get(2)?,
        position_label: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        revision: row.get(6)?,
    })
}

pub fn annotations(connection: &Connection, resource_id: &str) -> Result<Vec<Annotation>> {
    uuid(resource_id, "resourceId")?;
    let mut statement = connection.prepare(&format!(
        "{ANNOTATIONS} WHERE resource_id = ?1 ORDER BY created_at, id"
    ))?;
    let annotations = statement
        .query_map([resource_id], annotation_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(annotations)
}

fn annotation(connection: &Connection, id: &str) -> Result<Option<Annotation>> {
    Ok(connection
        .query_row(
            &format!("{ANNOTATIONS} WHERE id = ?1"),
            [id],
            annotation_row,
        )
        .optional()?)
}

fn current_annotation(
    transaction: &Transaction<'_>,
    id: &str,
    expected: i64,
) -> Result<Annotation> {
    let annotation = annotation(transaction, id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if annotation.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    // An archived resource is read-only, annotations included.
    require_active_resource(transaction, &annotation.resource_id, "resourceId")?;
    bump_guard(annotation.revision)?;
    Ok(annotation)
}

/// Adds an annotation. Idempotent: a retry with the same id and content
/// returns the stored one (`created: false`); other content is a conflict.
pub fn create_annotation(
    connection: &mut Connection,
    new: NewAnnotation,
    now_ms: i64,
) -> Result<(Annotation, bool)> {
    uuid(&new.id, "id")?;
    uuid(&new.resource_id, "resourceId")?;
    let body = body(&new.body)?;
    let position = label(new.position_label.as_deref(), "positionLabel")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = annotation(&transaction, &new.id)? {
        if existing.resource_id == new.resource_id
            && existing.body == body
            && existing.position_label == position
        {
            return Ok((existing, false));
        }
        return Err(AppError::new(ErrorCode::Conflict));
    }
    require_active_resource(&transaction, &new.resource_id, "resourceId")?;
    let count: i64 = transaction.query_row(
        "SELECT count(*) FROM resource_annotations WHERE resource_id = ?1",
        [&new.resource_id],
        |row| row.get(0),
    )?;
    if count >= MAX_ANNOTATIONS {
        return Err(AppError::validation("annotations"));
    }
    transaction.execute(
        "INSERT INTO resource_annotations (id, resource_id, body, position_label, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![new.id, new.resource_id, body, position, now_ms],
    )?;
    let created = annotation(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_annotation(
    connection: &mut Connection,
    edit: AnnotationEdit,
    now_ms: i64,
) -> Result<(Annotation, bool)> {
    uuid(&edit.id, "id")?;
    let body = body(&edit.body)?;
    let position = label(edit.position_label.as_deref(), "positionLabel")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = current_annotation(&transaction, &edit.id, edit.expected_revision)?;
    if current.body == body && current.position_label == position {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE resource_annotations SET body = ?2, position_label = ?3, updated_at = ?4,
             revision = revision + 1 WHERE id = ?1",
        params![edit.id, body, position, now_ms],
    )?;
    let edited = annotation(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((edited, true))
}

/// Deletes an annotation the user chose to remove (revision-checked).
/// Returns the resource it belonged to.
pub fn delete_annotation(connection: &mut Connection, target: AnnotationRef) -> Result<String> {
    uuid(&target.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = current_annotation(&transaction, &target.id, target.expected_revision)?;
    transaction.execute(
        "DELETE FROM resource_annotations WHERE id = ?1",
        [&target.id],
    )?;
    transaction.commit()?;
    Ok(current.resource_id)
}

// ---- Topic and note links ----

pub fn topic_links(connection: &Connection) -> Result<Vec<TopicLink>> {
    let mut statement = connection.prepare(
        "SELECT topic_id, resource_id FROM topic_resources ORDER BY created_at, topic_id, resource_id",
    )?;
    let links = statement
        .query_map([], |row| {
            Ok(TopicLink {
                topic_id: row.get(0)?,
                resource_id: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(links)
}

pub fn note_links(connection: &Connection) -> Result<Vec<NoteLink>> {
    let mut statement = connection.prepare(
        "SELECT note_id, resource_id FROM note_resources ORDER BY created_at, note_id, resource_id",
    )?;
    let links = statement
        .query_map([], |row| {
            Ok(NoteLink {
                note_id: row.get(0)?,
                resource_id: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(links)
}

/// An active row in `table` (`learning_topics` or `notes`), else a
/// validation error on `field`.
fn require_active_target(
    connection: &Connection,
    table: &str,
    id: &str,
    field: &'static str,
) -> Result<()> {
    uuid(id, field)?;
    let active: bool = connection.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1 AND archived_at IS NULL)"),
        [id],
        |row| row.get(0),
    )?;
    if active {
        Ok(())
    } else {
        Err(AppError::validation(field))
    }
}

/// Links a resource to an active learning topic (`topic_resources`).
/// Idempotent: returns whether this call added the link.
pub fn link_topic(connection: &mut Connection, link: TopicLink, now_ms: i64) -> Result<bool> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active_resource(&transaction, &link.resource_id, "resourceId")?;
    require_active_target(&transaction, "learning_topics", &link.topic_id, "topicId")?;
    let added = transaction.execute(
        "INSERT INTO topic_resources (topic_id, resource_id, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (topic_id, resource_id) DO NOTHING",
        params![link.topic_id, link.resource_id, now_ms],
    )? == 1;
    transaction.commit()?;
    Ok(added)
}

/// Removes a topic link (archived topics and resources included). Idempotent.
pub fn unlink_topic(connection: &mut Connection, link: TopicLink) -> Result<bool> {
    uuid(&link.resource_id, "resourceId")?;
    uuid(&link.topic_id, "topicId")?;
    Ok(connection.execute(
        "DELETE FROM topic_resources WHERE topic_id = ?1 AND resource_id = ?2",
        params![link.topic_id, link.resource_id],
    )? == 1)
}

/// References a resource from an active note. Idempotent.
pub fn link_note(connection: &mut Connection, link: NoteLink, now_ms: i64) -> Result<bool> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active_resource(&transaction, &link.resource_id, "resourceId")?;
    require_active_target(&transaction, "notes", &link.note_id, "noteId")?;
    let added = transaction.execute(
        "INSERT INTO note_resources (note_id, resource_id, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (note_id, resource_id) DO NOTHING",
        params![link.note_id, link.resource_id, now_ms],
    )? == 1;
    transaction.commit()?;
    Ok(added)
}

/// Removes a note reference. Idempotent.
pub fn unlink_note(connection: &mut Connection, link: NoteLink) -> Result<bool> {
    uuid(&link.resource_id, "resourceId")?;
    uuid(&link.note_id, "noteId")?;
    Ok(connection.execute(
        "DELETE FROM note_resources WHERE note_id = ?1 AND resource_id = ?2",
        params![link.note_id, link.resource_id],
    )? == 1)
}

// ---- Duplicate hints ----

/// Lowercase words of a title, for comparison.
pub fn title_key(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn site_key(normalized: &str) -> Option<String> {
    let host = resources::host(normalized)?;
    Some(host.strip_prefix("www.").unwrap_or(&host).to_owned())
}

const TRACKING: &[&str] = &["fbclid", "gclid", "mc_cid", "mc_eid", "ref", "si", "igshid"];

/// A normalized URL without scheme, `www.`, trailing slash or tracking
/// parameters. Two different URLs with the same key are probably the same
/// page.
pub fn address_key(normalized: &str) -> String {
    let rest = normalized
        .split_once("://")
        .map_or(normalized, |(_, rest)| rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair
                .split('=')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            !pair.is_empty() && !name.starts_with("utm_") && !TRACKING.contains(&name.as_str())
        })
        .collect();
    let path = path.trim_end_matches('/');
    if kept.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

struct Candidate {
    id: String,
    title: String,
    normalized_url: Option<String>,
    file_name: Option<String>,
    archived: bool,
}

fn candidates(connection: &Connection) -> Result<Vec<Candidate>> {
    let mut statement = connection.prepare(
        "SELECT r.id, r.title, r.normalized_url, a.original_name, r.archived_at IS NOT NULL
         FROM resources r LEFT JOIN attachments a ON a.id = r.attachment_id ORDER BY r.created_at, r.id",
    )?;
    let candidates = statement
        .query_map([], |row| {
            Ok(Candidate {
                id: row.get(0)?,
                title: row.get(1)?,
                normalized_url: row.get(2)?,
                file_name: row.get(3)?,
                archived: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(candidates)
}

fn ordered_pair<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Conservative duplicate hints for one resource, minus dismissed pairs.
pub fn duplicate_hints(connection: &Connection, resource_id: &str) -> Result<Vec<DuplicateHint>> {
    uuid(resource_id, "resourceId")?;
    let all = candidates(connection)?;
    let Some(subject) = all.iter().find(|candidate| candidate.id == resource_id) else {
        return Err(AppError::new(ErrorCode::NotFound));
    };
    let dismissed: HashSet<String> = {
        let mut statement = connection.prepare(
            "SELECT CASE WHEN resource_id = ?1 THEN other_resource_id ELSE resource_id END
             FROM resource_duplicate_dismissals WHERE resource_id = ?1 OR other_resource_id = ?1",
        )?;
        let ids = statement
            .query_map([resource_id], |row| row.get(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        ids
    };
    let title = title_key(&subject.title);
    let mut hints = Vec::new();
    for other in &all {
        if other.id == subject.id || dismissed.contains(&other.id) {
            continue;
        }
        let reason = match (
            &subject.normalized_url,
            &other.normalized_url,
            &subject.file_name,
            &other.file_name,
        ) {
            (Some(mine), Some(theirs), _, _) => {
                if address_key(mine) == address_key(theirs) {
                    Some(HintReason::SimilarAddress)
                } else if !title.is_empty()
                    && title == title_key(&other.title)
                    && site_key(mine) == site_key(theirs)
                {
                    Some(HintReason::SameTitleAndHost)
                } else {
                    None
                }
            }
            (_, _, Some(mine), Some(theirs)) if mine.to_lowercase() == theirs.to_lowercase() => {
                Some(HintReason::SameFileName)
            }
            _ => None,
        };
        if let Some(reason) = reason {
            hints.push(DuplicateHint {
                resource_id: other.id.clone(),
                title: other.title.clone(),
                reason,
                archived: other.archived,
            });
        }
    }
    // Strongest evidence first, then by title and id, so the order never
    // depends on how SQLite returns rows saved in the same millisecond.
    let strength = |reason: HintReason| match reason {
        HintReason::SimilarAddress => 0,
        HintReason::SameTitleAndHost => 1,
        HintReason::SameFileName => 2,
    };
    hints.sort_by(|a, b| {
        strength(a.reason)
            .cmp(&strength(b.reason))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.resource_id.cmp(&b.resource_id))
    });
    Ok(hints)
}

/// Records that two resources are not duplicates. Idempotent.
pub fn dismiss_hint(
    connection: &mut Connection,
    dismissal: DuplicateDismissal,
    now_ms: i64,
) -> Result<bool> {
    uuid(&dismissal.resource_id, "resourceId")?;
    uuid(&dismissal.other_resource_id, "otherResourceId")?;
    if dismissal.resource_id == dismissal.other_resource_id {
        return Err(AppError::validation("otherResourceId"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    resource_state(&transaction, &dismissal.resource_id)?;
    resource_state(&transaction, &dismissal.other_resource_id)?;
    let (first, second) = ordered_pair(&dismissal.resource_id, &dismissal.other_resource_id);
    let added = transaction.execute(
        "INSERT INTO resource_duplicate_dismissals (resource_id, other_resource_id, created_at)
         VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
        params![first, second, now_ms],
    )? == 1;
    transaction.commit()?;
    Ok(added)
}

// ---- Enrichment ----

pub fn enrichment(connection: &Connection, resource_id: &str) -> Result<Enrichment> {
    uuid(resource_id, "resourceId")?;
    let (title, normalized, file_name): (String, Option<String>, Option<String>) = connection
        .query_row(
            "SELECT r.title, r.normalized_url, a.original_name
             FROM resources r LEFT JOIN attachments a ON a.id = r.attachment_id WHERE r.id = ?1",
            [resource_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    let (metadata, raw_title) = match (&normalized, &file_name) {
        (Some(url), _) => (metadata::for_link(url), metadata::raw_link_title(url)),
        (_, Some(name)) => (metadata::for_file(name), name.clone()),
        _ => (metadata::for_file(&title), title.clone()),
    };
    let suggested_title =
        (title == raw_title && metadata.title != title && !metadata.title.is_empty())
            .then(|| metadata.title.clone());
    Ok(Enrichment {
        resource_id: resource_id.to_owned(),
        annotations: annotations(connection, resource_id)?,
        duplicate_hints: duplicate_hints(connection, resource_id)?,
        metadata,
        suggested_title,
        collection_ids: super::collections::for_resource(connection, resource_id)?,
    })
}

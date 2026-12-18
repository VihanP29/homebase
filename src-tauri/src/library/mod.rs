//! Library enrichment (M4 Agent N). Migration `021_library.sql` on top of
//! the canonical `resources` rows (013/016, Agent J) and 017's collection and
//! topic link tables.
//!
//! - Collections: ordered, archivable groups of resources. A resource can be
//!   in many collections and appears once per collection.
//! - Per resource: estimated minutes and a resume position with their own
//!   revision (`details_revision`), annotations, note references, topic links
//!   (`topic_resources`, shared with Agent K) and conservative duplicate hints.
//! - Recently accessed resources and the "Continue" list.
//!
//! Resource rows are read with plain SQL here; `crate::resources` stays the
//! owner of their core fields. Nothing in this module touches the network:
//! metadata is derived from the URL or file name (see [`metadata`]).
//!
//! Membership, ordering and links are idempotent set operations that do not
//! change a revision (as with project links, ADR-042). Field edits, archiving
//! and annotation changes are revision-checked.

pub mod collections;
pub mod enrich;
pub mod metadata;
#[cfg(test)]
mod tests;

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::{capture::uuid, AppError, ErrorCode, Result};

pub use collections::{
    Collection, CollectionArchive, CollectionEdit, CollectionOrder, MemberOrder, Membership,
    NewCollection,
};
pub use enrich::{
    Annotation, AnnotationEdit, AnnotationRef, DetailsEdit, DuplicateDismissal, DuplicateHint,
    Enrichment, HintReason, NewAnnotation, NoteLink, RecentResource, ResourceDetails, TopicLink,
};

/// A learning topic a resource can link to (017 `learning_topics`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicOption {
    pub id: String,
    pub title: String,
    pub state: String,
    pub archived: bool,
}

/// A note a resource can be referenced from (006 `notes`). Private notes show
/// only their title, never their body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteOption {
    pub id: String,
    pub title: String,
    pub private: bool,
    pub archived: bool,
}

/// Everything the Library's enrichment surfaces read at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// One entry per resource (archived ones included).
    pub details: Vec<ResourceDetails>,
    /// Active collections in user order, then archived ones.
    pub collections: Vec<Collection>,
    pub topics: Vec<TopicOption>,
    pub topic_links: Vec<TopicLink>,
    /// Active notes, most recently updated first, plus archived notes that
    /// are still referenced.
    pub notes: Vec<NoteOption>,
    pub note_links: Vec<NoteLink>,
    /// Active, unfinished resources with a resume position, most recently
    /// updated position first.
    pub continue_ids: Vec<String>,
}

/// Notes listed for linking. Older notes stay reachable from the note itself.
const NOTE_OPTIONS_LIMIT: i64 = 500;

/// Status of a resource for the rules in this module.
pub(crate) fn resource_state(connection: &Connection, id: &str) -> Result<bool> {
    let archived: Option<bool> = connection
        .query_row(
            "SELECT archived_at IS NOT NULL FROM resources WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    archived.ok_or(AppError::new(ErrorCode::NotFound))
}

/// An existing, active resource for a write: missing is `not_found`,
/// archived (read-only) is `conflict`.
pub(crate) fn require_active_resource(
    connection: &Connection,
    id: &str,
    field: &'static str,
) -> Result<()> {
    uuid(id, field)?;
    if resource_state(connection, id)? {
        Err(AppError::new(ErrorCode::Conflict))
    } else {
        Ok(())
    }
}

pub fn topic_options(connection: &Connection) -> Result<Vec<TopicOption>> {
    let mut statement = connection.prepare(
        "SELECT id, title, state, archived_at IS NOT NULL FROM learning_topics
         ORDER BY archived_at IS NOT NULL, title COLLATE NOCASE, id",
    )?;
    let topics = statement
        .query_map([], |row| {
            Ok(TopicOption {
                id: row.get(0)?,
                title: row.get(1)?,
                state: row.get(2)?,
                archived: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(topics)
}

pub fn note_options(connection: &Connection) -> Result<Vec<NoteOption>> {
    let mut statement = connection.prepare(
        "SELECT id,
            CASE WHEN privacy = 'private' THEN coalesce(title, 'Private note')
                 ELSE coalesce(title, nullif(substr(trim(body), 1, 80), ''), 'Untitled note') END,
            privacy = 'private', archived_at IS NOT NULL
         FROM notes
         WHERE id IN (SELECT note_id FROM note_resources)
            OR id IN (SELECT id FROM notes WHERE archived_at IS NULL
                      ORDER BY updated_at DESC, id LIMIT ?1)
         ORDER BY archived_at IS NOT NULL, updated_at DESC, id",
    )?;
    let notes = statement
        .query_map([NOTE_OPTIONS_LIMIT], |row| {
            Ok(NoteOption {
                id: row.get(0)?,
                title: row.get(1)?,
                private: row.get(2)?,
                archived: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(notes)
}

pub fn overview(connection: &Connection) -> Result<Overview> {
    Ok(Overview {
        details: enrich::all_details(connection)?,
        collections: collections::list(connection)?,
        topics: topic_options(connection)?,
        topic_links: enrich::topic_links(connection)?,
        notes: note_options(connection)?,
        note_links: enrich::note_links(connection)?,
        continue_ids: enrich::continue_ids(connection)?,
    })
}

/// Checks the schema `021_library.sql` introduced (from version 21 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT estimated_minutes, resume_position, resume_updated_at, details_revision
         FROM resources LIMIT 0",
        "SELECT id, resource_id, body, position_label, created_at, updated_at, revision
         FROM resource_annotations LIMIT 0",
        "SELECT note_id, resource_id, created_at FROM note_resources LIMIT 0",
        "SELECT resource_id, other_resource_id, created_at FROM resource_duplicate_dismissals LIMIT 0",
        "SELECT collection_id, resource_id, position, created_at FROM collection_resources LIMIT 0",
        "SELECT topic_id, resource_id, created_at FROM topic_resources LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    Ok(())
}

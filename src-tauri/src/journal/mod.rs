//! Journal (M5 Agent O): personal reflections, thoughts and memories
//! (PROJECT_BRIEF §16). Core rows live in 022's `journal_entries` (ADR-050);
//! `023_journal.sql` adds templates, tags, attachments and typed links.
//!
//! Privacy rules:
//! - Entries are private by default; per-entry rediscovery consent is off by
//!   default.
//! - Journal text (title, body, tags, template text) never reaches global
//!   search, activity metadata, widget payloads or summaries. 022's search
//!   view indexes a date title only; the Journal's own search runs here,
//!   in-page, over the user's entries.
//! - The activity event `journal.entry_created` carries no text.

pub mod links;
pub mod summary;
pub mod templates;
#[cfg(test)]
mod tests;
mod write;

use std::collections::HashMap;

use rusqlite::{Connection, Row};
use serde::{Deserialize, Serialize};

use crate::{
    capture::{attachments, Attachment},
    tags::Tag,
    tasks::uuid,
    AppError, ErrorCode, Result,
};

pub use links::{link_targets, EntryLink, LinkInput, LinkTarget, LinkTargetQuery};
pub use summary::{day_activity, ActivityLine, DayActivity, DayActivityQuery};
pub use templates::{
    create_template, delete_template, edit_template, list_templates, NewTemplate, Template,
    TemplateDelete, TemplateEdit,
};
pub use write::{create, delete, edit, set_archived, CreateResult, DeleteResult};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_BODY_CHARS: usize = 200_000;
pub const MAX_ATTACHMENTS: usize = 20;
pub const MAX_LINKS: usize = 50;
pub const MAX_QUERY_CHARS: usize = 200;
pub const MAX_SEARCH_RESULTS: usize = 100;
pub const EXCERPT_CHARS: usize = 140;
pub const SNIPPET_CHARS: usize = 60;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub(crate) fn parse(value: &str) -> rusqlite::Result<Self> {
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
pub(crate) use text_enum;

text_enum!(EntryType {
    Daily => "daily",
    Quick => "quick",
    Reflection => "reflection",
    Weekly => "weekly",
    Memory => "memory",
    Project => "project",
    Learning => "learning",
});

// The enum comes from `text_enum!`, which cannot carry `#[default]`.
#[allow(clippy::derivable_impls)]
impl Default for EntryType {
    fn default() -> Self {
        Self::Daily
    }
}

text_enum!(Privacy {
    Private => "private",
    Standard => "standard",
});

#[allow(clippy::derivable_impls)]
impl Default for Privacy {
    /// Private by default (ADR-050).
    fn default() -> Self {
        Self::Private
    }
}

/// A full entry, for the Journal editor only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub local_date: String,
    pub entry_type: EntryType,
    pub title: Option<String>,
    /// Markdown text.
    pub body: String,
    pub mood: Option<u8>,
    pub energy: Option<u8>,
    pub privacy: Privacy,
    pub allow_rediscovery: bool,
    pub tags: Vec<Tag>,
    /// In display order.
    pub attachments: Vec<Attachment>,
    /// In display order, with titles resolved at read time.
    pub links: Vec<EntryLink>,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

/// An entry in the Journal's own lists (never used by widgets or summaries).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntrySummary {
    pub id: String,
    pub local_date: String,
    pub entry_type: EntryType,
    pub title: Option<String>,
    /// The start of the body as plain text, for the in-page list.
    pub excerpt: String,
    pub mood: Option<u8>,
    pub energy: Option<u8>,
    pub privacy: Privacy,
    pub allow_rediscovery: bool,
    pub tags: Vec<Tag>,
    pub attachment_count: i64,
    pub link_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayCount {
    pub date: String,
    pub count: i64,
}

/// One month of the Journal: calendar counts and that month's entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub month: String,
    /// Days with at least one entry (archived ones only when requested).
    pub days: Vec<DayCount>,
    /// Newest day first, then newest created.
    pub entries: Vec<EntrySummary>,
    /// Tags used by any journal entry, for the editor's suggestions.
    pub tags: Vec<Tag>,
}

/// Where a search query matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchField {
    Title,
    Body,
    Tags,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub entry: EntrySummary,
    pub matched: Vec<MatchField>,
    /// Body text around the first body match (or the excerpt).
    pub snippet: String,
}

/// The Home widget's payload: counts and dates only, never entry text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub date: String,
    pub today_count: i64,
    pub last_entry_date: Option<String>,
    pub total_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEntry {
    /// Client-generated so a retried create returns the same entry.
    pub id: String,
    pub local_date: String,
    #[serde(default)]
    pub entry_type: EntryType,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub mood: Option<u8>,
    #[serde(default)]
    pub energy: Option<u8>,
    #[serde(default)]
    pub privacy: Privacy,
    #[serde(default)]
    pub allow_rediscovery: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub attachment_ids: Vec<String>,
    #[serde(default)]
    pub links: Vec<LinkInput>,
}

/// Full replacement of an entry's editable fields, guarded by its revision.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntryEdit {
    pub id: String,
    pub expected_revision: i64,
    pub local_date: String,
    pub entry_type: EntryType,
    pub title: Option<String>,
    pub body: String,
    pub mood: Option<u8>,
    pub energy: Option<u8>,
    pub privacy: Privacy,
    pub allow_rediscovery: bool,
    pub tags: Vec<String>,
    pub attachment_ids: Vec<String>,
    pub links: Vec<LinkInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveChange {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// Permanent delete. `confirmed` must be true.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteRequest {
    pub id: String,
    pub expected_revision: i64,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntryId {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MonthQuery {
    /// `YYYY-MM`.
    pub month: String,
    #[serde(default)]
    pub include_archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchQuery {
    pub query: String,
    #[serde(default)]
    pub include_archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StatusQuery {
    /// The caller's local today.
    pub date: String,
}

// ---- Validation ----

pub(crate) fn local_date(value: &str, field: &'static str) -> Result<String> {
    crate::time::date(value, field)?;
    Ok(value.to_owned())
}

pub(crate) fn title(value: Option<&str>) -> Result<Option<String>> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) if value.chars().count() > MAX_TITLE_CHARS => {
            Err(AppError::validation("title"))
        }
        Some(value) => Ok(Some(value.to_owned())),
    }
}

pub(crate) fn body(value: &str) -> Result<()> {
    if value.chars().count() > MAX_BODY_CHARS {
        return Err(AppError::validation("body"));
    }
    Ok(())
}

pub(crate) fn scale(value: Option<u8>, field: &'static str) -> Result<Option<u8>> {
    match value {
        Some(level) if !(1..=5).contains(&level) => Err(AppError::validation(field)),
        other => Ok(other),
    }
}

/// Validated, deduplicated stored attachments, in the requested order.
pub(crate) fn attachment_list(connection: &Connection, ids: &[String]) -> Result<Vec<Attachment>> {
    if ids.len() > MAX_ATTACHMENTS {
        return Err(AppError::validation("attachmentIds"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if !seen.insert(id.as_str()) {
            return Err(AppError::validation("attachmentIds"));
        }
        out.push(attachments::require(connection, id, "attachmentIds")?);
    }
    Ok(out)
}

fn month_bounds(month: &str) -> Result<String> {
    let valid = month.len() == 7
        && month.as_bytes()[4] == b'-'
        && crate::time::date(&format!("{month}-01"), "month").is_ok();
    if !valid {
        return Err(AppError::validation("month"));
    }
    Ok(month.to_owned())
}

// ---- Reads ----

/// Plain-text start of a Markdown body: the first non-empty lines without
/// heading, list or quote markers.
pub fn excerpt(body: &str) -> String {
    let mut out = String::new();
    for line in body.lines() {
        let line = line
            .trim()
            .trim_start_matches(['#', '>', '-', '*', '+'])
            .trim();
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&line.replace("**", "").replace('`', ""));
        if out.chars().count() >= EXCERPT_CHARS {
            break;
        }
    }
    crate::capture::truncate(&out, EXCERPT_CHARS)
}

const SUMMARY: &str = "SELECT e.id, e.local_date, e.entry_type, e.title, e.body, e.mood, e.energy,
        e.privacy, e.allow_rediscovery, e.created_at, e.updated_at, e.archived_at, e.revision,
        (SELECT count(*) FROM journal_entry_attachments a WHERE a.entry_id = e.id),
        (SELECT count(*) FROM journal_entry_links l WHERE l.entry_id = e.id)
    FROM journal_entries e";

/// A summary row and its full body (the body never leaves this module except
/// through the editor's `Entry` and in-page search).
fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<(EntrySummary, String)> {
    let body: String = row.get(4)?;
    Ok((
        EntrySummary {
            id: row.get(0)?,
            local_date: row.get(1)?,
            entry_type: EntryType::parse(&row.get::<_, String>(2)?)?,
            title: row.get(3)?,
            excerpt: excerpt(&body),
            mood: row.get(5)?,
            energy: row.get(6)?,
            privacy: Privacy::parse(&row.get::<_, String>(7)?)?,
            allow_rediscovery: row.get::<_, i64>(8)? == 1,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
            archived_at: row.get(11)?,
            revision: row.get(12)?,
            attachment_count: row.get(13)?,
            link_count: row.get(14)?,
            tags: Vec::new(),
        },
        body,
    ))
}

fn entry_tags(connection: &Connection) -> Result<HashMap<String, Vec<Tag>>> {
    let mut statement = connection.prepare(
        "SELECT jt.entry_id, t.id, t.name FROM journal_entry_tags jt
         JOIN tags t ON t.id = jt.tag_id ORDER BY t.normalized_name",
    )?;
    let mut tags: HashMap<String, Vec<Tag>> = HashMap::new();
    for row in statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Tag {
                id: row.get(1)?,
                name: row.get(2)?,
            },
        ))
    })? {
        let (entry, tag) = row?;
        tags.entry(entry).or_default().push(tag);
    }
    Ok(tags)
}

fn summaries(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<(EntrySummary, String)>> {
    let mut statement = connection.prepare(&format!(
        "{SUMMARY} {filter} ORDER BY e.local_date DESC, e.created_at DESC, e.id"
    ))?;
    let mut rows = statement
        .query_map(args, summary_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if rows.is_empty() {
        return Ok(rows);
    }
    let mut tags = entry_tags(connection)?;
    for (summary, _) in &mut rows {
        summary.tags = tags.remove(&summary.id).unwrap_or_default();
    }
    Ok(rows)
}

fn used_tags(connection: &Connection) -> Result<Vec<Tag>> {
    let mut statement = connection.prepare(
        "SELECT DISTINCT t.id, t.name, t.normalized_name FROM tags t
         JOIN journal_entry_tags jt ON jt.tag_id = t.id ORDER BY t.normalized_name",
    )?;
    let tags = statement
        .query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tags)
}

pub fn month(connection: &Connection, query: &MonthQuery) -> Result<Month> {
    let month = month_bounds(&query.month)?;
    let archived = if query.include_archived {
        ""
    } else {
        " AND e.archived_at IS NULL"
    };
    let entries: Vec<EntrySummary> = summaries(
        connection,
        &format!("WHERE substr(e.local_date, 1, 7) = ?1{archived}"),
        &[&month],
    )?
    .into_iter()
    .map(|(summary, _)| summary)
    .collect();
    let mut days: Vec<DayCount> = Vec::new();
    for entry in entries.iter().rev() {
        match days.last_mut() {
            Some(day) if day.date == entry.local_date => day.count += 1,
            _ => days.push(DayCount {
                date: entry.local_date.clone(),
                count: 1,
            }),
        }
    }
    Ok(Month {
        month,
        days,
        entries,
        tags: used_tags(connection)?,
    })
}

fn tags_of(connection: &Connection, id: &str) -> Result<Vec<Tag>> {
    let mut statement = connection.prepare(
        "SELECT t.id, t.name FROM journal_entry_tags jt JOIN tags t ON t.id = jt.tag_id
         WHERE jt.entry_id = ?1 ORDER BY t.normalized_name",
    )?;
    let tags = statement
        .query_map([id], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tags)
}

fn attachments_of(connection: &Connection, id: &str) -> Result<Vec<Attachment>> {
    let mut statement = connection.prepare(
        "SELECT a.id, a.original_name, a.mime_type, a.byte_size, a.created_at
         FROM journal_entry_attachments ja JOIN attachments a ON a.id = ja.attachment_id
         WHERE ja.entry_id = ?1 ORDER BY ja.position, a.id",
    )?;
    let rows = statement
        .query_map([id], |row| attachments::from_row(row, 0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().flatten().collect())
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<Entry>> {
    uuid(id, "id")?;
    let row = connection.query_row(
        "SELECT id, local_date, entry_type, title, body, mood, energy, privacy, allow_rediscovery,
                created_at, updated_at, archived_at, revision
         FROM journal_entries WHERE id = ?1",
        [id],
        |row| {
            Ok(Entry {
                id: row.get(0)?,
                local_date: row.get(1)?,
                entry_type: EntryType::parse(&row.get::<_, String>(2)?)?,
                title: row.get(3)?,
                body: row.get(4)?,
                mood: row.get(5)?,
                energy: row.get(6)?,
                privacy: Privacy::parse(&row.get::<_, String>(7)?)?,
                allow_rediscovery: row.get::<_, i64>(8)? == 1,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
                archived_at: row.get(11)?,
                revision: row.get(12)?,
                tags: Vec::new(),
                attachments: Vec::new(),
                links: Vec::new(),
            })
        },
    );
    let mut entry = match row {
        Ok(entry) => entry,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    entry.tags = tags_of(connection, id)?;
    entry.attachments = attachments_of(connection, id)?;
    entry.links = links::of_entry(connection, id)?;
    Ok(Some(entry))
}

pub fn require(connection: &Connection, id: &str) -> Result<Entry> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

fn snippet(body: &str, needle: &str) -> Option<String> {
    let lower: Vec<char> = body.chars().flat_map(char::to_lowercase).collect();
    let original: Vec<char> = body.chars().collect();
    // Lowercasing can change length for a few scripts; fall back to the start.
    if lower.len() != original.len() {
        return None;
    }
    let needle: Vec<char> = needle.chars().collect();
    let at = lower
        .windows(needle.len())
        .position(|window| window == needle.as_slice())?;
    let start = at.saturating_sub(SNIPPET_CHARS);
    let end = (at + needle.len() + SNIPPET_CHARS).min(original.len());
    let mut text: String = original[start..end].iter().collect();
    text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        text.insert(0, '…');
    }
    if end < original.len() {
        text.push('…');
    }
    Some(text)
}

/// The Journal's private, in-page search over each entry's title, body and
/// tags. Case-insensitive substring match; newest first. Never touches the
/// global search index.
pub fn search(connection: &Connection, query: &SearchQuery) -> Result<Vec<SearchHit>> {
    let needle = query.query.trim();
    if needle.is_empty() || needle.chars().count() > MAX_QUERY_CHARS {
        return Err(AppError::validation("query"));
    }
    let needle = needle.to_lowercase();
    let filter = if query.include_archived {
        ""
    } else {
        "WHERE e.archived_at IS NULL"
    };
    let mut hits = Vec::new();
    for (entry, body) in summaries(connection, filter, &[])? {
        let mut matched = Vec::new();
        if entry
            .title
            .as_deref()
            .is_some_and(|title| title.to_lowercase().contains(&needle))
        {
            matched.push(MatchField::Title);
        }
        let in_body = body.to_lowercase().contains(&needle);
        if in_body {
            matched.push(MatchField::Body);
        }
        if entry
            .tags
            .iter()
            .any(|tag| tag.name.to_lowercase().contains(&needle))
        {
            matched.push(MatchField::Tags);
        }
        if matched.is_empty() {
            continue;
        }
        let snippet = in_body
            .then(|| snippet(&body, &needle))
            .flatten()
            .unwrap_or_else(|| entry.excerpt.clone());
        hits.push(SearchHit {
            entry,
            matched,
            snippet,
        });
        if hits.len() == MAX_SEARCH_RESULTS {
            break;
        }
    }
    Ok(hits)
}

/// Counts and dates for the Home widget. No titles, bodies or tags.
pub fn status(connection: &Connection, query: &StatusQuery) -> Result<Status> {
    let date = local_date(&query.date, "date")?;
    let (today_count, last_entry_date, total_count) = connection.query_row(
        "SELECT (SELECT count(*) FROM journal_entries WHERE local_date = ?1 AND archived_at IS NULL),
                (SELECT max(local_date) FROM journal_entries WHERE archived_at IS NULL),
                (SELECT count(*) FROM journal_entries WHERE archived_at IS NULL)",
        [&date],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok(Status {
        date,
        today_count,
        last_entry_date,
        total_count,
    })
}

/// Checks the schema `023_journal.sql` introduced (from version 23 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT id, name, entry_type, body, created_at, updated_at, revision
         FROM journal_templates LIMIT 0",
        "SELECT entry_id, tag_id, created_at FROM journal_entry_tags LIMIT 0",
        "SELECT entry_id, attachment_id, position, created_at FROM journal_entry_attachments LIMIT 0",
        "SELECT id, entry_id, target_type, target_id, task_id, project_id, milestone_id,
                learning_topic_id, resource_id, calendar_event_id, goal_id, position, created_at
         FROM journal_entry_links LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    Ok(())
}

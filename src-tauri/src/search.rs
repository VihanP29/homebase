//! Rebuildable full-text search projection and privacy-aware queries (ADR-019).
//! Owner: Agent D. Schema: `migrations/008_search.sql`.
//!
//! Domain tables are authoritative. Triggers keep `search_documents` and its
//! external-content FTS5 index `search_index` current inside each domain
//! transaction, and [`rebuild`] recreates both from the `search_sources` view.
//!
//! Privacy: private documents match on title only and never produce a body
//! snippet. The visibility filter is part of the candidate query, and snippets
//! are generated afterwards only for standard rows that were selected.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{AppError, ErrorCode, Result};

/// Longest accepted query, in characters.
pub const MAX_QUERY_CHARS: usize = 200;
/// Terms beyond this are ignored.
pub const MAX_TERMS: usize = 8;
pub const DEFAULT_LIMIT: u32 = 20;
pub const MAX_LIMIT: u32 = 50;

/// Highlight markers passed to FTS5 `highlight`/`snippet`. Control characters
/// keep markup out of the result: the UI receives plain text segments.
const OPEN: &str = "\u{2}";
const CLOSE: &str = "\u{3}";
const SNIPPET_TOKENS: i64 = 12;

const TRIGGERS: &[&str] = &[
    "search_documents_after_insert",
    "search_documents_after_delete",
    "search_documents_after_update",
    "search_tasks_after_insert",
    "search_tasks_after_update",
    "search_tasks_after_archive",
    "search_tasks_after_delete",
    "search_notes_after_insert",
    "search_notes_after_write",
    "search_notes_after_delete",
    "search_inbox_after_insert",
    "search_inbox_after_write",
    "search_inbox_after_delete",
];

/// Added by `010_calendar.sql`. Checked only for profiles at version 10 or
/// later, so an older profile still validates before it is upgraded.
pub const CALENDAR_TRIGGERS: &[&str] = &[
    "search_calendar_after_insert",
    "search_calendar_after_update",
    "search_calendar_after_delete",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchRequest {
    pub query: String,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// A run of display text; `highlight` marks a matched term.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub text: String,
    pub highlight: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    /// Registry value, e.g. `task`. The client maps it to a route.
    pub entity_type: String,
    /// Route parameter, e.g. `#tasks/<entityId>`.
    pub entity_id: String,
    pub title: String,
    pub title_segments: Vec<Segment>,
    /// Body excerpt around a match. Always `None` for private documents.
    pub snippet: Option<Vec<Segment>>,
}

/// FTS5 match expressions built from user text. User syntax is never passed
/// through: terms are reduced to letters and digits, quoted, and only the last
/// term is a prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchQuery {
    /// Title and body, for standard documents.
    pub all: String,
    /// Title only, for private documents.
    pub title: String,
}

/// Splits user text into at most [`MAX_TERMS`] alphanumeric terms. Everything
/// else (quotes, operators, column filters, `*`, `^`, parentheses) separates
/// terms, so `NEAR(a b)` becomes the terms `NEAR`, `a`, `b`.
pub fn terms(query: &str) -> Vec<String> {
    query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .take(MAX_TERMS)
        .map(str::to_owned)
        .collect()
}

/// Returns `None` when the text has no searchable terms.
pub fn match_query(query: &str) -> Option<MatchQuery> {
    let terms = terms(query);
    let last = terms.len().checked_sub(1)?;
    let phrase = |index: usize, term: &str| {
        // Terms contain no quotes; doubling is defensive.
        let quoted = format!("\"{}\"", term.replace('"', "\"\""));
        if index == last {
            format!("{quoted}*")
        } else {
            quoted
        }
    };
    let all = terms
        .iter()
        .enumerate()
        .map(|(index, term)| phrase(index, term))
        .collect::<Vec<_>>()
        .join(" ");
    let title = terms
        .iter()
        .enumerate()
        .map(|(index, term)| format!("title : {}", phrase(index, term)))
        .collect::<Vec<_>>()
        .join(" ");
    Some(MatchQuery { all, title })
}

/// Global search across indexed entities. Results are ordered by relevance
/// (bm25, titles weighted), then most recently updated, then a stable key.
pub fn search(connection: &Connection, request: &SearchRequest) -> Result<Vec<SearchResult>> {
    if request.query.chars().count() > MAX_QUERY_CHARS {
        return Err(AppError::validation("query"));
    }
    let limit = match request.limit {
        None => DEFAULT_LIMIT,
        Some(limit @ 1..=MAX_LIMIT) => limit,
        Some(_) => return Err(AppError::validation("limit")),
    };
    let Some(query) = match_query(&request.query) else {
        return Ok(Vec::new());
    };

    // Candidate selection. Visibility decides which match expression applies,
    // so private bodies cannot match, rank or be counted.
    let mut candidates = connection.prepare_cached(
        "SELECT d.id, d.visibility = 'private', bm25(search_index, 10.0, 1.0) AS score,
                d.updated_at AS updated, d.entity_type AS kind, d.entity_id AS entity
         FROM search_index JOIN search_documents d ON d.id = search_index.rowid
         WHERE search_index MATCH ?1 AND d.visibility = 'standard'
         UNION ALL
         SELECT d.id, d.visibility = 'private', bm25(search_index, 10.0, 1.0) AS score,
                d.updated_at AS updated, d.entity_type AS kind, d.entity_id AS entity
         FROM search_index JOIN search_documents d ON d.id = search_index.rowid
         WHERE search_index MATCH ?2 AND d.visibility = 'private'
         ORDER BY score, updated DESC, kind, entity
         LIMIT ?3",
    )?;
    let selected = candidates
        .query_map(params![query.all, query.title, limit], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    // Presentation for the selected rows only.
    let mut standard = connection.prepare_cached(&format!(
        "SELECT d.entity_type, d.entity_id, d.title,
                highlight(search_index, 0, ?3, ?4),
                CASE WHEN d.body <> '' THEN snippet(search_index, 1, ?3, ?4, '…', {SNIPPET_TOKENS}) END
         FROM search_index JOIN search_documents d ON d.id = search_index.rowid
         WHERE search_index MATCH ?1 AND search_index.rowid = ?2 AND d.visibility = 'standard'"
    ))?;
    let mut private = connection.prepare_cached(
        "SELECT d.entity_type, d.entity_id, d.title, highlight(search_index, 0, ?3, ?4), NULL
         FROM search_index JOIN search_documents d ON d.id = search_index.rowid
         WHERE search_index MATCH ?1 AND search_index.rowid = ?2 AND d.visibility = 'private'",
    )?;
    let mut results = Vec::with_capacity(selected.len());
    for (id, is_private) in selected {
        let (statement, expression) = if is_private {
            (&mut private, &query.title)
        } else {
            (&mut standard, &query.all)
        };
        let row = statement
            .query_row(params![expression, id, OPEN, CLOSE], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .optional()?;
        // A row can only disappear between the two statements if the index is
        // inconsistent; skip it rather than fail the whole search.
        let Some((entity_type, entity_id, title, marked_title, snippet)) = row else {
            continue;
        };
        let snippet = snippet
            .map(|text| segments(&text))
            .filter(|segments| segments.iter().any(|segment| segment.highlight));
        results.push(SearchResult {
            entity_type,
            entity_id,
            title,
            title_segments: segments(&marked_title),
            snippet,
        });
    }
    Ok(results)
}

/// Converts marker-delimited FTS5 output into plain text segments. Marker
/// characters never reach the client.
pub fn segments(marked: &str) -> Vec<Segment> {
    let mut output: Vec<Segment> = Vec::new();
    let mut highlight = false;
    let mut current = String::new();
    let flush = |text: &mut String, highlight: bool, output: &mut Vec<Segment>| {
        if text.is_empty() {
            return;
        }
        match output.last_mut() {
            Some(last) if last.highlight == highlight => last.text.push_str(text),
            _ => output.push(Segment {
                text: text.clone(),
                highlight,
            }),
        }
        text.clear();
    };
    for character in marked.chars() {
        match character {
            '\u{2}' => {
                flush(&mut current, highlight, &mut output);
                highlight = true;
            }
            '\u{3}' => {
                flush(&mut current, highlight, &mut output);
                highlight = false;
            }
            other => current.push(other),
        }
    }
    flush(&mut current, highlight, &mut output);
    output
}

/// Recreates the projection and index from domain tables. Runs in a savepoint,
/// so it is atomic on its own and composes with a caller's transaction.
///
/// The index is first rebuilt from `search_documents` (always possible for an
/// external-content table, even if the index is damaged), so the trigger-driven
/// deletes and inserts that follow operate on a consistent index. Unchanged
/// documents keep their rowids.
pub fn rebuild(connection: &Connection) -> Result<()> {
    connection.execute_batch("SAVEPOINT search_rebuild")?;
    let result = connection.execute_batch(
        "INSERT INTO search_index (search_index) VALUES ('rebuild');
         DELETE FROM search_documents
         WHERE (entity_type, entity_id, title, body, visibility, updated_at) NOT IN
               (SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources);
         INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
             SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources s
             WHERE NOT EXISTS (SELECT 1 FROM search_documents d
                               WHERE d.entity_type = s.entity_type AND d.entity_id = s.entity_id);",
    );
    match result {
        Ok(()) => {
            connection.execute_batch("RELEASE search_rebuild")?;
            Ok(())
        }
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK TO search_rebuild; RELEASE search_rebuild");
            Err(error.into())
        }
    }
}

/// Cheap structural check run on every profile open: tables, view and
/// triggers exist, and the index holds one entry per document.
pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, entity_type, entity_id, title, body, visibility, updated_at
         FROM search_documents LIMIT 0",
    )?;
    connection.prepare("SELECT entity_type FROM search_entity_types LIMIT 0")?;
    connection.prepare(
        "SELECT entity_type, entity_id, title, body, visibility, updated_at
         FROM search_sources LIMIT 0",
    )?;
    connection.prepare("SELECT rowid, title, body FROM search_index LIMIT 0")?;
    validate_triggers(connection, TRIGGERS)
}

/// Every named trigger exists exactly once.
pub fn validate_triggers(connection: &Connection, names: &[&str]) -> Result<()> {
    let mut trigger = connection
        .prepare("SELECT count(*) FROM sqlite_schema WHERE type = 'trigger' AND name = ?1")?;
    for name in names {
        let present: i64 = trigger.query_row([name], |row| row.get(0))?;
        if present != 1 {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
    }
    Ok(())
}

/// Cheap drift check between the projection and its FTS index. The index is
/// rebuildable, so drift is repaired at open (`repair_if_needed`) rather than
/// treated as an unusable profile.
pub fn index_consistent(connection: &Connection) -> Result<bool> {
    let (documents, indexed): (i64, i64) = connection.query_row(
        "SELECT (SELECT count(*) FROM search_documents), (SELECT count(*) FROM search_index_docsize)",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(documents == indexed)
}

/// Rebuilds the projection and index when the cheap check finds drift.
/// Returns whether a rebuild ran.
pub fn repair_if_needed(connection: &Connection) -> Result<bool> {
    if index_consistent(connection)? {
        return Ok(false);
    }
    rebuild(connection)?;
    Ok(true)
}

/// Thorough consistency check: the FTS5 index matches its content table and
/// the projection matches the domain tables exactly. O(n); for tests,
/// diagnostics and post-restore verification.
pub fn verify(connection: &Connection) -> Result<()> {
    validate_schema(connection)?;
    validate_triggers(connection, CALENDAR_TRIGGERS)?;
    if !index_consistent(connection)? {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    connection
        .execute(
            "INSERT INTO search_index (search_index, rank) VALUES ('integrity-check', 1)",
            [],
        )
        .map_err(|_| AppError::new(ErrorCode::Unavailable))?;
    let differences: i64 = connection.query_row(
        "SELECT count(*) FROM (
             SELECT * FROM (SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
                            EXCEPT
                            SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_documents)
             UNION ALL
             SELECT * FROM (SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_documents
                            EXCEPT
                            SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources))",
        [],
        |row| row.get(0),
    )?;
    if differences != 0 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use rusqlite::params;
    use uuid::Uuid;

    use super::*;
    use crate::{
        db::{self, Profile},
        tasks::{self, Archive, NewTask, TaskEdit, DEFAULT_LIST_ID},
    };

    const NOW: i64 = 1_800_000_000_000;

    fn profile() -> (tempfile::TempDir, Profile) {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        (temp, profile)
    }

    fn create(db: &mut Connection, title: &str) -> tasks::Task {
        tasks::create(
            db,
            NewTask {
                id: Uuid::new_v4().to_string(),
                title: title.into(),
                list_id: None,
                priority: None,
                due_date: None,
                planned_date: None,
            },
            NOW,
        )
        .unwrap()
        .0
    }

    fn edit(
        db: &mut Connection,
        task: &tasks::Task,
        title: &str,
        notes: &str,
        at: i64,
    ) -> tasks::Task {
        tasks::edit(
            db,
            TaskEdit {
                id: task.id.clone(),
                expected_revision: task.revision,
                list_id: task.list_id.clone(),
                title: title.into(),
                notes: notes.into(),
                priority: None,
                due_date: None,
                planned_date: None,
                parent_task_id: None,
                estimate_minutes: None,
                someday: false,
                stage: tasks::Stage::Todo,
                tags: Vec::new(),
            },
            at,
        )
        .unwrap()
        .0
    }

    fn find(db: &Connection, query: &str) -> Vec<SearchResult> {
        search(
            db,
            &SearchRequest {
                query: query.into(),
                limit: None,
            },
        )
        .unwrap()
    }

    fn ids(results: &[SearchResult]) -> Vec<&str> {
        results
            .iter()
            .map(|result| result.entity_id.as_str())
            .collect()
    }

    fn documents(db: &Connection) -> Vec<(String, String, String, String, String, i64)> {
        let mut statement = db
            .prepare(
                "SELECT entity_type, entity_id, title, body, visibility, updated_at
                 FROM search_documents ORDER BY entity_type, entity_id",
            )
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn fts_triggers_work_with_untrusted_schema() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let trusted: bool = db
            .pragma_query_value(None, "trusted_schema", |row| row.get(0))
            .unwrap();
        assert!(
            !trusted,
            "profile connections must run with trusted_schema = OFF"
        );
        let task = create(&mut db, "Renew passport");
        assert_eq!(ids(&find(&db, "passp")), [task.id.as_str()]);
        verify(&db).unwrap();
        // A fresh connection (as after restart) also runs the triggers.
        drop(db);
        let mut db = profile.open().unwrap();
        let other = create(&mut db, "Passport photos");
        assert_eq!(find(&db, "passport").len(), 2);
        assert!(ids(&find(&db, "photos")).contains(&other.id.as_str()));
        verify(&db).unwrap();
    }

    #[test]
    fn triggers_follow_insert_edit_archive_and_delete() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let task = create(&mut db, "Quarterly report");
        let keep = create(&mut db, "Water plants");
        verify(&db).unwrap();
        assert_eq!(ids(&find(&db, "quarterly")), [task.id.as_str()]);

        let task = edit(
            &mut db,
            &task,
            "Annual summary",
            "Collect receipts from Zoë",
            NOW + 1,
        );
        verify(&db).unwrap();
        assert!(find(&db, "quarterly").is_empty());
        assert_eq!(ids(&find(&db, "annual")), [task.id.as_str()]);
        let by_body = find(&db, "receipts");
        assert_eq!(ids(&by_body), [task.id.as_str()]);
        let snippet = by_body[0].snippet.as_ref().unwrap();
        assert!(snippet.iter().any(|s| s.highlight && s.text == "receipts"));
        // Diacritics are folded both ways.
        assert_eq!(ids(&find(&db, "zoe")), [task.id.as_str()]);

        // A status change keeps the document and refreshes its recency.
        tasks::set_status(
            &mut db,
            tasks::StatusChange {
                id: task.id.clone(),
                status: tasks::Status::Completed,
                operation_id: Uuid::new_v4().to_string(),
            },
            NOW + 2,
        )
        .unwrap();
        verify(&db).unwrap();
        assert_eq!(ids(&find(&db, "annual")), [task.id.as_str()]);

        let current: i64 = db
            .query_row(
                "SELECT revision FROM tasks WHERE id = ?1",
                [&task.id],
                |r| r.get(0),
            )
            .unwrap();
        tasks::archive(
            &mut db,
            Archive {
                id: task.id.clone(),
                expected_revision: current,
            },
            NOW + 3,
        )
        .unwrap();
        verify(&db).unwrap();
        assert!(find(&db, "annual").is_empty());
        assert!(find(&db, "receipts").is_empty());

        // Restore from archive (Agent A) re-indexes.
        db.execute(
            "UPDATE tasks SET archived_at = NULL WHERE id = ?1",
            [&task.id],
        )
        .unwrap();
        verify(&db).unwrap();
        assert_eq!(ids(&find(&db, "annual")), [task.id.as_str()]);

        // Permanent delete removes the document.
        db.execute(
            "DELETE FROM task_transitions WHERE task_id = ?1",
            [&task.id],
        )
        .unwrap();
        db.execute("DELETE FROM tasks WHERE id = ?1", [&task.id])
            .unwrap();
        verify(&db).unwrap();
        assert!(find(&db, "annual").is_empty());
        assert_eq!(ids(&find(&db, "water")), [keep.id.as_str()]);
    }

    #[test]
    fn failed_domain_write_rolls_back_the_projection() {
        let (_temp, profile) = profile();
        let db = profile.open().unwrap();
        let result = db.execute_batch(
            "BEGIN;
             INSERT INTO tasks (id, list_id, title, created_at, updated_at)
             VALUES ('00000000-0000-4000-8000-0000000000aa', '00000000-0000-4000-8000-000000000002', 'Ghost', 0, 0);
             INSERT INTO tasks (id, list_id, title, created_at, updated_at)
             VALUES ('bad', '00000000-0000-4000-8000-000000000002', 'Invalid', 0, 0);
             COMMIT;",
        );
        assert!(result.is_err());
        db.execute_batch("ROLLBACK").unwrap();
        assert!(find(&db, "ghost").is_empty());
        verify(&db).unwrap();
    }

    #[test]
    fn rebuild_matches_incremental_state() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let mut created = Vec::new();
        for index in 0..30 {
            created.push(create(&mut db, &format!("Errand {index} groceries")));
        }
        edit(&mut db, &created[3], "Call bank", "Ask about fees", NOW + 5);
        tasks::archive(
            &mut db,
            Archive {
                id: created[4].id.clone(),
                expected_revision: created[4].revision,
            },
            NOW + 6,
        )
        .unwrap();
        let queries = ["errand", "groceries 1", "bank fees", "fee"];
        let before_documents = documents(&db);
        let before: Vec<_> = queries.iter().map(|query| find(&db, query)).collect();
        verify(&db).unwrap();

        rebuild(&db).unwrap();
        verify(&db).unwrap();
        assert_eq!(documents(&db), before_documents);
        let after: Vec<_> = queries.iter().map(|query| find(&db, query)).collect();
        assert_eq!(after, before);

        // Rebuild repairs a damaged projection.
        db.execute(
            "DELETE FROM search_documents WHERE entity_id = ?1",
            [&created[0].id],
        )
        .unwrap();
        db.execute(
            "UPDATE search_documents SET title = 'stale' WHERE entity_id = ?1",
            [&created[1].id],
        )
        .unwrap();
        assert!(verify(&db).is_err());
        rebuild(&db).unwrap();
        verify(&db).unwrap();
        assert_eq!(documents(&db), before_documents);

        // Rebuild repairs a damaged index.
        db.execute(
            "INSERT INTO search_index (search_index) VALUES ('delete-all')",
            [],
        )
        .unwrap();
        assert!(!index_consistent(&db).unwrap());
        validate_schema(&db).unwrap();
        rebuild(&db).unwrap();
        verify(&db).unwrap();
        let after: Vec<_> = queries.iter().map(|query| find(&db, query)).collect();
        assert_eq!(after, before);
    }

    #[test]
    fn opening_a_profile_repairs_index_drift() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        crate::tasks::create(
            &mut db,
            crate::tasks::NewTask {
                id: uuid::Uuid::new_v4().to_string(),
                title: "Renew passport".into(),
                list_id: None,
                priority: None,
                due_date: None,
                planned_date: None,
            },
            1,
        )
        .unwrap();
        db.execute(
            "INSERT INTO search_index (search_index) VALUES ('delete-all')",
            [],
        )
        .unwrap();
        assert!(!index_consistent(&db).unwrap());
        drop(db);
        let db = profile.open().unwrap();
        verify(&db).unwrap();
        assert_eq!(find(&db, "passport").len(), 1);
    }

    #[test]
    fn notes_and_open_captures_are_indexed_without_private_text() {
        let (_temp, profile) = profile();
        let db = profile.open().unwrap();
        let (note, secret, capture) = (
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
        );
        db.execute(
            "INSERT INTO notes (id, title, body, privacy, created_at, updated_at)
             VALUES (?1, NULL, 'Garden layout ideas', 'standard', 1, 1),
                    (?2, NULL, 'Therapy notes about salary', 'private', 1, 1)",
            params![note, secret],
        )
        .unwrap();
        db.execute(
            "INSERT INTO inbox_items (id, raw_text, source, captured_at, updated_at)
             VALUES (?1, 'Look up compost bins', 'quick_capture', 1, 1)",
            [&capture],
        )
        .unwrap();
        verify(&db).unwrap();
        assert_eq!(find(&db, "garden")[0].entity_id, note);
        assert_eq!(find(&db, "compost")[0].entity_type, "inbox_item");
        // Private body text is never indexed or shown, even as a title.
        assert!(find(&db, "salary").is_empty());
        let private: Vec<_> = find(&db, "private");
        assert_eq!(private.len(), 1);
        assert_eq!(private[0].title, "Private note");

        // Editing, converting and archiving keep the projection in step.
        db.execute(
            "UPDATE notes SET body = 'Orchard plan', updated_at = 2 WHERE id = ?1",
            [&note],
        )
        .unwrap();
        assert!(find(&db, "garden").is_empty());
        assert_eq!(find(&db, "orchard").len(), 1);
        db.execute(
            "UPDATE inbox_items SET state = 'converted', updated_at = 2 WHERE id = ?1",
            [&capture],
        )
        .unwrap();
        assert!(find(&db, "compost").is_empty());
        db.execute(
            "UPDATE notes SET archived_at = 3, updated_at = 3 WHERE id = ?1",
            [&note],
        )
        .unwrap();
        assert!(find(&db, "orchard").is_empty());
        verify(&db).unwrap();
    }

    #[test]
    fn private_documents_match_titles_only_and_never_show_bodies() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let private_id = Uuid::new_v4().to_string();
        db.execute(
            "INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
             VALUES ('note', ?1, 'Diary', 'secret salary negotiation', 'private', ?2)",
            params![private_id, NOW],
        )
        .unwrap();
        let public = create(&mut db, "Salary review");
        edit(
            &mut db,
            &public,
            "Salary review",
            "prepare secret agenda",
            NOW + 1,
        );

        let secret = find(&db, "secret");
        assert_eq!(
            ids(&secret),
            [public.id.as_str()],
            "private body must not match"
        );
        assert!(find(&db, "negotiation").is_empty());
        let diary = find(&db, "diar");
        assert_eq!(ids(&diary), [private_id.as_str()]);
        assert_eq!(diary[0].snippet, None);
        assert_eq!(
            diary[0].title_segments,
            [Segment {
                text: "Diary".into(),
                highlight: true
            }]
        );
        // Title match on both: the private result still carries no body.
        let salary = find(&db, "salary");
        assert_eq!(salary.len(), 1);
        db.execute(
            "UPDATE search_documents SET title = 'Salary diary' WHERE entity_id = ?1",
            [&private_id],
        )
        .unwrap();
        let salary = find(&db, "salary");
        assert_eq!(salary.len(), 2);
        let private = salary.iter().find(|r| r.entity_id == private_id).unwrap();
        assert_eq!(private.snippet, None);
        let serialized = serde_json::to_string(&salary).unwrap();
        assert!(!serialized.contains("negotiation"));
        // The index itself stays consistent with private rows present.
        db.execute(
            "INSERT INTO search_index (search_index, rank) VALUES ('integrity-check', 1)",
            [],
        )
        .unwrap();
    }

    #[test]
    fn user_syntax_is_neutralized() {
        assert_eq!(match_query(""), None);
        assert_eq!(match_query("   \t"), None);
        assert_eq!(match_query("\"*()^:-+"), None);
        assert_eq!(
            match_query("report q"),
            Some(MatchQuery {
                all: "\"report\" \"q\"*".into(),
                title: "title : \"report\" title : \"q\"*".into(),
            })
        );
        assert_eq!(
            match_query("NEAR(a b)").unwrap().all,
            "\"NEAR\" \"a\" \"b\"*"
        );
        assert_eq!(
            match_query("body:secret").unwrap().all,
            "\"body\" \"secret\"*"
        );
        assert_eq!(terms("a b c d e f g h i j").len(), MAX_TERMS);
        assert_eq!(
            terms("café über-straße 東京"),
            ["café", "über", "straße", "東京"]
        );

        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let task = create(&mut db, "Café OR plan near the AND gate");
        let hostile = [
            "\"",
            "\"unbalanced",
            "cafe OR",
            "OR",
            "AND gate",
            "NOT",
            "NEAR(cafe plan)",
            "NEAR(cafe plan, 1)",
            "title:cafe",
            "body:cafe",
            "{title}: cafe",
            "cafe*",
            "*",
            "^cafe",
            "-cafe",
            "(cafe",
            "cafe)",
            "café 🙂",
            "'; DROP TABLE tasks; --",
            "\u{2}cafe\u{3}",
        ];
        for query in hostile {
            let results = search(
                &db,
                &SearchRequest {
                    query: query.into(),
                    limit: None,
                },
            );
            assert!(results.is_ok(), "{query:?} must not error: {results:?}");
        }
        assert_eq!(ids(&find(&db, "NEAR(cafe plan)")), [task.id.as_str()]);
        assert_eq!(ids(&find(&db, "CAFE")), [task.id.as_str()]);
        assert_eq!(ids(&find(&db, "or")), [task.id.as_str()]);
        assert!(find(&db, "").is_empty());
        assert!(find(&db, "zzz").is_empty());

        let long = "a".repeat(MAX_QUERY_CHARS + 1);
        let error = search(
            &db,
            &SearchRequest {
                query: long,
                limit: None,
            },
        )
        .unwrap_err();
        assert_eq!(error.field, Some("query"));
        for limit in [0, MAX_LIMIT + 1] {
            let error = search(
                &db,
                &SearchRequest {
                    query: "cafe".into(),
                    limit: Some(limit),
                },
            )
            .unwrap_err();
            assert_eq!(error.field, Some("limit"));
        }
        assert!(
            serde_json::from_value::<SearchRequest>(serde_json::json!({"query": "a", "x": 1}))
                .is_err()
        );
    }

    #[test]
    fn ordering_is_relevance_then_recency_then_key() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let older = create(&mut db, "Plan trip");
        let newer = create(&mut db, "Plan trap");
        let newer = edit(&mut db, &newer, "Plan trip", "", NOW + 10);
        let in_body = create(&mut db, "Packing");
        edit(&mut db, &in_body, "Packing", "plan the trip", NOW + 1);
        // Titles outrank bodies; equal titles fall back to recency.
        let results = find(&db, "plan trip");
        assert_eq!(
            ids(&results),
            [newer.id.as_str(), older.id.as_str(), in_body.id.as_str()]
        );
        assert_eq!(find(&db, "plan trip"), results, "deterministic");
        let limited = search(
            &db,
            &SearchRequest {
                query: "plan".into(),
                limit: Some(1),
            },
        )
        .unwrap();
        assert_eq!(limited.len(), 1);
    }

    #[test]
    fn wire_shape_matches_the_shared_fixture() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../contracts/fixtures/search.json")).unwrap();
        let request: SearchRequest = serde_json::from_value(fixture["request"].clone()).unwrap();
        assert_eq!(
            (request.query.as_str(), request.limit),
            ("renew pass", Some(20))
        );
        let segment = |text: &str, highlight| Segment {
            text: text.into(),
            highlight,
        };
        let results = vec![
            SearchResult {
                entity_type: "task".into(),
                entity_id: "6f1d2a4e-0c1b-4d7a-9a51-2c7d1b9e8f10".into(),
                title: "Renew passport".into(),
                title_segments: vec![
                    segment("Renew", true),
                    segment(" ", false),
                    segment("passport", true),
                ],
                snippet: Some(vec![
                    segment("…bring the old ", false),
                    segment("passport", true),
                    segment(" and <b>photos</b>", false),
                ]),
            },
            SearchResult {
                entity_type: "note".into(),
                entity_id: "00000000-0000-4000-8000-000000000201".into(),
                title: "Diary".into(),
                title_segments: vec![segment("Diary", false)],
                snippet: None,
            },
        ];
        assert_eq!(serde_json::to_value(results).unwrap(), fixture["results"]);
    }

    #[test]
    fn segments_never_contain_markers() {
        assert_eq!(
            segments("a \u{2}b\u{3} c"),
            [
                Segment {
                    text: "a ".into(),
                    highlight: false
                },
                Segment {
                    text: "b".into(),
                    highlight: true
                },
                Segment {
                    text: " c".into(),
                    highlight: false
                },
            ]
        );
        assert_eq!(segments(""), []);
        assert_eq!(
            segments("<b>x</b>"),
            [Segment {
                text: "<b>x</b>".into(),
                highlight: false
            }]
        );
    }

    #[test]
    fn migration_backfills_a_populated_v4_profile() {
        let (_temp, profile) = profile();
        {
            let mut db = db::open_connection(&profile.database_path(), Default::default()).unwrap();
            let transaction = db.transaction().unwrap();
            for script in [
                include_str!("../migrations/001_settings.sql"),
                include_str!("../migrations/002_activity.sql"),
                include_str!("../migrations/003_tasks.sql"),
                include_str!("../migrations/004_shared.sql"),
            ] {
                transaction.execute_batch(script).unwrap();
            }
            transaction.pragma_update(None, "user_version", 4).unwrap();
            transaction
                .pragma_update(None, "application_id", 0x484F_4D45)
                .unwrap();
            for (id, title, notes, archived) in [
                (
                    "00000000-0000-4000-8000-000000000101",
                    "Book dentist",
                    "",
                    None,
                ),
                (
                    "00000000-0000-4000-8000-000000000102",
                    "Pay rent",
                    "Before the 1st",
                    None,
                ),
                (
                    "00000000-0000-4000-8000-000000000103",
                    "Old errand",
                    "",
                    Some(NOW),
                ),
            ] {
                transaction
                    .execute(
                        "INSERT INTO tasks (id, list_id, title, notes, created_at, updated_at, archived_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
                        params![id, DEFAULT_LIST_ID, title, notes, NOW, archived],
                    )
                    .unwrap();
            }
            transaction.commit().unwrap();
        }
        let db = profile.open().unwrap();
        assert_eq!(db::schema_version(&db).unwrap(), db::SCHEMA_VERSION);
        verify(&db).unwrap();
        assert_eq!(documents(&db).len(), 2);
        assert_eq!(
            ids(&find(&db, "dentist")),
            ["00000000-0000-4000-8000-000000000101"]
        );
        assert_eq!(
            ids(&find(&db, "before 1st")),
            ["00000000-0000-4000-8000-000000000102"]
        );
        assert!(find(&db, "errand").is_empty());
        let foreign_keys = db
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query([])
            .unwrap()
            .next()
            .unwrap()
            .is_none();
        assert!(foreign_keys);
    }

    #[test]
    fn validate_schema_detects_missing_structures() {
        let (_temp, profile) = profile();
        let db = profile.open().unwrap();
        validate_schema(&db).unwrap();
        db.execute_batch("DROP TRIGGER search_tasks_after_insert")
            .unwrap();
        assert_eq!(
            validate_schema(&db).unwrap_err().code,
            ErrorCode::Unavailable
        );
    }

    #[test]
    fn typical_query_over_ten_thousand_tasks_is_fast() {
        let (_temp, profile) = profile();
        let mut db = profile.open().unwrap();
        let words = [
            "report",
            "invoice",
            "groceries",
            "meeting",
            "dentist",
            "passport",
            "garden",
            "laundry",
            "budget",
            "review",
            "email",
            "project",
            "workout",
            "library",
            "flight",
            "insurance",
            "taxes",
            "birthday",
            "repair",
            "schedule",
        ];
        let transaction = db.transaction().unwrap();
        {
            let mut insert = transaction
                .prepare(
                    "INSERT INTO tasks (id, list_id, title, notes, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                )
                .unwrap();
            for index in 0..10_000usize {
                let title = format!(
                    "{} {} {}",
                    words[index % words.len()],
                    words[(index / 7) % words.len()],
                    index
                );
                let notes = format!(
                    "Synthetic note {} about {} and {}",
                    index,
                    words[(index / 3) % words.len()],
                    words[(index / 11) % words.len()]
                );
                insert
                    .execute(params![
                        Uuid::new_v4().to_string(),
                        DEFAULT_LIST_ID,
                        title,
                        notes,
                        NOW + index as i64
                    ])
                    .unwrap();
            }
        }
        transaction.commit().unwrap();
        verify(&db).unwrap();

        // Typical queries, plus broad ones that match every document ("s",
        // "synthetic") to bound the worst case.
        let queries = [
            "report",
            "budget rev",
            "pass",
            "groceries meeting 12",
            "insurance taxes",
            "s",
            "synthetic",
        ];
        find(&db, "warm");
        let mut slowest = Duration::ZERO;
        let mut total = Duration::ZERO;
        let runs = 5;
        for _ in 0..runs {
            for query in queries {
                let started = Instant::now();
                let results = find(&db, query);
                let elapsed = started.elapsed();
                assert!(!results.is_empty(), "{query}");
                slowest = slowest.max(elapsed);
                total += elapsed;
            }
        }
        let mean = total / (runs * queries.len() as u32);
        println!("search over 10k tasks: mean {mean:?}, slowest {slowest:?}");
        assert!(slowest < Duration::from_millis(200), "slowest {slowest:?}");
    }
}

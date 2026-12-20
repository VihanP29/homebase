//! M3 shared contract (lead-owned, migration `013_workspace.sql`, ADR-041).
//!
//! Core rows for projects, boards, milestones, resources and board
//! placements are shared by Agents H (projects), I (boards) and J
//! (resources). This module holds the cross-agent rules:
//! - creating a board in the board tree, with cycle and depth checks;
//! - breadcrumbs (root-first ancestors) and the project that owns a board;
//! - typed entity references and whether their target exists.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use crate::{tasks, AppError, ErrorCode, Result};

/// Deepest allowed board nesting (root = depth 1).
pub const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardKind {
    Project,
    Space,
}

impl BoardKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Space => "space",
        }
    }
}

/// What a board placement shows. Matches `board_items.kind`'s reference kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Task,
    Note,
    Milestone,
    Resource,
    Attachment,
    Board,
    Project,
    InboxItem,
    /// M4 (migration 017).
    LearningTopic,
    ExploreItem,
    Collection,
}

impl EntityType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Note => "note",
            Self::Milestone => "milestone",
            Self::Resource => "resource",
            Self::Attachment => "attachment",
            Self::Board => "board",
            Self::Project => "project",
            Self::InboxItem => "inbox_item",
            Self::LearningTopic => "learning_topic",
            Self::ExploreItem => "explore_item",
            Self::Collection => "collection",
        }
    }

    /// The `board_items` column holding this reference.
    pub fn column(self) -> &'static str {
        match self {
            Self::Task => "task_id",
            Self::Note => "note_id",
            Self::Milestone => "milestone_id",
            Self::Resource => "resource_id",
            Self::Attachment => "attachment_id",
            Self::Board => "child_board_id",
            Self::Project => "project_id",
            Self::InboxItem => "inbox_item_id",
            Self::LearningTopic => "learning_topic_id",
            Self::ExploreItem => "explore_item_id",
            Self::Collection => "collection_id",
        }
    }

    fn existence_sql(self) -> &'static str {
        match self {
            Self::Task => {
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::Note => {
                "SELECT EXISTS (SELECT 1 FROM notes WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::Milestone => {
                "SELECT EXISTS (SELECT 1 FROM milestones WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::Resource => {
                "SELECT EXISTS (SELECT 1 FROM resources WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::Attachment => "SELECT EXISTS (SELECT 1 FROM attachments WHERE id = ?1)",
            Self::Board => {
                "SELECT EXISTS (SELECT 1 FROM boards WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::Project => {
                "SELECT EXISTS (SELECT 1 FROM projects WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::InboxItem => "SELECT EXISTS (SELECT 1 FROM inbox_items WHERE id = ?1)",
            Self::LearningTopic => {
                "SELECT EXISTS (SELECT 1 FROM learning_topics WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::ExploreItem => {
                "SELECT EXISTS (SELECT 1 FROM explore_items WHERE id = ?1 AND archived_at IS NULL)"
            }
            Self::Collection => {
                "SELECT EXISTS (SELECT 1 FROM resource_collections WHERE id = ?1 AND archived_at IS NULL)"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntityRef {
    pub entity_type: EntityType,
    pub id: String,
}

/// Whether a reference's target exists and is not archived. Invalid ids are
/// a validation error rather than "missing".
pub fn exists(connection: &Connection, target: &EntityRef) -> Result<bool> {
    tasks::uuid(&target.id, "entityId")?;
    Ok(
        connection.query_row(target.entity_type.existence_sql(), [&target.id], |row| {
            row.get(0)
        })?,
    )
}

/// Fails with a validation error naming `entityId` when the target is missing.
pub fn require(connection: &Connection, target: &EntityRef) -> Result<()> {
    if exists(connection, target)? {
        Ok(())
    } else {
        Err(AppError::validation("entityId"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crumb {
    pub id: String,
    pub title: String,
}

/// Root-first chain ending at `board_id` (for breadcrumbs). Bounded by
/// `MAX_DEPTH`; a corrupted cycle stops rather than looping.
pub fn ancestors(connection: &Connection, board_id: &str) -> Result<Vec<Crumb>> {
    tasks::uuid(board_id, "boardId")?;
    let mut chain = Vec::new();
    let mut current = Some(board_id.to_owned());
    while let Some(id) = current {
        if chain.len() >= MAX_DEPTH || chain.iter().any(|crumb: &Crumb| crumb.id == id) {
            return Err(AppError::new(ErrorCode::Unexpected));
        }
        let row: Option<(String, Option<String>)> = connection
            .query_row(
                "SELECT title, parent_board_id FROM boards WHERE id = ?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((title, parent)) = row else {
            return Err(AppError::new(ErrorCode::NotFound));
        };
        chain.push(Crumb { id, title });
        current = parent;
    }
    chain.reverse();
    Ok(chain)
}

/// Whether making `parent` the parent of `board` would create a cycle
/// (`parent` is `board` or one of its descendants).
pub fn would_cycle(connection: &Connection, board: &str, parent: &str) -> Result<bool> {
    Ok(ancestors(connection, parent)?
        .iter()
        .any(|crumb| crumb.id == board))
}

/// The project owning a board: the project whose root board is the root of
/// this board's tree. `None` for custom spaces.
pub fn project_of_board(connection: &Connection, board_id: &str) -> Result<Option<String>> {
    let root = ancestors(connection, board_id)?
        .into_iter()
        .next()
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    Ok(connection
        .query_row(
            "SELECT id FROM projects WHERE board_id = ?1",
            [&root.id],
            |row| row.get(0),
        )
        .optional()?)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBoard {
    /// Client-generated so a retried create returns the same board.
    pub id: String,
    pub title: String,
    /// `None` for a root board (project root or custom space).
    #[serde(default)]
    pub parent_board_id: Option<String>,
    pub kind: BoardKind,
}

pub fn board_title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

/// Inserts a board inside the caller's transaction. A child takes its
/// parent's kind; depth is bounded. Returns `false` for an identical retry.
pub fn insert_board(transaction: &Transaction<'_>, new: &NewBoard, now_ms: i64) -> Result<bool> {
    tasks::uuid(&new.id, "id")?;
    let title = board_title(&new.title)?;
    let existing: Option<(String, Option<String>)> = transaction
        .query_row(
            "SELECT title, parent_board_id FROM boards WHERE id = ?1",
            [&new.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((current_title, current_parent)) = existing {
        return if current_title == title && current_parent == new.parent_board_id {
            Ok(false)
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let kind = match &new.parent_board_id {
        Some(parent) => {
            tasks::uuid(parent, "parentBoardId")?;
            let parent_kind: Option<String> = transaction
                .query_row(
                    "SELECT kind FROM boards WHERE id = ?1 AND archived_at IS NULL",
                    [parent],
                    |row| row.get(0),
                )
                .optional()?;
            let parent_kind = parent_kind.ok_or(AppError::validation("parentBoardId"))?;
            if ancestors(transaction, parent)?.len() >= MAX_DEPTH {
                return Err(AppError::validation("parentBoardId"));
            }
            parent_kind
        }
        None => new.kind.as_str().to_owned(),
    };
    transaction.execute(
        "INSERT INTO boards (id, title, parent_board_id, kind, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![new.id, title, new.parent_board_id, kind, now_ms],
    )?;
    Ok(true)
}

/// Search triggers added by migration 017 (checked from version 17 on).
pub const M4_SEARCH_TRIGGERS: &[&str] = &[
    "search_learning_topics_after_insert",
    "search_learning_topics_after_update",
    "search_learning_topics_after_delete",
    "search_explore_items_after_insert",
    "search_explore_items_after_update",
    "search_explore_items_after_delete",
    "search_resource_collections_after_insert",
    "search_resource_collections_after_update",
    "search_resource_collections_after_delete",
];

/// M4 core rows (migration 017, ADR-045).
pub fn validate_m4_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, title, description, motivation, category, state, understanding, next_step,
                interest_level, estimated_minutes, board_id, area_id, queue_position, last_session_at,
                sort_order, created_at, updated_at, archived_at, revision FROM learning_topics LIMIT 0",
    )?;
    connection.prepare("SELECT project_id, topic_id, created_at FROM project_topics LIMIT 0")?;
    connection.prepare("SELECT topic_id, resource_id, created_at FROM topic_resources LIMIT 0")?;
    connection.prepare(
        "SELECT id, title, category, description, url, resource_id, image_attachment_id,
                estimated_minutes, cost_level, location, interest_level, setting, medium, energy,
                state, experienced_at, last_viewed_at, created_at, updated_at, archived_at, revision
         FROM explore_items LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, title, description, sort_order, created_at, updated_at, archived_at, revision
         FROM resource_collections LIMIT 0",
    )?;
    connection.prepare(
        "SELECT collection_id, resource_id, position, created_at FROM collection_resources LIMIT 0",
    )?;
    connection.prepare(
        "SELECT learning_topic_id, explore_item_id, collection_id FROM board_items LIMIT 0",
    )?;
    for name in [
        "board_items_parent_insert",
        "board_items_parent_update",
        "board_connectors_same_board",
    ] {
        let present: bool = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'trigger' AND name = ?1)",
            [name],
            |row| row.get(0),
        )?;
        if !present {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
    }
    crate::search::validate_triggers(connection, M4_SEARCH_TRIGGERS)
}

pub const M5_SEARCH_TRIGGERS: &[&str] = &[
    "search_journal_entries_after_insert",
    "search_journal_entries_after_update",
    "search_journal_entries_after_delete",
    "search_goals_after_insert",
    "search_goals_after_update",
    "search_goals_after_delete",
    "search_habits_after_insert",
    "search_habits_after_update",
    "search_habits_after_delete",
    "search_weekly_reviews_after_insert",
    "search_weekly_reviews_after_update",
    "search_weekly_reviews_after_delete",
];

/// M5 core rows (migration 022, ADR-050).
pub fn validate_m5_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, local_date, entry_type, title, body, mood, energy, privacy, allow_rediscovery,
                created_at, updated_at, archived_at, revision FROM journal_entries LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, title, description, category, area_id, target_date, state, progress_mode,
                manual_progress, target_value, current_value, unit, achieved_at, sort_order,
                created_at, updated_at, archived_at, revision FROM goals LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, name, description, area_id, frequency, target_count, weekdays_mask, timezone,
                state, paused_at, show_streak, sort_order, created_at, updated_at, archived_at,
                revision FROM habits LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, week_start, timezone, state, skipped_sections, snapshot_json, reflection,
                journal_entry_id, started_at, completed_at, updated_at, revision
         FROM weekly_reviews LIMIT 0",
    )?;
    crate::search::validate_triggers(connection, M5_SEARCH_TRIGGERS)
}

/// Search triggers added by migration 027 (M6 core).
pub const M6_SEARCH_TRIGGERS: &[&str] = &[
    "search_transactions_after_insert",
    "search_transactions_after_update",
    "search_transactions_after_delete",
    "search_bills_after_insert",
    "search_bills_after_update",
    "search_bills_after_delete",
    "search_shopping_items_after_insert",
    "search_shopping_items_after_update",
    "search_shopping_items_after_delete",
];

/// M6 core rows (ADR-055), checked from version 27 on.
pub fn validate_m6_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, default_currency, hide_amounts_on_home, updated_at, revision
         FROM finance_settings LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, name, kind, color, sort_order, created_at, updated_at, archived_at, revision
         FROM finance_categories LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, kind, amount_minor, currency, local_date, category_id, description, notes,
                source, source_id, import_fingerprint, created_at, updated_at, archived_at, revision
         FROM transactions LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, month, category_id, amount_minor, currency, created_at, updated_at, revision
         FROM budgets LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, name, kind, amount_minor, currency, cadence, next_due_date, category_id, url,
                notes, active, created_at, updated_at, archived_at, revision FROM bills LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, collection, name, quantity, unit, estimated_price_minor, currency, url,
                category, priority, store, status, notes, purchased_at, purchased_date,
                expense_transaction_id, sort_order, created_at, updated_at, archived_at, revision
         FROM shopping_items LIMIT 0",
    )?;
    crate::search::validate_triggers(connection, M6_SEARCH_TRIGGERS)
}

/// Search triggers added by migration 013 (checked from version 13 on).
pub const SEARCH_TRIGGERS: &[&str] = &[
    "search_projects_after_insert",
    "search_projects_after_update",
    "search_projects_after_delete",
    "search_boards_after_insert",
    "search_boards_after_update",
    "search_boards_after_delete",
    "search_milestones_after_insert",
    "search_milestones_after_update",
    "search_milestones_after_delete",
    "search_resources_after_insert",
    "search_resources_after_update",
    "search_resources_after_delete",
];

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, title, parent_board_id, kind, pinned, sort_order, viewport_x, viewport_y, zoom,
                created_at, updated_at, archived_at, revision FROM boards LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, name, description, status, area_id, board_id, cover_attachment_id, progress_mode,
                manual_progress, last_worked_at, sort_order, created_at, updated_at, archived_at,
                revision FROM projects LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, project_id, title, notes, due_date, status, completed_at, sort_order,
                created_at, updated_at, archived_at, revision FROM milestones LIMIT 0",
    )?;
    connection.prepare("SELECT project_id, milestone_id FROM tasks LIMIT 0")?;
    connection.prepare(
        "SELECT id, kind, title, url, normalized_url, attachment_id, notes, created_at, updated_at,
                archived_at, revision FROM resources LIMIT 0",
    )?;
    connection
        .prepare("SELECT project_id, resource_id, created_at FROM project_resources LIMIT 0")?;
    connection.prepare(
        "SELECT id, board_id, kind, task_id, note_id, milestone_id, resource_id, attachment_id,
                child_board_id, project_id, inbox_item_id, parent_item_id, content, x, y, width,
                height, z, created_at, updated_at, revision FROM board_items LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, board_id, from_item_id, to_item_id, label, style, created_at, updated_at,
                revision FROM board_connectors LIMIT 0",
    )?;
    crate::search::validate_triggers(connection, SEARCH_TRIGGERS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Profile;
    use rusqlite::TransactionBehavior;
    use uuid::Uuid;

    const NOW: i64 = 1_800_000_000_000;

    fn id() -> String {
        Uuid::new_v4().to_string()
    }

    fn setup() -> (tempfile::TempDir, Connection) {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let connection = profile.open().unwrap();
        (temp, connection)
    }

    fn board(db: &mut Connection, title: &str, parent: Option<&str>, kind: BoardKind) -> String {
        let new = NewBoard {
            id: id(),
            title: title.into(),
            parent_board_id: parent.map(str::to_owned),
            kind,
        };
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        assert!(insert_board(&tx, &new, NOW).unwrap());
        assert!(
            !insert_board(&tx, &new, NOW).unwrap(),
            "identical retry is a no-op"
        );
        tx.commit().unwrap();
        new.id
    }

    #[test]
    fn nesting_breadcrumbs_cycles_and_owning_project() {
        let (_temp, mut db) = setup();
        let root = board(&mut db, "Siamux", None, BoardKind::Project);
        let child = board(&mut db, "Reliability", Some(&root), BoardKind::Space);
        let grandchild = board(&mut db, "Lease recovery", Some(&child), BoardKind::Space);
        let kind: String = db
            .query_row(
                "SELECT kind FROM boards WHERE id = ?1",
                [&grandchild],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kind, "project", "children take the root's kind");
        let crumbs: Vec<_> = ancestors(&db, &grandchild)
            .unwrap()
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert_eq!(crumbs, ["Siamux", "Reliability", "Lease recovery"]);
        assert!(would_cycle(&db, &root, &grandchild).unwrap());
        assert!(would_cycle(&db, &child, &child).unwrap());
        assert!(!would_cycle(&db, &grandchild, &root).unwrap());

        assert_eq!(project_of_board(&db, &grandchild).unwrap(), None);
        let project = id();
        db.execute(
            "INSERT INTO projects (id, name, board_id, created_at, updated_at) VALUES (?1, 'Siamux', ?2, ?3, ?3)",
            params![project, root, NOW],
        )
        .unwrap();
        assert_eq!(project_of_board(&db, &grandchild).unwrap(), Some(project));

        // The schema refuses deleting a parent with children and self-parenting.
        assert!(db
            .execute("DELETE FROM boards WHERE id = ?1", [&child])
            .is_err());
        assert!(db
            .execute(
                "UPDATE boards SET parent_board_id = id WHERE id = ?1",
                [&child]
            )
            .is_err());
    }

    #[test]
    fn depth_is_bounded_and_parents_must_exist() {
        let (_temp, mut db) = setup();
        let mut parent = board(&mut db, "Level 1", None, BoardKind::Space);
        for level in 2..=MAX_DEPTH {
            parent = board(
                &mut db,
                &format!("Level {level}"),
                Some(&parent),
                BoardKind::Space,
            );
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let too_deep = NewBoard {
            id: id(),
            title: "Too deep".into(),
            parent_board_id: Some(parent),
            kind: BoardKind::Space,
        };
        assert_eq!(
            insert_board(&tx, &too_deep, NOW).unwrap_err().field,
            Some("parentBoardId")
        );
        let orphan = NewBoard {
            id: id(),
            title: "Orphan".into(),
            parent_board_id: Some(id()),
            kind: BoardKind::Space,
        };
        assert_eq!(
            insert_board(&tx, &orphan, NOW).unwrap_err().field,
            Some("parentBoardId")
        );
        let blank = NewBoard {
            id: id(),
            title: "  ".into(),
            parent_board_id: None,
            kind: BoardKind::Space,
        };
        assert_eq!(
            insert_board(&tx, &blank, NOW).unwrap_err().field,
            Some("title")
        );
    }

    #[test]
    fn placements_reference_existing_entities_and_survive_their_removal() {
        let (_temp, mut db) = setup();
        let space = board(&mut db, "Ideas", None, BoardKind::Space);
        let task: tasks::NewTask =
            serde_json::from_value(serde_json::json!({ "id": id(), "title": "Write notes" }))
                .unwrap();
        let task = tasks::create(&mut db, task, NOW).unwrap().0;
        let target = EntityRef {
            entity_type: EntityType::Task,
            id: task.id.clone(),
        };
        assert!(exists(&db, &target).unwrap());
        let missing = EntityRef {
            entity_type: EntityType::Milestone,
            id: id(),
        };
        assert_eq!(require(&db, &missing).unwrap_err().field, Some("entityId"));
        let bad = EntityRef {
            entity_type: EntityType::Task,
            id: "nope".into(),
        };
        assert_eq!(exists(&db, &bad).unwrap_err().field, Some("entityId"));

        // The same task placed twice; removing one placement keeps the task.
        for x in [0, 400] {
            db.execute(
                "INSERT INTO board_items (id, board_id, kind, task_id, x, y, width, height, created_at, updated_at)
                 VALUES (?1, ?2, 'task', ?3, ?4, 0, 240, 80, ?5, ?5)",
                params![id(), space, task.id, x, NOW],
            )
            .unwrap();
        }
        db.execute("DELETE FROM board_items WHERE x = 0", [])
            .unwrap();
        assert!(exists(&db, &target).unwrap());
        // Permanently deleting the task leaves a "missing" placement behind.
        db.execute("DELETE FROM tasks WHERE id = ?1", [&task.id])
            .unwrap();
        let (kind, task_id): (String, Option<String>) = db
            .query_row("SELECT kind, task_id FROM board_items", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!((kind.as_str(), task_id), ("task", None));
        // A reference kind cannot point at another type.
        assert!(db
            .execute(
                "INSERT INTO board_items (id, board_id, kind, note_id, x, y, width, height, created_at, updated_at)
                 VALUES (?1, ?2, 'task', NULL, 0, 0, 240, 80, ?3, ?3)",
                params![id(), space, NOW],
            )
            .is_ok());
        assert!(db
            .execute(
                "INSERT INTO board_items (id, board_id, kind, child_board_id, x, y, width, height, created_at, updated_at)
                 VALUES (?1, ?2, 'task', ?2, 0, 0, 240, 80, ?3, ?3)",
                params![id(), space, NOW],
            )
            .is_err());
    }

    #[test]
    fn projects_boards_milestones_and_resources_are_searchable_until_archived() {
        let (_temp, mut db) = setup();
        let root = board(&mut db, "Siamux board", None, BoardKind::Project);
        let project = id();
        db.execute(
            "INSERT INTO projects (id, name, description, board_id, created_at, updated_at)
             VALUES (?1, 'Siamux', 'Durable dispatch', ?2, ?3, ?3)",
            params![project, root, NOW],
        )
        .unwrap();
        db.execute(
            "INSERT INTO resources (id, kind, title, url, normalized_url, created_at, updated_at)
             VALUES (?1, 'link', 'Database internals', 'https://example.com/db', 'https://example.com/db', ?2, ?2)",
            params![id(), NOW],
        )
        .unwrap();
        let count = |db: &Connection, query: &str| {
            crate::search::search(
                db,
                &serde_json::from_value(serde_json::json!({ "query": query })).unwrap(),
            )
            .unwrap()
            .len()
        };
        assert_eq!(count(&db, "dispatch"), 1);
        assert_eq!(count(&db, "internals"), 1);
        db.execute(
            "UPDATE projects SET archived_at = ?1, updated_at = ?1 WHERE id = ?2",
            params![NOW + 1, project],
        )
        .unwrap();
        assert_eq!(count(&db, "dispatch"), 0, "archived projects leave search");
        crate::search::verify(&db).unwrap();
    }
}

//! Spatial boards (M3, owner: Agent I; ADR-041, ADR-042).
//!
//! Boards form a tree (`workspace` owns the tree rules). A board holds
//! placements (`board_items`): reference cards that point at a canonical
//! entity (task, note, milestone, resource, file, board, project, Inbox
//! capture) and content cards whose bounded JSON lives on the placement
//! (code, table, shape, label, Kanban column, group, decision log).
//! Removing a placement never touches the entity it shows, and a deleted
//! or archived target leaves the card in place in a "missing" or
//! "archived" state.
//!
//! Submodules: `items` (placements, batched geometry, Inbox placement),
//! `content` (per-kind JSON validation), `connectors`, `templates`.

mod connectors;
mod content;
mod items;
mod templates;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

pub use connectors::{
    create_connector, delete_connector, edit_connector, Connector, ConnectorDelete, ConnectorEdit,
    ConnectorStyle, NewConnector,
};
pub use content::validate as validate_content;
pub use items::{
    convert_inbox_to_card, create_item, edit_item_content, placeable, remove_items,
    set_task_status, update_items, BoardNote, BoardTask, EntityView, InboxToCard, Item, ItemChange,
    ItemContentEdit, ItemGeometry, ItemKind, ItemsRemove, ItemsUpdate, NewItem, Placeable,
    PlaceableQuery, TargetState, TaskStatusChange,
};
pub use templates::{apply_template, Template, TemplateApply, TemplateResult};

use crate::{
    tasks,
    workspace::{self, BoardKind, Crumb, NewBoard},
    AppError, ErrorCode, Result,
};

const MAX_REVISION: i64 = 9_007_199_254_740_991;
/// Upper bound for one batched change (moves, removals, reorders).
pub const MAX_BATCH: usize = 500;
/// Placements per board. Personal scale; 500 is the performance target.
pub const MAX_ITEMS_PER_BOARD: i64 = 2_000;

/// Which scopes a committed use case changed (commands emit after commit).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changes {
    pub boards: bool,
    pub tasks: bool,
    pub capture: bool,
}

impl Changes {
    pub const NONE: Self = Self {
        boards: false,
        tasks: false,
        capture: false,
    };
    pub const BOARDS: Self = Self {
        boards: true,
        tasks: false,
        capture: false,
    };
}

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<()> {
    tasks::uuid(value, field).map(|_| ())
}

pub(crate) fn bump_guard(revision: i64) -> Result<()> {
    if revision >= MAX_REVISION {
        Err(AppError::new(ErrorCode::Unavailable))
    } else {
        Ok(())
    }
}

/// Distinct canonical ids, 1..=MAX_BATCH.
pub(crate) fn id_set<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    field: &'static str,
) -> Result<()> {
    let mut seen = HashSet::new();
    for id in ids {
        uuid(id, field)?;
        if !seen.insert(id.as_str()) || seen.len() > MAX_BATCH {
            return Err(AppError::validation(field));
        }
    }
    if seen.is_empty() {
        return Err(AppError::validation(field));
    }
    Ok(())
}

fn parse_kind(value: &str) -> rusqlite::Result<BoardKind> {
    match value {
        "project" => Ok(BoardKind::Project),
        "space" => Ok(BoardKind::Space),
        _ => Err(rusqlite::Error::InvalidColumnType(
            0,
            "kind".into(),
            rusqlite::types::Type::Text,
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSummary {
    pub id: String,
    pub title: String,
    pub parent_board_id: Option<String>,
    pub kind: BoardKind,
    pub pinned: bool,
    pub sort_order: i64,
    pub pin_order: i64,
    /// The owning project (root board's project); `None` for custom spaces.
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// Placements on this board (shown on nested-board cards).
    pub card_count: i64,
    pub child_count: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Viewport {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

/// Everything a board page renders, read in one call.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    pub board: BoardSummary,
    pub viewport: Viewport,
    /// Root-first, ending with this board.
    pub crumbs: Vec<Crumb>,
    pub items: Vec<Item>,
    pub connectors: Vec<Connector>,
    /// Project root boards are moved and archived with their project.
    pub is_project_root: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardsOverview {
    /// Active custom spaces (root boards without a project).
    pub spaces: Vec<BoardSummary>,
    /// Pinned active boards of any kind, in pin order.
    pub pinned: Vec<BoardSummary>,
    /// Root boards of active projects.
    pub projects: Vec<BoardSummary>,
    /// Archived boards that can be restored (subtree roots only).
    pub archived: Vec<BoardSummary>,
}

const SUMMARY: &str =
    "SELECT b.id, b.title, b.parent_board_id, b.kind, b.pinned, b.sort_order, b.pin_order,
        (SELECT count(*) FROM board_items i WHERE i.board_id = b.id),
        (SELECT count(*) FROM boards c WHERE c.parent_board_id = b.id AND c.archived_at IS NULL),
        b.updated_at, b.archived_at, b.revision
    FROM boards b";

fn summaries(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<BoardSummary>> {
    let mut statement = connection.prepare(&format!("{SUMMARY} {filter}"))?;
    let rows = statement
        .query_map(args, |row| {
            Ok(BoardSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                parent_board_id: row.get(2)?,
                kind: parse_kind(&row.get::<_, String>(3)?)?,
                pinned: row.get(4)?,
                sort_order: row.get(5)?,
                pin_order: row.get(6)?,
                project_id: None,
                project_name: None,
                card_count: row.get(7)?,
                child_count: row.get(8)?,
                updated_at: row.get(9)?,
                archived_at: row.get(10)?,
                revision: row.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut boards = rows;
    for board in &mut boards {
        if board.kind == BoardKind::Project {
            if let Some(project) = workspace::project_of_board(connection, &board.id)? {
                board.project_name = connection
                    .query_row(
                        "SELECT name FROM projects WHERE id = ?1",
                        [&project],
                        |row| row.get(0),
                    )
                    .optional()?;
                board.project_id = Some(project);
            }
        }
    }
    Ok(boards)
}

pub(crate) fn summary(connection: &Connection, id: &str) -> Result<Option<BoardSummary>> {
    Ok(summaries(connection, "WHERE b.id = ?1", &[&id])?.pop())
}

fn require_summary(connection: &Connection, id: &str) -> Result<BoardSummary> {
    summary(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// An active (not archived) board, or `NotFound`.
pub(crate) fn require_active(connection: &Connection, id: &str) -> Result<BoardSummary> {
    uuid(id, "boardId")?;
    let board = require_summary(connection, id)?;
    if board.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    Ok(board)
}

fn is_project_root(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE board_id = ?1)",
        [id],
        |row| row.get(0),
    )?)
}

pub fn overview(connection: &Connection) -> Result<BoardsOverview> {
    Ok(BoardsOverview {
        spaces: summaries(
            connection,
            "WHERE b.parent_board_id IS NULL AND b.kind = 'space' AND b.archived_at IS NULL
             ORDER BY b.sort_order, b.title COLLATE NOCASE, b.id",
            &[],
        )?,
        pinned: summaries(
            connection,
            "WHERE b.pinned = 1 AND b.archived_at IS NULL ORDER BY b.pin_order, b.title COLLATE NOCASE, b.id",
            &[],
        )?,
        projects: summaries(
            connection,
            "JOIN projects p ON p.board_id = b.id WHERE p.archived_at IS NULL AND b.archived_at IS NULL
             ORDER BY p.sort_order, p.name COLLATE NOCASE, b.id",
            &[],
        )?,
        archived: summaries(
            connection,
            "LEFT JOIN boards parent ON parent.id = b.parent_board_id
             WHERE b.archived_at IS NOT NULL
               AND (parent.id IS NULL OR parent.archived_at IS NULL OR parent.archived_at <> b.archived_at)
               AND NOT EXISTS (SELECT 1 FROM projects p WHERE p.board_id = b.id)
             ORDER BY b.archived_at DESC, b.id LIMIT 200",
            &[],
        )?,
    })
}

/// A board with its breadcrumbs, placements and connectors.
pub fn view(connection: &Connection, id: &str) -> Result<BoardView> {
    uuid(id, "id")?;
    let board = require_summary(connection, id)?;
    let viewport = connection.query_row(
        "SELECT viewport_x, viewport_y, zoom FROM boards WHERE id = ?1",
        [id],
        |row| {
            Ok(Viewport {
                x: row.get(0)?,
                y: row.get(1)?,
                zoom: row.get(2)?,
            })
        },
    )?;
    Ok(BoardView {
        crumbs: workspace::ancestors(connection, id)?,
        items: items::on_board(connection, id)?,
        connectors: connectors::on_board(connection, id)?,
        is_project_root: is_project_root(connection, id)?,
        viewport,
        board,
    })
}

/// Where a new sub-board's card goes on its parent.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardSpot {
    /// Client-generated id of the sub-board card.
    pub item_id: String,
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSpace {
    /// Client-generated so a retried create returns the same board.
    pub id: String,
    pub title: String,
    /// A sub-board of this board; `None` creates a custom space.
    #[serde(default)]
    pub parent_board_id: Option<String>,
    /// Required with a parent: the sub-board card on the parent.
    #[serde(default)]
    pub card: Option<CardSpot>,
    #[serde(default)]
    pub template: Option<Template>,
    /// Required with a template, so a retry does not apply it twice.
    #[serde(default)]
    pub operation_id: Option<String>,
}

/// Creates a custom space or a sub-board (with its card on the parent) in
/// one transaction. An identical retry returns the existing board.
pub fn create(
    connection: &mut Connection,
    new: NewSpace,
    now_ms: i64,
) -> Result<(BoardSummary, Changes)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = create_in(&transaction, new, now_ms)?;
    transaction.commit()?;
    Ok(result)
}

fn create_in(
    transaction: &Transaction<'_>,
    new: NewSpace,
    now_ms: i64,
) -> Result<(BoardSummary, Changes)> {
    if let Some(parent) = &new.parent_board_id {
        uuid(parent, "parentBoardId")?;
        require_active(transaction, parent).map_err(|_| AppError::validation("parentBoardId"))?;
        if new.card.is_none() {
            return Err(AppError::validation("card"));
        }
    } else if new.card.is_some() {
        return Err(AppError::validation("card"));
    }
    if new.template.is_some() && new.operation_id.is_none() {
        return Err(AppError::validation("operationId"));
    }
    let created = workspace::insert_board(
        transaction,
        &NewBoard {
            id: new.id.clone(),
            title: new.title,
            parent_board_id: new.parent_board_id.clone(),
            kind: BoardKind::Space,
        },
        now_ms,
    )?;
    let mut changed = created;
    if let (Some(parent), Some(card)) = (&new.parent_board_id, &new.card) {
        let placed = items::insert_reference(
            transaction,
            items::Reference {
                id: &card.item_id,
                board_id: parent,
                kind: ItemKind::Board,
                target: &new.id,
                x: card.x,
                y: card.y,
                width: 280,
                height: 72,
                parent_item_id: None,
            },
            now_ms,
        )?;
        changed |= placed;
    }
    if let (Some(template), Some(operation)) = (new.template, &new.operation_id) {
        changed |= templates::apply_in(transaction, &new.id, template, operation, now_ms)?;
    }
    let board = require_summary(transaction, &new.id)?;
    Ok((
        board,
        if changed {
            Changes::BOARDS
        } else {
            Changes::NONE
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
}

/// Loads an active board for a guarded edit: revision must match.
fn guarded(transaction: &Transaction<'_>, id: &str, expected: i64) -> Result<BoardSummary> {
    uuid(id, "id")?;
    let board = require_summary(transaction, id)?;
    if board.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(board.revision)?;
    Ok(board)
}

pub fn rename(
    connection: &mut Connection,
    edit: BoardEdit,
    now_ms: i64,
) -> Result<(BoardSummary, Changes)> {
    let title = workspace::board_title(&edit.title)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let board = guarded(&transaction, &edit.id, edit.expected_revision)?;
    if board.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    if board.title == title {
        return Ok((board, Changes::NONE));
    }
    transaction.execute(
        "UPDATE boards SET title = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![edit.id, title, now_ms],
    )?;
    let board = require_summary(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((board, Changes::BOARDS))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PinChange {
    pub id: String,
    pub expected_revision: i64,
    pub pinned: bool,
}

/// Pins (to the end of the pinned list) or unpins a board.
pub fn set_pinned(
    connection: &mut Connection,
    change: PinChange,
    now_ms: i64,
) -> Result<(BoardSummary, Changes)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let board = guarded(&transaction, &change.id, change.expected_revision)?;
    if board.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    if board.pinned == change.pinned {
        return Ok((board, Changes::NONE));
    }
    transaction.execute(
        "UPDATE boards SET pinned = ?2,
             pin_order = CASE WHEN ?2 THEN (SELECT coalesce(max(pin_order), 0) + 1 FROM boards WHERE pinned = 1) ELSE 0 END,
             updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.pinned, now_ms],
    )?;
    let board = require_summary(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((board, Changes::BOARDS))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderList {
    Spaces,
    Pinned,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardOrder {
    pub list: OrderList,
    /// The complete list in its new order.
    pub ids: Vec<String>,
}

/// Reorders the spaces or pinned list. The ids must be exactly that list.
pub fn reorder(connection: &mut Connection, order: BoardOrder, now_ms: i64) -> Result<Changes> {
    id_set(&order.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = overview(&transaction)?;
    let list = match order.list {
        OrderList::Spaces => current.spaces,
        OrderList::Pinned => current.pinned,
    };
    let mut expected: Vec<&str> = list.iter().map(|board| board.id.as_str()).collect();
    let mut given: Vec<&str> = order.ids.iter().map(String::as_str).collect();
    expected.sort_unstable();
    given.sort_unstable();
    if expected != given {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let column = match order.list {
        OrderList::Spaces => "sort_order",
        OrderList::Pinned => "pin_order",
    };
    let mut changed = false;
    for (position, id) in order.ids.iter().enumerate() {
        let position = position as i64 + 1;
        let updated = transaction.execute(
            &format!(
                "UPDATE boards SET {column} = ?2, updated_at = ?3, revision = revision + 1
                 WHERE id = ?1 AND {column} <> ?2 AND revision < ?4"
            ),
            params![id, position, now_ms, MAX_REVISION],
        )?;
        changed |= updated == 1;
    }
    transaction.commit()?;
    Ok(if changed {
        Changes::BOARDS
    } else {
        Changes::NONE
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardMove {
    pub id: String,
    pub expected_revision: i64,
    /// The new parent; `None` makes the board a custom space.
    #[serde(default)]
    pub parent_board_id: Option<String>,
    /// Where its card goes on the new parent when it has none there yet.
    #[serde(default)]
    pub card: Option<CardSpot>,
}

/// Board ids of the subtree rooted at `id` (including it) and its height.
fn subtree(connection: &Connection, id: &str) -> Result<(Vec<String>, usize)> {
    let mut all = vec![id.to_owned()];
    let mut frontier = vec![id.to_owned()];
    let mut height = 1;
    let mut statement = connection.prepare("SELECT id FROM boards WHERE parent_board_id = ?1")?;
    while !frontier.is_empty() {
        let mut next = Vec::new();
        for parent in &frontier {
            let children = statement
                .query_map([parent], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            next.extend(children);
        }
        if next.is_empty() {
            break;
        }
        height += 1;
        if height > workspace::MAX_DEPTH || all.len() + next.len() > 10_000 {
            return Err(AppError::new(ErrorCode::Unexpected));
        }
        all.extend(next.iter().cloned());
        frontier = next;
    }
    Ok((all, height))
}

/// Reparents a board. Refuses cycles and depth beyond `MAX_DEPTH`; project
/// root boards stay roots. The subtree takes the new root's kind, and the
/// board's cards on its old parent move to the new parent (or are removed
/// when it becomes a space). The board itself is never deleted.
pub fn move_board(
    connection: &mut Connection,
    request: BoardMove,
    now_ms: i64,
) -> Result<(BoardSummary, Changes)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let board = guarded(&transaction, &request.id, request.expected_revision)?;
    if board.archived_at.is_some() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    if is_project_root(&transaction, &request.id)? {
        return Err(AppError::validation("id"));
    }
    if board.parent_board_id == request.parent_board_id {
        return Ok((board, Changes::NONE));
    }
    let new_kind = match &request.parent_board_id {
        Some(parent) => {
            uuid(parent, "parentBoardId")?;
            let parent_board = require_active(&transaction, parent)
                .map_err(|_| AppError::validation("parentBoardId"))?;
            if workspace::would_cycle(&transaction, &request.id, parent)? {
                return Err(AppError::validation("parentBoardId"));
            }
            let (_, height) = subtree(&transaction, &request.id)?;
            let depth = workspace::ancestors(&transaction, parent)?.len();
            if depth + height > workspace::MAX_DEPTH {
                return Err(AppError::validation("parentBoardId"));
            }
            parent_board.kind
        }
        None => BoardKind::Space,
    };
    let (ids, _) = subtree(&transaction, &request.id)?;
    for id in &ids {
        transaction.execute(
            "UPDATE boards SET kind = ?2, updated_at = ?3, revision = revision + 1
             WHERE id = ?1 AND kind <> ?2",
            params![id, new_kind.as_str(), now_ms],
        )?;
    }
    transaction.execute(
        "UPDATE boards SET parent_board_id = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![request.id, request.parent_board_id, now_ms],
    )?;
    if let Some(old_parent) = &board.parent_board_id {
        items::move_board_cards(
            &transaction,
            &request.id,
            old_parent,
            request.parent_board_id.as_deref(),
            now_ms,
        )?;
    }
    if let Some(parent) = &request.parent_board_id {
        let placed: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM board_items WHERE board_id = ?1 AND child_board_id = ?2)",
            params![parent, request.id],
            |row| row.get(0),
        )?;
        if !placed {
            let card = request.card.as_ref().ok_or(AppError::validation("card"))?;
            items::insert_reference(
                &transaction,
                items::Reference {
                    id: &card.item_id,
                    board_id: parent,
                    kind: ItemKind::Board,
                    target: &request.id,
                    x: card.x,
                    y: card.y,
                    width: 280,
                    height: 72,
                    parent_item_id: None,
                },
                now_ms,
            )?;
        }
    }
    let board = require_summary(&transaction, &request.id)?;
    transaction.commit()?;
    Ok((board, Changes::BOARDS))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

/// Archives a board with its active sub-boards at one instant, or restores
/// exactly what was archived with it. Project root boards follow their
/// project. Placements and the entities they show are kept.
pub fn set_archived(
    connection: &mut Connection,
    change: BoardArchive,
    now_ms: i64,
) -> Result<(BoardSummary, Changes)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let board = guarded(&transaction, &change.id, change.expected_revision)?;
    if is_project_root(&transaction, &change.id)? {
        return Err(AppError::validation("id"));
    }
    if board.archived_at.is_some() == change.archived {
        return Ok((board, Changes::NONE));
    }
    let (ids, _) = subtree(&transaction, &change.id)?;
    if change.archived {
        for id in &ids {
            transaction.execute(
                "UPDATE boards SET archived_at = ?2, updated_at = ?2, revision = revision + 1
                 WHERE id = ?1 AND archived_at IS NULL",
                params![id, now_ms],
            )?;
        }
    } else {
        if let Some(parent) = &board.parent_board_id {
            // A sub-board comes back only under an active parent.
            require_active(&transaction, parent).map_err(|_| AppError::validation("id"))?;
        }
        for id in &ids {
            transaction.execute(
                "UPDATE boards SET archived_at = NULL, updated_at = ?3, revision = revision + 1
                 WHERE id = ?1 AND archived_at = ?2",
                params![id, board.archived_at, now_ms],
            )?;
        }
    }
    let board = require_summary(&transaction, &change.id)?;
    transaction.commit()?;
    Ok((board, Changes::BOARDS))
}

/// Saves the pan/zoom position. Viewport is per-device view state: last
/// write wins, and it does not change the board's revision or emit a change.
pub fn save_viewport(connection: &mut Connection, id: &str, viewport: Viewport) -> Result<()> {
    uuid(id, "id")?;
    let valid = viewport.x.is_finite()
        && viewport.y.is_finite()
        && viewport.x.abs() <= 10_000_000.0
        && viewport.y.abs() <= 10_000_000.0
        && (0.1..=4.0).contains(&viewport.zoom);
    if !valid {
        return Err(AppError::validation("viewport"));
    }
    let updated = connection.execute(
        "UPDATE boards SET viewport_x = ?2, viewport_y = ?3, zoom = ?4 WHERE id = ?1",
        params![id, viewport.x, viewport.y, viewport.zoom],
    )?;
    if updated == 1 {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::NotFound))
    }
}

/// Triggers added by migration 015.
pub const TRIGGERS: &[&str] = &[
    "board_items_parent_insert",
    "board_items_parent_update",
    "board_connectors_same_board",
];

/// Checks the schema introduced by `015_boards.sql`.
pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare("SELECT pin_order FROM boards LIMIT 0")?;
    connection.prepare(
        "SELECT operation_id, board_id, template, applied_at FROM board_template_runs LIMIT 0",
    )?;
    let present: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type = 'trigger' AND name IN (?1, ?2, ?3)",
        params![TRIGGERS[0], TRIGGERS[1], TRIGGERS[2]],
        |row| row.get(0),
    )?;
    if present != TRIGGERS.len() as i64 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

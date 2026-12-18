//! Board placements: reference cards for canonical entities, content cards,
//! batched geometry, container membership, removal, Inbox placement and
//! conversion, and the picker search for existing entities.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::{bump_guard, content, id_set, require_active, uuid, Changes, MAX_ITEMS_PER_BOARD};
use crate::{
    capture::{self, convert::ConvertItem},
    tasks::{self, Status, Task},
    workspace::{self, EntityRef, EntityType},
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Task,
    Note,
    Milestone,
    Resource,
    Attachment,
    Board,
    Project,
    InboxItem,
    Code,
    Table,
    Shape,
    Column,
    Group,
    Label,
    DecisionLog,
    // M4 (ADR-045): learning topics, Explore items and resource collections.
    LearningTopic,
    ExploreItem,
    Collection,
}

impl ItemKind {
    pub const ALL: [Self; 18] = [
        Self::Task,
        Self::Note,
        Self::Milestone,
        Self::Resource,
        Self::Attachment,
        Self::Board,
        Self::Project,
        Self::InboxItem,
        Self::Code,
        Self::Table,
        Self::Shape,
        Self::Column,
        Self::Group,
        Self::Label,
        Self::DecisionLog,
        Self::LearningTopic,
        Self::ExploreItem,
        Self::Collection,
    ];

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
            Self::Code => "code",
            Self::Table => "table",
            Self::Shape => "shape",
            Self::Column => "column",
            Self::Group => "group",
            Self::Label => "label",
            Self::DecisionLog => "decision_log",
            Self::LearningTopic => "learning_topic",
            Self::ExploreItem => "explore_item",
            Self::Collection => "collection",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| {
                rusqlite::Error::InvalidColumnType(0, "kind".into(), rusqlite::types::Type::Text)
            })
    }

    /// The entity a reference kind shows; `None` for content kinds.
    pub fn entity_type(self) -> Option<EntityType> {
        Some(match self {
            Self::Task => EntityType::Task,
            Self::Note => EntityType::Note,
            Self::Milestone => EntityType::Milestone,
            Self::Resource => EntityType::Resource,
            Self::Attachment => EntityType::Attachment,
            Self::Board => EntityType::Board,
            Self::Project => EntityType::Project,
            Self::InboxItem => EntityType::InboxItem,
            Self::LearningTopic => EntityType::LearningTopic,
            Self::ExploreItem => EntityType::ExploreItem,
            Self::Collection => EntityType::Collection,
            _ => return None,
        })
    }

    /// Groups and Kanban columns contain other placements.
    pub fn is_container(self) -> bool {
        matches!(self, Self::Group | Self::Column)
    }
}

/// Whether a placement's target can be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetState {
    /// A content card: nothing to reference.
    Content,
    Ok,
    /// The target exists but is archived (or hidden by an archived container).
    Archived,
    /// The target was permanently deleted.
    Missing,
}

/// Display data of a placement's target, read with plain SQL so every
/// placement of one entity shows the same canonical record.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityView {
    #[serde(rename_all = "camelCase")]
    Task {
        id: String,
        title: String,
        status: Status,
        priority: Option<u8>,
        due_date: Option<String>,
        planned_date: Option<String>,
        list_name: String,
        area_color: Option<String>,
        project_id: Option<String>,
        revision: i64,
    },
    #[serde(rename_all = "camelCase")]
    Note {
        id: String,
        title: String,
        excerpt: String,
        private: bool,
        revision: i64,
    },
    #[serde(rename_all = "camelCase")]
    Milestone {
        id: String,
        title: String,
        due_date: Option<String>,
        status: String,
        project_id: String,
        project_name: String,
    },
    #[serde(rename_all = "camelCase")]
    Resource {
        id: String,
        kind: String,
        title: String,
        url: Option<String>,
        host: Option<String>,
        notes: String,
        attachment_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Attachment {
        id: String,
        name: String,
        mime_type: String,
        byte_size: i64,
        created_at: i64,
    },
    #[serde(rename_all = "camelCase")]
    Board {
        id: String,
        title: String,
        card_count: i64,
    },
    #[serde(rename_all = "camelCase")]
    Project {
        id: String,
        name: String,
        status: String,
        description: String,
    },
    #[serde(rename_all = "camelCase")]
    InboxItem {
        id: String,
        text: String,
        url: Option<String>,
        state: String,
        private: bool,
        attachment_name: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    LearningTopic {
        id: String,
        title: String,
        state: String,
        next_step: String,
    },
    #[serde(rename_all = "camelCase")]
    ExploreItem {
        id: String,
        title: String,
        category: String,
        state: String,
        image_attachment_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Collection {
        id: String,
        title: String,
        resource_count: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub board_id: String,
    pub kind: ItemKind,
    /// The referenced entity id (null for content cards and missing targets).
    pub target_id: Option<String>,
    pub state: TargetState,
    pub entity: Option<EntityView>,
    pub parent_item_id: Option<String>,
    pub content: Value,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub z: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

/// The fields a batched geometry change returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemGeometry {
    pub id: String,
    pub parent_item_id: Option<String>,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub z: i64,
    pub updated_at: i64,
    pub revision: i64,
}

const ITEM_COLUMNS: &str = "b.id, b.board_id, b.kind, b.task_id, b.note_id, b.milestone_id,
    b.resource_id, b.attachment_id, b.child_board_id, b.project_id, b.inbox_item_id,
    b.parent_item_id, b.content, b.x, b.y, b.width, b.height, b.z, b.created_at, b.updated_at,
    b.revision, b.learning_topic_id, b.explore_item_id, b.collection_id";

fn item_from_row(row: &Row<'_>) -> rusqlite::Result<Item> {
    let kind = ItemKind::parse(&row.get::<_, String>(2)?)?;
    let mut target_id = None;
    for index in (3..=10).chain(21..=23) {
        if let Some(value) = row.get::<_, Option<String>>(index)? {
            target_id = Some(value);
        }
    }
    let content: String = row.get(12)?;
    let state = match (kind.entity_type(), &target_id) {
        (None, _) => TargetState::Content,
        (Some(_), Some(_)) => TargetState::Ok,
        (Some(_), None) => TargetState::Missing,
    };
    Ok(Item {
        id: row.get(0)?,
        board_id: row.get(1)?,
        kind,
        target_id,
        state,
        entity: None,
        parent_item_id: row.get(11)?,
        content: serde_json::from_str(&content).unwrap_or(Value::Null),
        x: row.get(13)?,
        y: row.get(14)?,
        width: row.get(15)?,
        height: row.get(16)?,
        z: row.get(17)?,
        created_at: row.get(18)?,
        updated_at: row.get(19)?,
        revision: row.get(20)?,
    })
}

/// URL host for link cards, without user info or port. No network access.
pub(crate) fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]"))?
    } else {
        host.split(':').next()?.to_owned()
    };
    (!host.is_empty()).then(|| host.to_lowercase())
}

/// Per-kind display queries. `?1` binds the filter value; each returns the
/// placement id, an archived flag and the view.
type ViewRow = (String, bool, EntityView);

fn view_rows(
    connection: &Connection,
    filter: &str,
    value: &str,
) -> Result<HashMap<String, (bool, EntityView)>> {
    let mut views = HashMap::new();
    let mut run =
        |sql: String, map: &dyn Fn(&Row<'_>) -> rusqlite::Result<ViewRow>| -> Result<()> {
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map([value], |row| map(row))?;
            for row in rows {
                let (id, archived, view) = row?;
                views.insert(id, (archived, view));
            }
            Ok(())
        };
    run(
        format!(
            "SELECT b.id, t.archived_at IS NOT NULL OR l.archived_at IS NOT NULL OR a.archived_at IS NOT NULL,
                    t.id, t.title, t.status, t.priority, t.due_date, t.planned_date, l.name, a.color,
                    t.project_id, t.revision
             FROM board_items b JOIN tasks t ON t.id = b.task_id
             JOIN task_lists l ON l.id = t.list_id JOIN areas a ON a.id = l.area_id WHERE {filter}"
        ),
        &|row| {
            let status: String = row.get(4)?;
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Task {
                    id: row.get(2)?,
                    title: row.get(3)?,
                    status: if status == "completed" {
                        Status::Completed
                    } else {
                        Status::Open
                    },
                    priority: row.get(5)?,
                    due_date: row.get(6)?,
                    planned_date: row.get(7)?,
                    list_name: row.get(8)?,
                    area_color: row.get(9)?,
                    project_id: row.get(10)?,
                    revision: row.get(11)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, n.archived_at IS NOT NULL, n.id, n.privacy = 'private',
                    CASE WHEN n.privacy = 'private' THEN coalesce(n.title, 'Private note')
                         ELSE coalesce(n.title, nullif(substr(trim(n.body), 1, 80), ''), 'Untitled note') END,
                    CASE WHEN n.privacy = 'private' THEN '' ELSE substr(n.body, 1, 600) END, n.revision
             FROM board_items b JOIN notes n ON n.id = b.note_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Note {
                    id: row.get(2)?,
                    private: row.get(3)?,
                    title: row.get(4)?,
                    excerpt: row.get(5)?,
                    revision: row.get(6)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, m.archived_at IS NOT NULL OR p.archived_at IS NOT NULL, m.id, m.title,
                    m.due_date, m.status, p.id, p.name
             FROM board_items b JOIN milestones m ON m.id = b.milestone_id
             JOIN projects p ON p.id = m.project_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Milestone {
                    id: row.get(2)?,
                    title: row.get(3)?,
                    due_date: row.get(4)?,
                    status: row.get(5)?,
                    project_id: row.get(6)?,
                    project_name: row.get(7)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, r.archived_at IS NOT NULL, r.id, r.kind, r.title, r.url,
                    substr(r.notes, 1, 600), r.attachment_id
             FROM board_items b JOIN resources r ON r.id = b.resource_id WHERE {filter}"
        ),
        &|row| {
            let url: Option<String> = row.get(5)?;
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Resource {
                    id: row.get(2)?,
                    kind: row.get(3)?,
                    title: row.get(4)?,
                    host: url.as_deref().and_then(host),
                    url,
                    notes: row.get(6)?,
                    attachment_id: row.get(7)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, 0, a.id, a.original_name, a.mime_type, a.byte_size, a.created_at
             FROM board_items b JOIN attachments a ON a.id = b.attachment_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Attachment {
                    id: row.get(2)?,
                    name: row.get(3)?,
                    mime_type: row.get(4)?,
                    byte_size: row.get(5)?,
                    created_at: row.get(6)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, c.archived_at IS NOT NULL, c.id, c.title,
                    (SELECT count(*) FROM board_items i WHERE i.board_id = c.id)
             FROM board_items b JOIN boards c ON c.id = b.child_board_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Board {
                    id: row.get(2)?,
                    title: row.get(3)?,
                    card_count: row.get(4)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, p.archived_at IS NOT NULL, p.id, p.name, p.status, substr(p.description, 1, 600)
             FROM board_items b JOIN projects p ON p.id = b.project_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Project {
                    id: row.get(2)?,
                    name: row.get(3)?,
                    status: row.get(4)?,
                    description: row.get(5)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, i.state = 'archived', i.id, i.privacy = 'private',
                    CASE WHEN i.privacy = 'private' THEN 'Private capture'
                         ELSE coalesce(substr(trim(i.raw_text), 1, 600), '') END,
                    CASE WHEN i.privacy = 'private' THEN NULL ELSE i.original_url END,
                    i.state, att.original_name
             FROM board_items b JOIN inbox_items i ON i.id = b.inbox_item_id
             LEFT JOIN attachments att ON att.id = i.attachment_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::InboxItem {
                    id: row.get(2)?,
                    private: row.get(3)?,
                    text: row.get(4)?,
                    url: row.get(5)?,
                    state: row.get(6)?,
                    attachment_name: row.get(7)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, t.archived_at IS NOT NULL, t.id, t.title, t.state, t.next_step
             FROM board_items b JOIN learning_topics t ON t.id = b.learning_topic_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::LearningTopic {
                    id: row.get(2)?,
                    title: row.get(3)?,
                    state: row.get(4)?,
                    next_step: row.get(5)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, e.archived_at IS NOT NULL, e.id, e.title, e.category, e.state,
                    e.image_attachment_id
             FROM board_items b JOIN explore_items e ON e.id = b.explore_item_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::ExploreItem {
                    id: row.get(2)?,
                    title: row.get(3)?,
                    category: row.get(4)?,
                    state: row.get(5)?,
                    image_attachment_id: row.get(6)?,
                },
            ))
        },
    )?;
    run(
        format!(
            "SELECT b.id, c.archived_at IS NOT NULL, c.id, c.title,
                    (SELECT count(*) FROM collection_resources r WHERE r.collection_id = c.id)
             FROM board_items b JOIN resource_collections c ON c.id = b.collection_id WHERE {filter}"
        ),
        &|row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                EntityView::Collection {
                    id: row.get(2)?,
                    title: row.get(3)?,
                    resource_count: row.get(4)?,
                },
            ))
        },
    )?;
    Ok(views)
}

fn load(connection: &Connection, filter: &str, value: &str) -> Result<Vec<Item>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {ITEM_COLUMNS} FROM board_items b WHERE {filter} ORDER BY b.z, b.created_at, b.id"
    ))?;
    let mut items = statement
        .query_map([value], item_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut views = view_rows(connection, filter, value)?;
    for item in &mut items {
        if let Some((archived, view)) = views.remove(&item.id) {
            if archived {
                item.state = TargetState::Archived;
            }
            item.entity = Some(view);
        }
    }
    Ok(items)
}

pub(crate) fn on_board(connection: &Connection, board_id: &str) -> Result<Vec<Item>> {
    load(connection, "b.board_id = ?1", board_id)
}

pub(crate) fn get(connection: &Connection, id: &str) -> Result<Option<Item>> {
    Ok(load(connection, "b.id = ?1", id)?.pop())
}

fn require(connection: &Connection, id: &str) -> Result<Item> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

fn geometry(x: i64, y: i64, width: i64, height: i64) -> Result<()> {
    if !(-1_000_000..=1_000_000).contains(&x) || !(-1_000_000..=1_000_000).contains(&y) {
        return Err(AppError::validation("position"));
    }
    if !(40..=4_000).contains(&width) || !(24..=4_000).contains(&height) {
        return Err(AppError::validation("size"));
    }
    Ok(())
}

fn z_value(z: i64) -> Result<i64> {
    if (-1_000_000_000..=1_000_000_000).contains(&z) {
        Ok(z)
    } else {
        Err(AppError::validation("z"))
    }
}

/// A valid container for `kind` on `board_id`. Containers are never nested,
/// so membership can never form a cycle.
fn require_parent(
    connection: &Connection,
    board_id: &str,
    kind: ItemKind,
    parent: &str,
    child: Option<&str>,
) -> Result<()> {
    uuid(parent, "parentItemId")?;
    if kind.is_container() || child == Some(parent) {
        return Err(AppError::validation("parentItemId"));
    }
    let valid: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM board_items WHERE id = ?1 AND board_id = ?2 AND kind IN ('group', 'column'))",
        params![parent, board_id],
        |row| row.get(0),
    )?;
    if valid {
        Ok(())
    } else {
        Err(AppError::validation("parentItemId"))
    }
}

fn next_z(connection: &Connection, board_id: &str) -> Result<i64> {
    Ok(connection.query_row(
        "SELECT coalesce(max(z), 0) + 1 FROM board_items WHERE board_id = ?1",
        [board_id],
        |row| row.get(0),
    )?)
}

fn room(connection: &Connection, board_id: &str) -> Result<()> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM board_items WHERE board_id = ?1",
        [board_id],
        |row| row.get(0),
    )?;
    if count >= MAX_ITEMS_PER_BOARD {
        Err(AppError::validation("boardId"))
    } else {
        Ok(())
    }
}

/// An existing placement with the same id: an identical retry is a no-op,
/// anything else is a conflict. `None` when the id is free.
fn retried(
    connection: &Connection,
    id: &str,
    board_id: &str,
    kind: ItemKind,
    target: Option<&str>,
) -> Result<Option<bool>> {
    let existing: Option<(String, String, Option<String>)> = connection
        .query_row(
            &format!(
                "SELECT board_id, kind, {} FROM board_items WHERE id = ?1",
                kind.entity_type().map(EntityType::column).unwrap_or("NULL")
            ),
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    match existing {
        None => Ok(None),
        Some((board, stored_kind, stored_target))
            if board == board_id
                && stored_kind == kind.as_str()
                && (target.is_none() || stored_target.as_deref() == target) =>
        {
            Ok(Some(false))
        }
        Some(_) => Err(AppError::new(ErrorCode::Conflict)),
    }
}

pub(crate) struct Reference<'a> {
    pub id: &'a str,
    pub board_id: &'a str,
    pub kind: ItemKind,
    pub target: &'a str,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub parent_item_id: Option<&'a str>,
}

/// Places an existing entity inside the caller's transaction. The target is
/// checked with `workspace::require`. Returns `false` for an identical retry.
pub(crate) fn insert_reference(
    transaction: &Transaction<'_>,
    reference: Reference<'_>,
    now_ms: i64,
) -> Result<bool> {
    uuid(reference.id, "id")?;
    let entity_type = reference
        .kind
        .entity_type()
        .ok_or(AppError::validation("kind"))?;
    if retried(
        transaction,
        reference.id,
        reference.board_id,
        reference.kind,
        Some(reference.target),
    )?
    .is_some()
    {
        return Ok(false);
    }
    geometry(reference.x, reference.y, reference.width, reference.height)?;
    workspace::require(
        transaction,
        &EntityRef {
            entity_type,
            id: reference.target.to_owned(),
        },
    )?;
    if entity_type == EntityType::Board && reference.target == reference.board_id {
        return Err(AppError::validation("entityId"));
    }
    if let Some(parent) = reference.parent_item_id {
        require_parent(
            transaction,
            reference.board_id,
            reference.kind,
            parent,
            None,
        )?;
    }
    room(transaction, reference.board_id)?;
    let z = next_z(transaction, reference.board_id)?;
    transaction.execute(
        &format!(
            "INSERT INTO board_items (id, board_id, kind, {}, parent_item_id, content, x, y, width, height, z,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, '{{}}', ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            entity_type.column()
        ),
        params![
            reference.id,
            reference.board_id,
            reference.kind.as_str(),
            reference.target,
            reference.parent_item_id,
            reference.x,
            reference.y,
            reference.width,
            reference.height,
            z,
            now_ms
        ],
    )?;
    Ok(true)
}

/// A task created on a board: a normal task in the default (or given) list,
/// linked to the board's project.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardTask {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default)]
    pub priority: Option<u8>,
    #[serde(default)]
    pub due_date: Option<String>,
}

/// A note created on a board: a normal standalone note.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardNote {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewItem {
    /// Client-generated so a retried create returns the same placement.
    pub id: String,
    pub board_id: String,
    pub kind: ItemKind,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    #[serde(default)]
    pub parent_item_id: Option<String>,
    /// An existing entity to place (reference kinds).
    #[serde(default)]
    pub target_id: Option<String>,
    /// Content for content kinds, or `{ caption }` for reference kinds.
    #[serde(default)]
    pub content: Option<Value>,
    /// Creates a canonical task and places it (kind `task`).
    #[serde(default)]
    pub new_task: Option<BoardTask>,
    /// Creates a canonical note and places it (kind `note`).
    #[serde(default)]
    pub new_note: Option<BoardNote>,
}

/// Creates one placement. Reference kinds place an existing entity or (task
/// and note) create the canonical entity in the same transaction; content
/// kinds store validated JSON. New sub-boards go through `boards::create`.
pub fn create_item(
    connection: &mut Connection,
    new: NewItem,
    now_ms: i64,
) -> Result<(Item, Changes)> {
    uuid(&new.id, "id")?;
    uuid(&new.board_id, "boardId")?;
    geometry(new.x, new.y, new.width, new.height)?;
    let creating = new.new_task.is_some() as u8 + new.new_note.is_some() as u8;
    let referencing = new.target_id.is_some() as u8;
    match (new.kind, creating, referencing) {
        (ItemKind::Task, 1, 0) if new.new_task.is_some() => {}
        (ItemKind::Note, 1, 0) if new.new_note.is_some() => {}
        (kind, 0, 1) if kind.entity_type().is_some() => {}
        (kind, 0, 0) if kind.entity_type().is_none() => {}
        _ => return Err(AppError::validation("kind")),
    }
    let content = content::validate(new.kind, new.content)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &new.board_id)?;
    let mut changes = Changes::NONE;
    let target = if let Some(task) = new.new_task {
        let (task, created) = tasks::insert_detailed(
            &transaction,
            tasks::CreateTask {
                id: task.id,
                title: task.title,
                list_id: task.list_id,
                priority: task.priority,
                due_date: task.due_date,
                ..tasks::CreateTask::default()
            },
            now_ms,
        )?;
        if created {
            if let Some(project) = workspace::project_of_board(&transaction, &new.board_id)? {
                transaction.execute(
                    "UPDATE tasks SET project_id = ?2 WHERE id = ?1",
                    params![task.id, project],
                )?;
            }
            changes.tasks = true;
        }
        Some(task.id)
    } else if let Some(note) = new.new_note {
        let (note, created) = capture::notes::insert(
            &transaction,
            capture::notes::NewNote {
                id: note.id,
                title: note.title,
                body: note.body,
                privacy: capture::Privacy::Standard,
            },
            now_ms,
        )?;
        changes.capture = created;
        Some(note.id)
    } else {
        new.target_id
    };
    let placed = match &target {
        Some(target) => insert_reference(
            &transaction,
            Reference {
                id: &new.id,
                board_id: &new.board_id,
                kind: new.kind,
                target,
                x: new.x,
                y: new.y,
                width: new.width,
                height: new.height,
                parent_item_id: new.parent_item_id.as_deref(),
            },
            now_ms,
        )?,
        None => {
            if retried(&transaction, &new.id, &new.board_id, new.kind, None)?.is_some() {
                false
            } else {
                if let Some(parent) = &new.parent_item_id {
                    require_parent(&transaction, &new.board_id, new.kind, parent, None)?;
                }
                room(&transaction, &new.board_id)?;
                let z = next_z(&transaction, &new.board_id)?;
                transaction.execute(
                    "INSERT INTO board_items (id, board_id, kind, parent_item_id, content, x, y, width, height, z,
                         created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                    params![
                        new.id,
                        new.board_id,
                        new.kind.as_str(),
                        new.parent_item_id,
                        content,
                        new.x,
                        new.y,
                        new.width,
                        new.height,
                        z,
                        now_ms
                    ],
                )?;
                true
            }
        }
    };
    if placed {
        if content != "{}" && target.is_some() {
            transaction.execute(
                "UPDATE board_items SET content = ?2 WHERE id = ?1",
                params![new.id, content],
            )?;
        }
        changes.boards = true;
    }
    let item = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((item, changes))
}

/// `Some(None)` for an explicit null, `None` when the field is absent.
fn explicit<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemChange {
    pub id: String,
    pub expected_revision: i64,
    #[serde(default)]
    pub x: Option<i64>,
    #[serde(default)]
    pub y: Option<i64>,
    #[serde(default)]
    pub width: Option<i64>,
    #[serde(default)]
    pub height: Option<i64>,
    #[serde(default)]
    pub z: Option<i64>,
    /// Absent keeps membership; `null` leaves its container.
    #[serde(default, deserialize_with = "explicit")]
    pub parent_item_id: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemsUpdate {
    pub board_id: String,
    pub changes: Vec<ItemChange>,
}

fn geometry_of(connection: &Connection, id: &str) -> Result<ItemGeometry> {
    Ok(connection.query_row(
        "SELECT id, parent_item_id, x, y, width, height, z, updated_at, revision FROM board_items WHERE id = ?1",
        [id],
        |row| {
            Ok(ItemGeometry {
                id: row.get(0)?,
                parent_item_id: row.get(1)?,
                x: row.get(2)?,
                y: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                z: row.get(6)?,
                updated_at: row.get(7)?,
                revision: row.get(8)?,
            })
        },
    )?)
}

/// Moves, resizes, reorders and regroups placements of one board in one
/// transaction. Every change carries its revision; any conflict or invalid
/// value rolls back the whole batch.
pub fn update_items(
    connection: &mut Connection,
    update: ItemsUpdate,
    now_ms: i64,
) -> Result<(Vec<ItemGeometry>, Changes)> {
    uuid(&update.board_id, "boardId")?;
    id_set(update.changes.iter().map(|change| &change.id), "changes")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &update.board_id)?;
    let mut changed = false;
    let mut results = Vec::with_capacity(update.changes.len());
    for change in &update.changes {
        let current: Option<(String, String, i64)> = transaction
            .query_row(
                "SELECT board_id, kind, revision FROM board_items WHERE id = ?1",
                [&change.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((board, kind, revision)) = current else {
            return Err(AppError::new(ErrorCode::NotFound));
        };
        if board != update.board_id {
            return Err(AppError::validation("changes"));
        }
        if revision != change.expected_revision {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let kind = ItemKind::parse(&kind)?;
        let before = geometry_of(&transaction, &change.id)?;
        let x = change.x.unwrap_or(before.x);
        let y = change.y.unwrap_or(before.y);
        let width = change.width.unwrap_or(before.width);
        let height = change.height.unwrap_or(before.height);
        let z = z_value(change.z.unwrap_or(before.z))?;
        geometry(x, y, width, height)?;
        let parent = match &change.parent_item_id {
            Some(Some(parent)) => {
                require_parent(&transaction, &board, kind, parent, Some(&change.id))?;
                Some(parent.clone())
            }
            Some(None) => None,
            None => before.parent_item_id.clone(),
        };
        let same = (x, y, width, height, z, &parent)
            == (
                before.x,
                before.y,
                before.width,
                before.height,
                before.z,
                &before.parent_item_id,
            );
        if !same {
            bump_guard(revision)?;
            transaction.execute(
                "UPDATE board_items SET x = ?2, y = ?3, width = ?4, height = ?5, z = ?6, parent_item_id = ?7,
                     updated_at = ?8, revision = revision + 1
                 WHERE id = ?1",
                params![change.id, x, y, width, height, z, parent, now_ms],
            )?;
            changed = true;
        }
        results.push(geometry_of(&transaction, &change.id)?);
    }
    transaction.commit()?;
    Ok((
        results,
        if changed {
            Changes::BOARDS
        } else {
            Changes::NONE
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemContentEdit {
    pub id: String,
    pub expected_revision: i64,
    pub content: Value,
}

/// Replaces a card's content (content kinds) or caption (reference kinds).
pub fn edit_item_content(
    connection: &mut Connection,
    edit: ItemContentEdit,
    now_ms: i64,
) -> Result<(Item, Changes)> {
    uuid(&edit.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let item = require(&transaction, &edit.id)?;
    require_active(&transaction, &item.board_id)?;
    if item.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let content = content::validate(item.kind, Some(edit.content))?;
    let stored: String = transaction.query_row(
        "SELECT content FROM board_items WHERE id = ?1",
        [&edit.id],
        |row| row.get(0),
    )?;
    if stored == content {
        return Ok((item, Changes::NONE));
    }
    bump_guard(item.revision)?;
    transaction.execute(
        "UPDATE board_items SET content = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![edit.id, content, now_ms],
    )?;
    let item = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((item, Changes::BOARDS))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revisioned {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemsRemove {
    pub board_id: String,
    pub items: Vec<Revisioned>,
}

/// Removes placements (never the entities they show). Their connectors go
/// with them; members of a removed container stay on the board, ungrouped.
/// Already-removed ids are skipped so a retry succeeds.
pub fn remove_items(
    connection: &mut Connection,
    request: ItemsRemove,
    now_ms: i64,
) -> Result<Changes> {
    uuid(&request.board_id, "boardId")?;
    id_set(request.items.iter().map(|item| &item.id), "items")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &request.board_id)?;
    let removing: std::collections::HashSet<&str> =
        request.items.iter().map(|item| item.id.as_str()).collect();
    let mut changed = false;
    for item in &request.items {
        let current: Option<(String, i64)> = transaction
            .query_row(
                "SELECT board_id, revision FROM board_items WHERE id = ?1",
                [&item.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((board, revision)) = current else {
            continue;
        };
        if board != request.board_id {
            return Err(AppError::validation("items"));
        }
        if revision != item.expected_revision {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let members = {
            let mut statement =
                transaction.prepare("SELECT id FROM board_items WHERE parent_item_id = ?1")?;
            let ids = statement
                .query_map([&item.id], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        for member in members
            .iter()
            .filter(|member| !removing.contains(member.as_str()))
        {
            transaction.execute(
                "UPDATE board_items SET parent_item_id = NULL, updated_at = ?2, revision = revision + 1 WHERE id = ?1",
                params![member, now_ms],
            )?;
        }
        transaction.execute("DELETE FROM board_items WHERE id = ?1", [&item.id])?;
        changed = true;
    }
    transaction.commit()?;
    Ok(if changed {
        Changes::BOARDS
    } else {
        Changes::NONE
    })
}

/// After a reparent: the board's cards on its old parent move to the new
/// parent (ungrouped, without connectors) or are removed when it becomes a
/// root space.
pub(crate) fn move_board_cards(
    transaction: &Transaction<'_>,
    board_id: &str,
    old_parent: &str,
    new_parent: Option<&str>,
    now_ms: i64,
) -> Result<()> {
    let cards = {
        let mut statement = transaction
            .prepare("SELECT id FROM board_items WHERE board_id = ?1 AND child_board_id = ?2")?;
        let ids = statement
            .query_map(params![old_parent, board_id], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids
    };
    for card in cards {
        transaction.execute(
            "DELETE FROM board_connectors WHERE from_item_id = ?1 OR to_item_id = ?1",
            [&card],
        )?;
        match new_parent {
            Some(parent) => {
                let z = next_z(transaction, parent)?;
                transaction.execute(
                    "UPDATE board_items SET board_id = ?2, parent_item_id = NULL, z = ?3, updated_at = ?4,
                         revision = revision + 1
                     WHERE id = ?1",
                    params![card, parent, z, now_ms],
                )?;
            }
            None => {
                transaction.execute("DELETE FROM board_items WHERE id = ?1", [&card])?;
            }
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskStatusChange {
    pub task_id: String,
    pub status: Status,
    pub operation_id: String,
}

/// Completes or reopens a task from a board card. The canonical task changes,
/// so every placement and every task view shows the new state.
pub fn set_task_status(
    connection: &mut Connection,
    change: TaskStatusChange,
    now_ms: i64,
) -> Result<(Task, Changes)> {
    let (task, changed) = tasks::set_status(
        connection,
        tasks::StatusChange {
            id: change.task_id,
            status: change.status,
            operation_id: change.operation_id,
        },
        now_ms,
    )?;
    Ok((
        task,
        Changes {
            boards: changed,
            tasks: changed,
            capture: false,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxToCard {
    pub board_id: String,
    /// An existing Inbox card to convert in place, or a new placement id.
    pub item_id: String,
    pub inbox_item_id: String,
    pub target: capture::Target,
    /// Client-generated: a retry returns the same task or note.
    pub operation_id: String,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    #[serde(default)]
    pub list_id: Option<String>,
}

/// Converts an Inbox capture into a task or note card on a board, through
/// the Inbox's own conversion (the capture is kept as provenance). An Inbox
/// card with `item_id` becomes the new card in place.
pub fn convert_inbox_to_card(
    connection: &mut Connection,
    request: InboxToCard,
    now_ms: i64,
) -> Result<(Item, Changes)> {
    uuid(&request.board_id, "boardId")?;
    uuid(&request.item_id, "itemId")?;
    uuid(&request.inbox_item_id, "inboxItemId")?;
    geometry(request.x, request.y, request.width, request.height)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &request.board_id)?;
    let existing = get(&transaction, &request.item_id)?;
    if let Some(item) = &existing {
        let convertible = item.board_id == request.board_id
            && matches!(
                item.kind,
                ItemKind::InboxItem | ItemKind::Task | ItemKind::Note
            );
        if !convertible {
            return Err(AppError::new(ErrorCode::Conflict));
        }
    }
    let result = capture::convert::convert_in(
        &transaction,
        request.target,
        request.list_id,
        vec![ConvertItem {
            item_id: request.inbox_item_id.clone(),
            operation_id: request.operation_id.clone(),
            title: None,
        }],
        now_ms,
    )?;
    let conversion = result
        .conversions
        .first()
        .ok_or(AppError::new(ErrorCode::Unexpected))?;
    let (kind, target) = match (request.target, &conversion.task_id, &conversion.note_id) {
        (capture::Target::Task, Some(task), _) => (ItemKind::Task, task.clone()),
        (capture::Target::Note, _, Some(note)) => (ItemKind::Note, note.clone()),
        // The converted entity was later deleted: nothing to place.
        _ => return Err(AppError::new(ErrorCode::Conflict)),
    };
    if result.created && kind == ItemKind::Task {
        if let Some(project) = workspace::project_of_board(&transaction, &request.board_id)? {
            transaction.execute(
                "UPDATE tasks SET project_id = ?2 WHERE id = ?1 AND project_id IS NULL",
                params![target, project],
            )?;
        }
    }
    let column = kind.entity_type().map(EntityType::column).unwrap_or("NULL");
    match existing {
        Some(item) if item.kind == ItemKind::InboxItem => {
            if item.target_id.as_deref() != Some(request.inbox_item_id.as_str()) {
                return Err(AppError::new(ErrorCode::Conflict));
            }
            bump_guard(item.revision)?;
            transaction.execute(
                &format!(
                    "UPDATE board_items SET kind = ?2, inbox_item_id = NULL, {column} = ?3, updated_at = ?4,
                         revision = revision + 1
                     WHERE id = ?1"
                ),
                params![item.id, kind.as_str(), target, now_ms],
            )?;
        }
        Some(item) => {
            // A retry after the card was already converted.
            if item.kind != kind || item.target_id.as_deref() != Some(target.as_str()) {
                return Err(AppError::new(ErrorCode::Conflict));
            }
        }
        None => {
            insert_reference(
                &transaction,
                Reference {
                    id: &request.item_id,
                    board_id: &request.board_id,
                    kind,
                    target: &target,
                    x: request.x,
                    y: request.y,
                    width: request.width,
                    height: request.height,
                    parent_item_id: None,
                },
                now_ms,
            )?;
        }
    }
    let item = require(&transaction, &request.item_id)?;
    transaction.commit()?;
    let changes = if result.created {
        Changes {
            boards: true,
            tasks: kind == ItemKind::Task,
            capture: true,
        }
    } else {
        Changes::NONE
    };
    Ok((item, changes))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlaceableQuery {
    pub entity_type: EntityType,
    #[serde(default)]
    pub query: String,
    /// Leaves this board out of board results (a board cannot hold itself).
    #[serde(default)]
    pub board_id: Option<String>,
}

/// An existing entity offered by the "place existing" picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placeable {
    pub id: String,
    pub title: String,
    pub subtitle: String,
}

pub const PLACEABLE_LIMIT: i64 = 50;

/// Active entities of one type whose title contains `query` (case-insensitive),
/// most recently updated first. Private notes and captures match by title only.
/// Files are uploaded rather than picked.
pub fn placeable(connection: &Connection, query: PlaceableQuery) -> Result<Vec<Placeable>> {
    let text = query.query.trim();
    if text.chars().count() > 200 {
        return Err(AppError::validation("query"));
    }
    if let Some(board) = &query.board_id {
        uuid(board, "boardId")?;
    }
    let pattern = format!(
        "%{}%",
        text.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let exclude = query.board_id.unwrap_or_default();
    let sql = match query.entity_type {
        EntityType::Task => {
            "SELECT t.id, t.title, l.name || CASE WHEN t.status = 'completed' THEN ' · Completed' ELSE '' END
             FROM tasks t JOIN task_lists l ON l.id = t.list_id JOIN areas a ON a.id = l.area_id
             WHERE t.archived_at IS NULL AND l.archived_at IS NULL AND a.archived_at IS NULL
               AND t.title LIKE ?1 ESCAPE '\\' AND ?2 = ?2
             ORDER BY t.status = 'completed', t.updated_at DESC LIMIT ?3"
        }
        EntityType::Note => {
            "SELECT id, CASE WHEN privacy = 'private' THEN coalesce(title, 'Private note')
                        ELSE coalesce(title, nullif(substr(trim(body), 1, 80), ''), 'Untitled note') END,
                    CASE WHEN privacy = 'private' THEN 'Private note' ELSE 'Note' END
             FROM notes WHERE archived_at IS NULL AND ?2 = ?2
               AND (coalesce(title, '') LIKE ?1 ESCAPE '\\' OR (privacy = 'standard' AND body LIKE ?1 ESCAPE '\\'))
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::Milestone => {
            "SELECT m.id, m.title, p.name || coalesce(' · due ' || m.due_date, '')
             FROM milestones m JOIN projects p ON p.id = m.project_id
             WHERE m.archived_at IS NULL AND p.archived_at IS NULL AND m.title LIKE ?1 ESCAPE '\\' AND ?2 = ?2
             ORDER BY m.status = 'done', m.due_date IS NULL, m.due_date, m.updated_at DESC LIMIT ?3"
        }
        EntityType::Resource => {
            "SELECT id, title, CASE WHEN kind = 'link' THEN coalesce(url, '') ELSE 'File' END
             FROM resources WHERE archived_at IS NULL AND ?2 = ?2
               AND (title LIKE ?1 ESCAPE '\\' OR coalesce(url, '') LIKE ?1 ESCAPE '\\')
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::Board => {
            "SELECT id, title, CASE WHEN kind = 'project' THEN 'Project board' ELSE 'Space' END
             FROM boards WHERE archived_at IS NULL AND id <> ?2 AND title LIKE ?1 ESCAPE '\\'
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::Project => {
            "SELECT id, name, replace(status, '_', ' ') FROM projects
             WHERE archived_at IS NULL AND name LIKE ?1 ESCAPE '\\' AND ?2 = ?2
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::InboxItem => {
            "SELECT i.id,
                    CASE WHEN i.privacy = 'private' THEN 'Private capture'
                         ELSE coalesce(substr(trim(i.raw_text), 1, 120), i.original_url, a.original_name, 'Capture') END,
                    'Inbox'
             FROM inbox_items i LEFT JOIN attachments a ON a.id = i.attachment_id
             WHERE i.state = 'inbox' AND ?2 = ?2 AND (i.privacy = 'private' AND ?1 = '%%'
                OR i.privacy = 'standard' AND (coalesce(i.raw_text, '') LIKE ?1 ESCAPE '\\'
                    OR coalesce(i.original_url, '') LIKE ?1 ESCAPE '\\'
                    OR coalesce(a.original_name, '') LIKE ?1 ESCAPE '\\'))
             ORDER BY i.captured_at DESC LIMIT ?3"
        }
        // M4 core rows (migration 017); their cards arrive with M4 integration.
        EntityType::LearningTopic => {
            "SELECT id, title, replace(state, '_', ' ') FROM learning_topics
             WHERE archived_at IS NULL AND title LIKE ?1 ESCAPE '\\' AND ?2 = ?2
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::ExploreItem => {
            "SELECT id, title, replace(category, '_', ' ') FROM explore_items
             WHERE archived_at IS NULL AND title LIKE ?1 ESCAPE '\\' AND ?2 = ?2
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::Collection => {
            "SELECT id, title, 'Collection' FROM resource_collections
             WHERE archived_at IS NULL AND title LIKE ?1 ESCAPE '\\' AND ?2 = ?2
             ORDER BY updated_at DESC LIMIT ?3"
        }
        EntityType::Attachment => return Err(AppError::validation("entityType")),
    };
    let mut statement = connection.prepare(sql)?;
    let rows = statement
        .query_map(params![pattern, exclude, PLACEABLE_LIMIT], |row| {
            Ok(Placeable {
                id: row.get(0)?,
                title: row.get(1)?,
                subtitle: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

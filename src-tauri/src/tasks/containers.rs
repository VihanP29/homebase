//! Areas and lists: create, rename, color, reorder, archive and restore.
//! Archiving a container hides it and its tasks without archiving the tasks,
//! so restoring the container brings everything back unchanged.

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{bump_guard, id_set, uuid, TaskList};
use crate::{AppError, ErrorCode, Result};

/// Category palette keys from DESIGN_SYSTEM §2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaColor {
    Classes,
    Personal,
    Career,
    Projects,
    Learning,
    LifeAdmin,
}

impl AreaColor {
    fn as_str(self) -> &'static str {
        match self {
            Self::Classes => "classes",
            Self::Personal => "personal",
            Self::Career => "career",
            Self::Projects => "projects",
            Self::Learning => "learning",
            Self::LifeAdmin => "life_admin",
        }
    }

    fn parse(value: Option<String>) -> rusqlite::Result<Option<Self>> {
        Ok(match value.as_deref() {
            None => None,
            Some("classes") => Some(Self::Classes),
            Some("personal") => Some(Self::Personal),
            Some("career") => Some(Self::Career),
            Some("projects") => Some(Self::Projects),
            Some("learning") => Some(Self::Learning),
            Some("life_admin") => Some(Self::LifeAdmin),
            Some(_) => return Err(rusqlite::Error::InvalidQuery),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub id: String,
    pub name: String,
    pub color: Option<AreaColor>,
    pub sort_order: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedArea {
    pub area: Area,
    pub archived_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedList {
    pub list: TaskList,
    pub archived_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewArea {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<AreaColor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AreaEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    pub color: Option<AreaColor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewList {
    pub id: String,
    pub area_id: String,
    pub name: String,
}

/// Rename a list or move it to another area (its tasks move with it).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListEdit {
    pub id: String,
    pub expected_revision: i64,
    pub area_id: String,
    pub name: String,
}

/// The complete new order of active areas. A stale set is a conflict.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AreaOrder {
    pub ids: Vec<String>,
}

/// The complete new order of an area's active lists. A stale set is a conflict.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListOrder {
    pub area_id: String,
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContainerArchive {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

fn name(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 {
        return Err(AppError::validation("name"));
    }
    Ok(trimmed.to_owned())
}

const AREA_COLUMNS: &str = "id, name, color, sort_order, revision, archived_at";

fn area_from_row(row: &Row<'_>) -> rusqlite::Result<(Area, Option<i64>)> {
    Ok((
        Area {
            id: row.get(0)?,
            name: row.get(1)?,
            color: AreaColor::parse(row.get(2)?)?,
            sort_order: row.get(3)?,
            revision: row.get(4)?,
        },
        row.get(5)?,
    ))
}

const LIST_COLUMNS: &str =
    "l.id, l.area_id, a.name, l.name, l.sort_order, l.revision, l.archived_at, a.archived_at";

/// A list with its own and its area's `archived_at`.
type StoredList = (TaskList, Option<i64>, Option<i64>);

fn list_from_row(row: &Row<'_>) -> rusqlite::Result<StoredList> {
    Ok((
        TaskList {
            id: row.get(0)?,
            area_id: row.get(1)?,
            area_name: row.get(2)?,
            name: row.get(3)?,
            sort_order: row.get(4)?,
            revision: row.get(5)?,
        },
        row.get(6)?,
        row.get(7)?,
    ))
}

pub(super) fn active_areas(connection: &Connection) -> Result<Vec<Area>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {AREA_COLUMNS} FROM areas WHERE archived_at IS NULL ORDER BY sort_order, name, id"
    ))?;
    let areas = statement
        .query_map([], area_from_row)?
        .map(|row| row.map(|(area, _)| area))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(areas)
}

pub(super) fn active_lists(connection: &Connection) -> Result<Vec<TaskList>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {LIST_COLUMNS} FROM task_lists l JOIN areas a ON a.id = l.area_id
         WHERE l.archived_at IS NULL AND a.archived_at IS NULL
         ORDER BY a.sort_order, a.name, l.sort_order, l.name"
    ))?;
    let lists = statement
        .query_map([], list_from_row)?
        .map(|row| row.map(|(list, _, _)| list))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(lists)
}

pub(super) fn archived_areas(connection: &Connection) -> Result<Vec<ArchivedArea>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {AREA_COLUMNS} FROM areas WHERE archived_at IS NOT NULL ORDER BY archived_at DESC, id"
    ))?;
    let areas = statement
        .query_map([], area_from_row)?
        .map(|row| {
            row.map(|(area, archived_at)| ArchivedArea {
                area,
                archived_at: archived_at.unwrap_or_default(),
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(areas)
}

pub(super) fn archived_lists(connection: &Connection) -> Result<Vec<ArchivedList>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {LIST_COLUMNS} FROM task_lists l JOIN areas a ON a.id = l.area_id
         WHERE l.archived_at IS NOT NULL ORDER BY l.archived_at DESC, l.id"
    ))?;
    let lists = statement
        .query_map([], list_from_row)?
        .map(|row| {
            row.map(|(list, archived_at, _)| ArchivedList {
                list,
                archived_at: archived_at.unwrap_or_default(),
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(lists)
}

fn area(connection: &Connection, id: &str) -> Result<Option<(Area, Option<i64>)>> {
    Ok(connection
        .query_row(
            &format!("SELECT {AREA_COLUMNS} FROM areas WHERE id = ?1"),
            [id],
            area_from_row,
        )
        .optional()?)
}

fn list(connection: &Connection, id: &str) -> Result<Option<StoredList>> {
    Ok(connection
        .query_row(
            &format!(
                "SELECT {LIST_COLUMNS} FROM task_lists l JOIN areas a ON a.id = l.area_id
                 WHERE l.id = ?1"
            ),
            [id],
            list_from_row,
        )
        .optional()?)
}

fn require_active_area(connection: &Connection, id: &str, field: &'static str) -> Result<Area> {
    uuid(id, field)?;
    match area(connection, id)? {
        Some((area, None)) => Ok(area),
        _ => Err(AppError::validation(field)),
    }
}

/// Active lists in active areas, excluding the given area or list.
fn remaining_lists(connection: &Connection, area_id: &str, list_id: &str) -> Result<i64> {
    Ok(connection.query_row(
        "SELECT count(*) FROM task_lists l JOIN areas a ON a.id = l.area_id
         WHERE l.archived_at IS NULL AND a.archived_at IS NULL AND a.id <> ?1 AND l.id <> ?2",
        params![area_id, list_id],
        |row| row.get(0),
    )?)
}

fn name_taken(connection: &Connection, area_id: &str, name: &str, except: &str) -> Result<bool> {
    // Unique per area across archived lists too (schema UNIQUE(area_id, name)).
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_lists WHERE area_id = ?1 AND name = ?2 AND id <> ?3)",
        params![area_id, name, except],
        |row| row.get(0),
    )?)
}

pub fn create_area(connection: &mut Connection, new: NewArea, now_ms: i64) -> Result<(Area, bool)> {
    uuid(&new.id, "id")?;
    let name = name(&new.name)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some((existing, archived_at)) = area(&transaction, &new.id)? {
        return if archived_at.is_none() && existing.name == name && existing.color == new.color {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    transaction.execute(
        "INSERT INTO areas (id, name, color, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, (SELECT coalesce(max(sort_order), -1) + 1 FROM areas), ?4, ?4)",
        params![new.id, name, new.color.map(AreaColor::as_str), now_ms],
    )?;
    let created = require_active_area(&transaction, &new.id, "id")?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_area(connection: &mut Connection, edit: AreaEdit, now_ms: i64) -> Result<(Area, bool)> {
    uuid(&edit.id, "id")?;
    let name = name(&edit.name)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = match area(&transaction, &edit.id)? {
        Some((area, None)) => area,
        _ => return Err(AppError::new(ErrorCode::NotFound)),
    };
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.name == name && current.color == edit.color {
        return Ok((current, false));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE areas SET name = ?2, color = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = ?1",
        params![edit.id, name, edit.color.map(AreaColor::as_str), now_ms],
    )?;
    let area = require_active_area(&transaction, &edit.id, "id")?;
    transaction.commit()?;
    Ok((area, true))
}

pub fn reorder_areas(connection: &mut Connection, order: AreaOrder, now_ms: i64) -> Result<bool> {
    let ids = id_set(&order.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut current: Vec<String> = active_areas(&transaction)?
        .into_iter()
        .map(|area| area.id)
        .collect();
    let mut requested = ids.clone();
    current.sort();
    requested.sort();
    if current != requested {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let mut changed = false;
    for (index, id) in ids.iter().enumerate() {
        changed |= transaction.execute(
            "UPDATE areas SET sort_order = ?2, updated_at = ?3 WHERE id = ?1 AND sort_order <> ?2",
            params![id, index as i64, now_ms],
        )? > 0;
    }
    transaction.commit()?;
    Ok(changed)
}

/// Archives or restores an area. Its lists and tasks are hidden, not archived.
/// The last active list can't be hidden: quick creation needs a destination.
pub fn set_area_archived(
    connection: &mut Connection,
    change: ContainerArchive,
    now_ms: i64,
) -> Result<bool> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (current, archived_at) =
        area(&transaction, &change.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.revision != change.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if archived_at.is_some() == change.archived {
        return Ok(false);
    }
    if change.archived && remaining_lists(&transaction, &change.id, "")? == 0 {
        return Err(AppError::validation("lastList"));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE areas SET archived_at = ?2, updated_at = ?3, revision = revision + 1 WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    transaction.commit()?;
    Ok(true)
}

pub fn create_list(
    connection: &mut Connection,
    new: NewList,
    now_ms: i64,
) -> Result<(TaskList, bool)> {
    uuid(&new.id, "id")?;
    let name = name(&new.name)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some((existing, archived_at, area_archived)) = list(&transaction, &new.id)? {
        return if archived_at.is_none()
            && area_archived.is_none()
            && existing.name == name
            && existing.area_id == new.area_id
        {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    require_active_area(&transaction, &new.area_id, "areaId")?;
    if name_taken(&transaction, &new.area_id, &name, &new.id)? {
        return Err(AppError::validation("name"));
    }
    transaction.execute(
        "INSERT INTO task_lists (id, area_id, name, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, (SELECT coalesce(max(sort_order), -1) + 1 FROM task_lists
                              WHERE area_id = ?2), ?4, ?4)",
        params![new.id, new.area_id, name, now_ms],
    )?;
    let (created, _, _) =
        list(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_list(
    connection: &mut Connection,
    edit: ListEdit,
    now_ms: i64,
) -> Result<(TaskList, bool)> {
    uuid(&edit.id, "id")?;
    let name = name(&edit.name)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = match list(&transaction, &edit.id)? {
        Some((list, None, None)) => list,
        _ => return Err(AppError::new(ErrorCode::NotFound)),
    };
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.name == name && current.area_id == edit.area_id {
        return Ok((current, false));
    }
    require_active_area(&transaction, &edit.area_id, "areaId")?;
    if name_taken(&transaction, &edit.area_id, &name, &edit.id)? {
        return Err(AppError::validation("name"));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE task_lists SET name = ?2, area_id = ?3, updated_at = ?4, revision = revision + 1,
             sort_order = CASE WHEN area_id = ?3 THEN sort_order ELSE
                 (SELECT coalesce(max(sort_order), -1) + 1 FROM task_lists WHERE area_id = ?3) END
         WHERE id = ?1",
        params![edit.id, name, edit.area_id, now_ms],
    )?;
    let (updated, _, _) =
        list(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((updated, true))
}

pub fn reorder_lists(connection: &mut Connection, order: ListOrder, now_ms: i64) -> Result<bool> {
    let ids = id_set(&order.ids, "ids")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active_area(&transaction, &order.area_id, "areaId")?;
    let mut current: Vec<String> = active_lists(&transaction)?
        .into_iter()
        .filter(|list| list.area_id == order.area_id)
        .map(|list| list.id)
        .collect();
    let mut requested = ids.clone();
    current.sort();
    requested.sort();
    if current != requested {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let mut changed = false;
    for (index, id) in ids.iter().enumerate() {
        changed |= transaction.execute(
            "UPDATE task_lists SET sort_order = ?2, updated_at = ?3
             WHERE id = ?1 AND sort_order <> ?2",
            params![id, index as i64, now_ms],
        )? > 0;
    }
    transaction.commit()?;
    Ok(changed)
}

/// Archives or restores a list. Its tasks are hidden with it, not archived.
pub fn set_list_archived(
    connection: &mut Connection,
    change: ContainerArchive,
    now_ms: i64,
) -> Result<bool> {
    uuid(&change.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (current, archived_at, area_archived) =
        list(&transaction, &change.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if current.revision != change.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if archived_at.is_some() == change.archived {
        return Ok(false);
    }
    if change.archived {
        if area_archived.is_none() && remaining_lists(&transaction, "", &change.id)? == 0 {
            return Err(AppError::validation("lastList"));
        }
    } else if area_archived.is_some() {
        // Restore the area first; otherwise the list would stay hidden.
        return Err(AppError::validation("areaId"));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE task_lists SET archived_at = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = ?1",
        params![change.id, change.archived.then_some(now_ms), now_ms],
    )?;
    transaction.commit()?;
    Ok(true)
}

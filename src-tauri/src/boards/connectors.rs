//! Connectors and arrows between two placements of one board. Removing
//! either placement removes its connectors (foreign-key cascade).

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{bump_guard, require_active, uuid, Changes};
use crate::{AppError, ErrorCode, Result};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorStyle {
    #[default]
    Arrow,
    Line,
    Dashed,
}

impl ConnectorStyle {
    fn as_str(self) -> &'static str {
        match self {
            Self::Arrow => "arrow",
            Self::Line => "line",
            Self::Dashed => "dashed",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "arrow" => Ok(Self::Arrow),
            "line" => Ok(Self::Line),
            "dashed" => Ok(Self::Dashed),
            _ => Err(rusqlite::Error::InvalidColumnType(
                0,
                "style".into(),
                rusqlite::types::Type::Text,
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connector {
    pub id: String,
    pub board_id: String,
    pub from_item_id: String,
    pub to_item_id: String,
    pub label: String,
    pub style: ConnectorStyle,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

const SELECT: &str = "SELECT id, board_id, from_item_id, to_item_id, label, style, created_at,
    updated_at, revision FROM board_connectors";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Connector> {
    Ok(Connector {
        id: row.get(0)?,
        board_id: row.get(1)?,
        from_item_id: row.get(2)?,
        to_item_id: row.get(3)?,
        label: row.get(4)?,
        style: ConnectorStyle::parse(&row.get::<_, String>(5)?)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        revision: row.get(8)?,
    })
}

pub(crate) fn on_board(connection: &Connection, board_id: &str) -> Result<Vec<Connector>> {
    let mut statement = connection.prepare(&format!(
        "{SELECT} WHERE board_id = ?1 ORDER BY created_at, id"
    ))?;
    let connectors = statement
        .query_map([board_id], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(connectors)
}

fn get(connection: &Connection, id: &str) -> Result<Option<Connector>> {
    Ok(connection
        .query_row(&format!("{SELECT} WHERE id = ?1"), [id], from_row)
        .optional()?)
}

fn label(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > 200 {
        return Err(AppError::validation("label"));
    }
    Ok(trimmed.to_owned())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewConnector {
    pub id: String,
    pub board_id: String,
    pub from_item_id: String,
    pub to_item_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub style: ConnectorStyle,
}

pub fn create_connector(
    connection: &mut Connection,
    new: NewConnector,
    now_ms: i64,
) -> Result<(Connector, Changes)> {
    uuid(&new.id, "id")?;
    uuid(&new.board_id, "boardId")?;
    uuid(&new.from_item_id, "fromItemId")?;
    uuid(&new.to_item_id, "toItemId")?;
    if new.from_item_id == new.to_item_id {
        return Err(AppError::validation("toItemId"));
    }
    let label = label(&new.label)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_active(&transaction, &new.board_id)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        return if existing.board_id == new.board_id
            && existing.from_item_id == new.from_item_id
            && existing.to_item_id == new.to_item_id
        {
            Ok((existing, Changes::NONE))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    for (item, field) in [
        (&new.from_item_id, "fromItemId"),
        (&new.to_item_id, "toItemId"),
    ] {
        let on_board: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM board_items WHERE id = ?1 AND board_id = ?2)",
            params![item, new.board_id],
            |row| row.get(0),
        )?;
        if !on_board {
            return Err(AppError::validation(field));
        }
    }
    transaction.execute(
        "INSERT INTO board_connectors (id, board_id, from_item_id, to_item_id, label, style, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            new.id,
            new.board_id,
            new.from_item_id,
            new.to_item_id,
            label,
            new.style.as_str(),
            now_ms
        ],
    )?;
    let connector = get(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((connector, Changes::BOARDS))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectorEdit {
    pub id: String,
    pub expected_revision: i64,
    pub label: String,
    pub style: ConnectorStyle,
}

pub fn edit_connector(
    connection: &mut Connection,
    edit: ConnectorEdit,
    now_ms: i64,
) -> Result<(Connector, Changes)> {
    uuid(&edit.id, "id")?;
    let label = label(&edit.label)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = get(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    require_active(&transaction, &current.board_id)?;
    if current.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if current.label == label && current.style == edit.style {
        return Ok((current, Changes::NONE));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE board_connectors SET label = ?2, style = ?3, updated_at = ?4, revision = revision + 1 WHERE id = ?1",
        params![edit.id, label, edit.style.as_str(), now_ms],
    )?;
    let connector = get(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((connector, Changes::BOARDS))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectorDelete {
    pub id: String,
    pub expected_revision: i64,
}

/// Deletes a connector. A retry after success is a no-op.
pub fn delete_connector(connection: &mut Connection, delete: ConnectorDelete) -> Result<Changes> {
    uuid(&delete.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some(current) = get(&transaction, &delete.id)? else {
        return Ok(Changes::NONE);
    };
    if current.revision != delete.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    transaction.execute("DELETE FROM board_connectors WHERE id = ?1", [&delete.id])?;
    transaction.commit()?;
    Ok(Changes::BOARDS)
}

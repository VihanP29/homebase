//! Task dependencies: `task_id` is blocked by `depends_on_task_id`.

use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{require, uuid};
use crate::{AppError, Result};

/// Upper bound on blockers per task; keeps the read model and UI bounded.
pub const MAX_DEPENDENCIES: i64 = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub task_id: String,
    pub depends_on_task_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DependencyChange {
    pub task_id: String,
    pub depends_on_task_id: String,
}

pub(super) fn all(connection: &Connection) -> Result<Vec<Dependency>> {
    let mut statement = connection.prepare(
        "SELECT task_id, depends_on_task_id FROM task_dependencies
         ORDER BY task_id, created_at, depends_on_task_id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok(Dependency {
                task_id: row.get(0)?,
                depends_on_task_id: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// True when `from` already (transitively) depends on `to`. Archived tasks'
/// links are followed too, so restoring a task can never close a cycle.
fn reaches(connection: &Connection, from: &str, to: &str) -> Result<bool> {
    Ok(connection.query_row(
        "WITH RECURSIVE reach(id) AS (
             SELECT depends_on_task_id FROM task_dependencies WHERE task_id = ?1
             UNION
             SELECT d.depends_on_task_id FROM task_dependencies d JOIN reach r ON d.task_id = r.id
         )
         SELECT EXISTS (SELECT 1 FROM reach WHERE id = ?2)",
        params![from, to],
        |row| row.get(0),
    )?)
}

/// Adds a dependency. Self links and cycles are validation errors; adding an
/// existing link is a no-op. Returns whether anything changed.
pub fn add_dependency(
    connection: &mut Connection,
    change: DependencyChange,
    now_ms: i64,
) -> Result<bool> {
    uuid(&change.task_id, "taskId")?;
    uuid(&change.depends_on_task_id, "dependsOnTaskId")?;
    if change.task_id == change.depends_on_task_id {
        return Err(AppError::validation("dependsOnTaskId"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require(&transaction, &change.task_id)?;
    require(&transaction, &change.depends_on_task_id)?;
    let exists: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_dependencies WHERE task_id = ?1 AND depends_on_task_id = ?2)",
        params![change.task_id, change.depends_on_task_id],
        |row| row.get(0),
    )?;
    if exists {
        return Ok(false);
    }
    // Adding task -> blocker closes a cycle if the blocker already reaches task.
    if reaches(&transaction, &change.depends_on_task_id, &change.task_id)? {
        return Err(AppError::validation("dependsOnTaskId"));
    }
    let count: i64 = transaction.query_row(
        "SELECT count(*) FROM task_dependencies WHERE task_id = ?1",
        [&change.task_id],
        |row| row.get(0),
    )?;
    if count >= MAX_DEPENDENCIES {
        return Err(AppError::validation("dependsOnTaskId"));
    }
    transaction.execute(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, created_at) VALUES (?1, ?2, ?3)",
        params![change.task_id, change.depends_on_task_id, now_ms],
    )?;
    transaction.commit()?;
    Ok(true)
}

/// Removes a dependency. Removing a missing link is a no-op.
pub fn remove_dependency(connection: &mut Connection, change: DependencyChange) -> Result<bool> {
    uuid(&change.task_id, "taskId")?;
    uuid(&change.depends_on_task_id, "dependsOnTaskId")?;
    let removed = connection.execute(
        "DELETE FROM task_dependencies WHERE task_id = ?1 AND depends_on_task_id = ?2",
        params![change.task_id, change.depends_on_task_id],
    )?;
    Ok(removed > 0)
}

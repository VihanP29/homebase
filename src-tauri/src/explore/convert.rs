//! Intentional conversion of an Explore item into a task or a project
//! (PROJECT_BRIEF §11: "Conversion should always be intentional"). The
//! request must carry `confirmed: true`, the item is kept unchanged, and the
//! link is recorded in `explore_conversions`. A retry with the same operation
//! id returns the original conversion. The new task gets no due date.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{require, Conversion, ExploreItem, TargetType};
use crate::{
    activity::{self, Activity, ActivityKind},
    capture::truncate,
    projects::{self, NewProject, ProjectStatus},
    tasks::{self, uuid, CreateTask},
    AppError, ErrorCode, Result,
};

/// Task notes and project descriptions keep the item's description and link.
const MAX_TASK_NOTES: usize = 20_000;
const MAX_PROJECT_DESCRIPTION: usize = 2000;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConvertTarget {
    #[serde(rename_all = "camelCase")]
    Task {
        /// Client-generated id of the new task.
        task_id: String,
        /// Defaults to the default task list.
        #[serde(default)]
        list_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Project {
        /// Client-generated ids of the new project and its root board.
        project_id: String,
        board_id: String,
        #[serde(default)]
        status: ProjectStatus,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConvertExplore {
    pub id: String,
    /// Client-generated: one explicit user action.
    pub operation_id: String,
    /// The user confirmed the conversion; anything else is refused.
    pub confirmed: bool,
    pub target: ConvertTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionResult {
    /// The Explore item, kept, with its conversions.
    pub item: ExploreItem,
    pub conversion: Conversion,
    /// Whether this call converted anything (false for a pure retry).
    pub created: bool,
}

fn by_operation(connection: &Connection, operation: &str) -> Result<Option<(String, String)>> {
    Ok(connection
        .query_row(
            "SELECT explore_item_id, id FROM explore_conversions WHERE operation_id = ?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn result(
    connection: &Connection,
    item_id: &str,
    conversion_id: &str,
    created: bool,
) -> Result<ConversionResult> {
    let item = require(connection, item_id)?;
    let conversion = item
        .conversions
        .iter()
        .find(|conversion| conversion.id == conversion_id)
        .cloned()
        .ok_or(AppError::new(ErrorCode::Unexpected))?;
    Ok(ConversionResult {
        item,
        conversion,
        created,
    })
}

/// The stored conversion for a retried operation, if any.
fn retried(connection: &Connection, request: &ConvertExplore) -> Result<Option<ConversionResult>> {
    match by_operation(connection, &request.operation_id)? {
        Some((item, _)) if item != request.id => Err(AppError::validation("operationId")),
        Some((item, conversion)) => result(connection, &item, &conversion, false).map(Some),
        None => Ok(None),
    }
}

fn convertible(connection: &Connection, id: &str) -> Result<ExploreItem> {
    let item = require(connection, id)?;
    if item.archived_at.is_some() {
        // Restore before pursuing an archived item.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(item)
}

/// The item's description followed by its link, bounded.
fn body(item: &ExploreItem, max: usize) -> String {
    let mut text = item.description.trim().to_owned();
    if let Some(url) = &item.url {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(url);
    }
    truncate(&text, max)
}

fn record(
    transaction: &Transaction<'_>,
    request: &ConvertExplore,
    target: TargetType,
    task_id: Option<&str>,
    project_id: Option<&str>,
    now_ms: i64,
) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    transaction.execute(
        "INSERT INTO explore_conversions (id, explore_item_id, target_type, task_id, project_id,
             operation_id, converted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            request.id,
            target.as_str(),
            task_id,
            project_id,
            request.operation_id,
            now_ms
        ],
    )?;
    activity::record(
        transaction,
        Activity {
            kind: ActivityKind::ExploreConverted,
            entity_id: uuid(&request.id, "id")?,
            area_id: None,
            occurred_at_ms: now_ms,
            operation_id: Some(uuid(&request.operation_id, "operationId")?),
        },
    )?;
    Ok(id)
}

pub fn convert(
    connection: &mut Connection,
    request: ConvertExplore,
    now_ms: i64,
) -> Result<ConversionResult> {
    uuid(&request.id, "id")?;
    uuid(&request.operation_id, "operationId")?;
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    match request.target.clone() {
        ConvertTarget::Task { task_id, list_id } => {
            uuid(&task_id, "taskId")?;
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(done) = retried(&transaction, &request)? {
                return Ok(done);
            }
            let item = convertible(&transaction, &request.id)?;
            let (task, _) = tasks::insert_detailed(
                &transaction,
                CreateTask {
                    id: task_id,
                    title: item.title.clone(),
                    list_id,
                    notes: body(&item, MAX_TASK_NOTES),
                    estimate_minutes: item
                        .estimated_minutes
                        .filter(|minutes| *minutes <= tasks::MAX_ESTIMATE_MINUTES),
                    tags: item.tags.iter().map(|tag| tag.name.clone()).collect(),
                    // Explore never sets a deadline or a plan date.
                    due_date: None,
                    planned_date: None,
                    ..CreateTask::default()
                },
                now_ms,
            )?;
            let conversion = record(
                &transaction,
                &request,
                TargetType::Task,
                Some(&task.id),
                None,
                now_ms,
            )?;
            let done = result(&transaction, &request.id, &conversion, true)?;
            transaction.commit()?;
            Ok(done)
        }
        ConvertTarget::Project {
            project_id,
            board_id,
            status,
        } => {
            uuid(&project_id, "projectId")?;
            uuid(&board_id, "boardId")?;
            if let Some(done) = retried(connection, &request)? {
                return Ok(done);
            }
            let item = convertible(connection, &request.id)?;
            // `projects::create` owns its transaction (project and root board
            // together). It is idempotent by client id, so if recording the
            // link below fails, a retry with the same ids completes it.
            projects::create(
                connection,
                NewProject {
                    id: project_id.clone(),
                    board_id,
                    name: item.title.clone(),
                    description: body(&item, MAX_PROJECT_DESCRIPTION),
                    status,
                    area_id: None,
                    progress_mode: Default::default(),
                },
                now_ms,
            )?;
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(done) = retried(&transaction, &request)? {
                return Ok(done);
            }
            require(&transaction, &request.id)?;
            let conversion = record(
                &transaction,
                &request,
                TargetType::Project,
                None,
                Some(&project_id),
                now_ms,
            )?;
            let done = result(&transaction, &request.id, &conversion, true)?;
            transaction.commit()?;
            Ok(done)
        }
    }
}

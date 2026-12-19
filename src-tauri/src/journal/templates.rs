//! Custom journal templates: a name, a default entry type and a Markdown
//! body the editor starts from. Private: never indexed or summarized.

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::EntryType;
use crate::{capture::bump_guard, tasks::uuid, AppError, ErrorCode, Result};

pub const MAX_NAME_CHARS: usize = 80;
pub const MAX_TEMPLATE_BODY_CHARS: usize = 20_000;
pub const MAX_TEMPLATES: i64 = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub id: String,
    pub name: String,
    pub entry_type: EntryType,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub entry_type: EntryType,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateEdit {
    pub id: String,
    pub expected_revision: i64,
    pub name: String,
    pub entry_type: EntryType,
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateDelete {
    pub id: String,
    pub expected_revision: i64,
    pub confirmed: bool,
}

fn name(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::validation("name"));
    }
    Ok(trimmed.to_owned())
}

fn body(value: &str) -> Result<()> {
    if value.chars().count() > MAX_TEMPLATE_BODY_CHARS {
        return Err(AppError::validation("body"));
    }
    Ok(())
}

const SELECT: &str =
    "SELECT id, name, entry_type, body, created_at, updated_at, revision FROM journal_templates";

fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Template> {
    Ok(Template {
        id: row.get(0)?,
        name: row.get(1)?,
        entry_type: EntryType::parse(&row.get::<_, String>(2)?)?,
        body: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        revision: row.get(6)?,
    })
}

fn get(connection: &Connection, id: &str) -> Result<Option<Template>> {
    Ok(connection
        .query_row(&format!("{SELECT} WHERE id = ?1"), [id], from_row)
        .optional()?)
}

fn require(connection: &Connection, id: &str) -> Result<Template> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Every template, by name.
pub fn list_templates(connection: &Connection) -> Result<Vec<Template>> {
    let mut statement =
        connection.prepare(&format!("{SELECT} ORDER BY name COLLATE NOCASE, id"))?;
    let templates = statement
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(templates)
}

/// Returns `(template, created)`; a retried create returns the original.
pub fn create_template(
    connection: &mut Connection,
    new: NewTemplate,
    now_ms: i64,
) -> Result<(Template, bool)> {
    uuid(&new.id, "id")?;
    let name = name(&new.name)?;
    body(&new.body)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = get(&transaction, &new.id)? {
        return if existing.name == name {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    let count: i64 =
        transaction.query_row("SELECT count(*) FROM journal_templates", [], |row| {
            row.get(0)
        })?;
    if count >= MAX_TEMPLATES {
        return Err(AppError::validation("templates"));
    }
    transaction.execute(
        "INSERT INTO journal_templates (id, name, entry_type, body, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![new.id, name, new.entry_type.as_str(), new.body, now_ms],
    )?;
    let template = require(&transaction, &new.id)?;
    transaction.commit()?;
    Ok((template, true))
}

pub fn edit_template(
    connection: &mut Connection,
    edit: TemplateEdit,
    now_ms: i64,
) -> Result<(Template, bool)> {
    uuid(&edit.id, "id")?;
    let name = name(&edit.name)?;
    body(&edit.body)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let template = require(&transaction, &edit.id)?;
    if template.revision != edit.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    bump_guard(template.revision)?;
    if template.name == name && template.entry_type == edit.entry_type && template.body == edit.body
    {
        return Ok((template, false));
    }
    transaction.execute(
        "UPDATE journal_templates SET name = ?2, entry_type = ?3, body = ?4, updated_at = ?5,
             revision = revision + 1
         WHERE id = ?1",
        params![edit.id, name, edit.entry_type.as_str(), edit.body, now_ms],
    )?;
    let template = require(&transaction, &edit.id)?;
    transaction.commit()?;
    Ok((template, true))
}

/// Deleting a template never changes entries written from it.
pub fn delete_template(connection: &mut Connection, request: TemplateDelete) -> Result<bool> {
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    uuid(&request.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let template = require(&transaction, &request.id)?;
    if template.revision != request.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    transaction.execute("DELETE FROM journal_templates WHERE id = ?1", [&request.id])?;
    transaction.commit()?;
    Ok(true)
}

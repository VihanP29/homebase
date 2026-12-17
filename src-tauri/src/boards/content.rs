//! Bounded JSON content of board placements. Each kind has one typed shape
//! (unknown fields refused); the stored form is the re-serialized value, so
//! what SQLite keeps is always canonical and under the 64 KiB column bound.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use super::ItemKind;
use crate::{tasks, AppError, Result};

pub const MAX_CONTENT_BYTES: usize = 65_536;
pub const MAX_CODE_CHARS: usize = 20_000;
pub const MAX_TABLE_COLUMNS: usize = 20;
pub const MAX_TABLE_ROWS: usize = 200;
pub const MAX_DECISIONS: usize = 100;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reference {
    /// The placement's own caption (e.g. under an image). Never the entity's text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    caption: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Titled {
    title: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LabelStyle {
    Heading,
    Text,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Label {
    text: String,
    style: LabelStyle,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Code {
    title: String,
    language: String,
    code: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Table {
    title: String,
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ShapeForm {
    Rectangle,
    Rounded,
    Ellipse,
    Diamond,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tone {
    Neutral,
    Green,
    Violet,
    Peach,
    Blue,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Shape {
    text: String,
    shape: ShapeForm,
    tone: Tone,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DecisionStatus {
    Proposed,
    Accepted,
    Superseded,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Decision {
    id: String,
    title: String,
    #[serde(default)]
    detail: String,
    status: DecisionStatus,
    #[serde(default)]
    date: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DecisionLog {
    title: String,
    entries: Vec<Decision>,
}

fn bounded(value: &str, max: usize) -> Result<()> {
    if value.chars().count() > max {
        Err(AppError::validation("content"))
    } else {
        Ok(())
    }
}

fn required(value: &str, max: usize) -> Result<()> {
    if value.trim().is_empty() {
        return Err(AppError::validation("content"));
    }
    bounded(value, max)
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| AppError::validation("content"))
}

fn encode<T: Serialize>(value: &T) -> Result<String> {
    let text = serde_json::to_string(value)?;
    if text.len() > MAX_CONTENT_BYTES {
        return Err(AppError::validation("content"));
    }
    Ok(text)
}

/// Validates content for `kind` and returns its canonical JSON text. Absent
/// content is `{}` for reference kinds and refused for content kinds.
pub fn validate(kind: ItemKind, value: Option<Value>) -> Result<String> {
    if kind.entity_type().is_some() {
        let reference: Reference =
            decode(value.unwrap_or_else(|| Value::Object(Default::default())))?;
        bounded(&reference.caption, 500)?;
        return encode(&reference);
    }
    let value = value.ok_or(AppError::validation("content"))?;
    match kind {
        ItemKind::Group | ItemKind::Column => {
            let titled: Titled = decode(value)?;
            required(&titled.title, 200)?;
            encode(&titled)
        }
        ItemKind::Label => {
            let label: Label = decode(value)?;
            required(&label.text, 2_000)?;
            encode(&label)
        }
        ItemKind::Code => {
            let code: Code = decode(value)?;
            bounded(&code.title, 200)?;
            bounded(&code.language, 40)?;
            bounded(&code.code, MAX_CODE_CHARS)?;
            encode(&code)
        }
        ItemKind::Table => {
            let table: Table = decode(value)?;
            bounded(&table.title, 200)?;
            if table.columns.is_empty()
                || table.columns.len() > MAX_TABLE_COLUMNS
                || table.rows.len() > MAX_TABLE_ROWS
            {
                return Err(AppError::validation("content"));
            }
            for column in &table.columns {
                bounded(column, 100)?;
            }
            for row in &table.rows {
                if row.len() != table.columns.len() {
                    return Err(AppError::validation("content"));
                }
                for cell in row {
                    bounded(cell, 500)?;
                }
            }
            encode(&table)
        }
        ItemKind::Shape => {
            let shape: Shape = decode(value)?;
            bounded(&shape.text, 200)?;
            encode(&shape)
        }
        ItemKind::DecisionLog => {
            let mut log: DecisionLog = decode(value)?;
            required(&log.title, 200)?;
            if log.entries.len() > MAX_DECISIONS {
                return Err(AppError::validation("content"));
            }
            let mut ids = std::collections::HashSet::new();
            for entry in &mut log.entries {
                tasks::uuid(&entry.id, "content")?;
                if !ids.insert(entry.id.clone()) {
                    return Err(AppError::validation("content"));
                }
                required(&entry.title, 200)?;
                bounded(&entry.detail, 2_000)?;
                entry.date = tasks::local_date(entry.date.take(), "content")?;
            }
            encode(&log)
        }
        // Reference kinds returned above.
        _ => Err(AppError::validation("content")),
    }
}

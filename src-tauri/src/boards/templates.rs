//! Starter templates (DESIGN_SYSTEM §8): they create placements, containers
//! and sub-boards only, never demo tasks or other entities. A run is keyed by
//! a client operation id so a retry does not apply a template twice.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{content, items::ItemKind, require_active, uuid, Changes};
use crate::{
    workspace::{self, BoardKind, NewBoard},
    AppError, Result,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Template {
    Blank,
    SoftwareProject,
    Architecture,
}

impl Template {
    fn as_str(self) -> &'static str {
        match self {
            Self::Blank => "blank",
            Self::SoftwareProject => "software_project",
            Self::Architecture => "architecture",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateApply {
    pub board_id: String,
    pub template: Template,
    pub operation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateResult {
    /// False for a retried operation.
    pub applied: bool,
}

pub fn apply_template(
    connection: &mut Connection,
    request: TemplateApply,
    now_ms: i64,
) -> Result<(TemplateResult, Changes)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let applied = apply_in(
        &transaction,
        &request.board_id,
        request.template,
        &request.operation_id,
        now_ms,
    )?;
    transaction.commit()?;
    Ok((
        TemplateResult { applied },
        if applied {
            Changes::BOARDS
        } else {
            Changes::NONE
        },
    ))
}

/// Lays template cards out to the right of what the board already holds.
struct Layout<'a> {
    transaction: &'a Transaction<'a>,
    board_id: &'a str,
    origin_x: i64,
    z: i64,
    now_ms: i64,
}

impl Layout<'_> {
    fn content(
        &mut self,
        kind: ItemKind,
        value: Value,
        (x, y, width, height): (i64, i64, i64, i64),
        parent: Option<&str>,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let content = content::validate(kind, Some(value))?;
        self.z += 1;
        self.transaction.execute(
            "INSERT INTO board_items (id, board_id, kind, parent_item_id, content, x, y, width, height, z, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            params![
                id,
                self.board_id,
                kind.as_str(),
                parent,
                content,
                self.origin_x + x,
                y,
                width,
                height,
                self.z,
                self.now_ms
            ],
        )?;
        Ok(id)
    }

    fn sub_board(
        &mut self,
        title: &str,
        (x, y): (i64, i64),
        parent: Option<&str>,
    ) -> Result<String> {
        let board = Uuid::new_v4().to_string();
        workspace::insert_board(
            self.transaction,
            &NewBoard {
                id: board.clone(),
                title: title.into(),
                parent_board_id: Some(self.board_id.to_owned()),
                kind: BoardKind::Space,
            },
            self.now_ms,
        )?;
        self.z += 1;
        self.transaction.execute(
            "INSERT INTO board_items (id, board_id, kind, child_board_id, parent_item_id, x, y, width, height, z, created_at, updated_at)
             VALUES (?1, ?2, 'board', ?3, ?4, ?5, ?6, 264, 64, ?7, ?8, ?8)",
            params![
                Uuid::new_v4().to_string(),
                self.board_id,
                board,
                parent,
                self.origin_x + x,
                y,
                self.z,
                self.now_ms
            ],
        )?;
        Ok(board)
    }

    fn connect(&self, from: &str, to: &str) -> Result<()> {
        self.transaction.execute(
            "INSERT INTO board_connectors (id, board_id, from_item_id, to_item_id, style, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'arrow', ?5, ?5)",
            params![
                Uuid::new_v4().to_string(),
                self.board_id,
                from,
                to,
                self.now_ms
            ],
        )?;
        Ok(())
    }
}

fn shape(text: &str, form: &str, tone: &str) -> Value {
    json!({ "text": text, "shape": form, "tone": tone })
}

fn architecture(layout: &mut Layout<'_>) -> Result<()> {
    let group = layout.content(
        ItemKind::Group,
        json!({ "title": "System architecture" }),
        (0, 0, 400, 520),
        None,
    )?;
    let client = layout.content(
        ItemKind::Shape,
        shape("Client", "rounded", "green"),
        (40, 64, 320, 56),
        Some(&group),
    )?;
    let api = layout.content(
        ItemKind::Shape,
        shape("API", "rectangle", "violet"),
        (40, 168, 320, 56),
        Some(&group),
    )?;
    let worker = layout.content(
        ItemKind::Shape,
        shape("Worker", "rounded", "peach"),
        (40, 272, 144, 56),
        Some(&group),
    )?;
    let database = layout.content(
        ItemKind::Shape,
        shape("Database", "rectangle", "blue"),
        (216, 272, 144, 56),
        Some(&group),
    )?;
    layout.content(
        ItemKind::Label,
        json!({ "text": "Describe how the parts talk to each other.", "style": "text" }),
        (40, 376, 320, 96),
        Some(&group),
    )?;
    layout.connect(&client, &api)?;
    layout.connect(&api, &worker)?;
    layout.connect(&api, &database)?;
    Ok(())
}

fn software_project(layout: &mut Layout<'_>) -> Result<()> {
    layout.content(
        ItemKind::Label,
        json!({ "text": "Overview", "style": "heading" }),
        (0, 0, 400, 56),
        None,
    )?;
    layout.content(
        ItemKind::Label,
        json!({ "text": "What this project is for, and what done looks like.", "style": "text" }),
        (0, 72, 400, 112),
        None,
    )?;
    for (index, title) in ["To do", "Doing", "Done"].into_iter().enumerate() {
        layout.content(
            ItemKind::Column,
            json!({ "title": title }),
            (432 + index as i64 * 304, 0, 288, 400),
            None,
        )?;
    }
    layout.content(
        ItemKind::DecisionLog,
        json!({ "title": "Decision log", "entries": [] }),
        (0, 208, 400, 272),
        None,
    )?;
    let nested = layout.content(
        ItemKind::Group,
        json!({ "title": "Nested boards" }),
        (432, 432, 592, 192),
        None,
    )?;
    let architecture_board = layout.sub_board("System architecture", (448, 480), Some(&nested))?;
    layout.sub_board("Testing", (744, 480), Some(&nested))?;
    layout.sub_board("Technical research", (448, 552), Some(&nested))?;
    layout.sub_board("Future features", (744, 552), Some(&nested))?;
    let mut inner = Layout {
        transaction: layout.transaction,
        board_id: &architecture_board,
        origin_x: 0,
        z: 0,
        now_ms: layout.now_ms,
    };
    architecture(&mut inner)
}

/// Applies a template inside the caller's transaction. Returns `false` when
/// this operation already ran on this board.
pub(crate) fn apply_in(
    transaction: &Transaction<'_>,
    board_id: &str,
    template: Template,
    operation_id: &str,
    now_ms: i64,
) -> Result<bool> {
    uuid(board_id, "boardId")?;
    uuid(operation_id, "operationId")?;
    require_active(transaction, board_id)?;
    let previous: Option<(String, String)> = transaction
        .query_row(
            "SELECT board_id, template FROM board_template_runs WHERE operation_id = ?1",
            [operation_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((board, applied)) = previous {
        return if board == board_id && applied == template.as_str() {
            Ok(false)
        } else {
            Err(AppError::validation("operationId"))
        };
    }
    let (right, z): (Option<i64>, i64) = transaction.query_row(
        "SELECT max(x + width), coalesce(max(z), 0) FROM board_items WHERE board_id = ?1",
        [board_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut layout = Layout {
        transaction,
        board_id,
        origin_x: right.map_or(0, |right| right + 96),
        z,
        now_ms,
    };
    match template {
        Template::Blank => {}
        Template::SoftwareProject => software_project(&mut layout)?,
        Template::Architecture => architecture(&mut layout)?,
    }
    transaction.execute(
        "INSERT INTO board_template_runs (operation_id, board_id, template, applied_at) VALUES (?1, ?2, ?3, ?4)",
        params![operation_id, board_id, template.as_str(), now_ms],
    )?;
    Ok(true)
}

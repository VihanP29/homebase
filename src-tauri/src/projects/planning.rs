//! Project planning details: objectives and success criteria, roadmap phases
//! and the decision log. Each write checks the item's revision, requires an
//! unarchived project and records project work.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::{check_revision, long_text, text, touch, uuid, writable_project};
use crate::{
    activity::{self, Activity, ActivityKind},
    tasks, AppError, ErrorCode, Result,
};

/// Bounds per project, so one project can't grow without limit.
pub const MAX_OBJECTIVES: i64 = 100;
pub const MAX_PHASES: i64 = 50;
pub const MAX_DECISIONS: i64 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveKind {
    Objective,
    Criterion,
}

impl ObjectiveKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Objective => "objective",
            Self::Criterion => "criterion",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "objective" => Ok(Self::Objective),
            "criterion" => Ok(Self::Criterion),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseStatus {
    #[default]
    Planned,
    Active,
    Done,
}

impl PhaseStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Active => "active",
            Self::Done => "done",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "planned" => Ok(Self::Planned),
            "active" => Ok(Self::Active),
            "done" => Ok(Self::Done),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    Proposed,
    #[default]
    Accepted,
    Superseded,
}

impl DecisionStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Superseded => "superseded",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "proposed" => Ok(Self::Proposed),
            "accepted" => Ok(Self::Accepted),
            "superseded" => Ok(Self::Superseded),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    pub id: String,
    pub project_id: String,
    pub kind: ObjectiveKind,
    pub text: String,
    pub met_at: Option<i64>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phase {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub notes: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub status: PhaseStatus,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub context: String,
    pub decision: String,
    pub status: DecisionStatus,
    pub decided_on: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewObjective {
    pub id: String,
    pub project_id: String,
    pub kind: ObjectiveKind,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectiveEdit {
    pub id: String,
    pub expected_revision: i64,
    pub text: String,
    pub met: bool,
}

/// Deleting an objective or phase the user explicitly removes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemDelete {
    pub id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPhase {
    pub id: String,
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub status: PhaseStatus,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhaseEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub notes: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub status: PhaseStatus,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewDecision {
    pub id: String,
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub decision: String,
    #[serde(default)]
    pub status: DecisionStatus,
    #[serde(default)]
    pub decided_on: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecisionEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub context: String,
    pub decision: String,
    pub status: DecisionStatus,
    pub decided_on: Option<String>,
}

// ---- Reads ----

const OBJECTIVE_COLUMNS: &str =
    "id, project_id, kind, text, met_at, sort_order, created_at, updated_at, revision";

fn objective_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Objective> {
    Ok(Objective {
        id: row.get(0)?,
        project_id: row.get(1)?,
        kind: ObjectiveKind::parse(&row.get::<_, String>(2)?)?,
        text: row.get(3)?,
        met_at: row.get(4)?,
        sort_order: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        revision: row.get(8)?,
    })
}

pub(super) fn objectives(connection: &Connection, project: &str) -> Result<Vec<Objective>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {OBJECTIVE_COLUMNS} FROM project_objectives WHERE project_id = ?1
         ORDER BY kind, sort_order, created_at, id"
    ))?;
    let rows = statement.query_map([project], objective_from_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn objective(connection: &Connection, id: &str) -> Result<Option<Objective>> {
    Ok(connection
        .query_row(
            &format!("SELECT {OBJECTIVE_COLUMNS} FROM project_objectives WHERE id = ?1"),
            [id],
            objective_from_row,
        )
        .optional()?)
}

const PHASE_COLUMNS: &str =
    "id, project_id, title, notes, start_date, end_date, status, sort_order,
    created_at, updated_at, revision";

fn phase_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Phase> {
    Ok(Phase {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        notes: row.get(3)?,
        start_date: row.get(4)?,
        end_date: row.get(5)?,
        status: PhaseStatus::parse(&row.get::<_, String>(6)?)?,
        sort_order: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        revision: row.get(10)?,
    })
}

/// Phases in roadmap order: by start date (undated last), then creation.
pub(super) fn phases(connection: &Connection, project: &str) -> Result<Vec<Phase>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {PHASE_COLUMNS} FROM project_phases WHERE project_id = ?1
         ORDER BY start_date IS NULL, start_date, sort_order, created_at, id"
    ))?;
    let rows = statement.query_map([project], phase_from_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn phase(connection: &Connection, id: &str) -> Result<Option<Phase>> {
    Ok(connection
        .query_row(
            &format!("SELECT {PHASE_COLUMNS} FROM project_phases WHERE id = ?1"),
            [id],
            phase_from_row,
        )
        .optional()?)
}

const DECISION_COLUMNS: &str =
    "id, project_id, title, context, decision, status, decided_on, created_at, updated_at, revision";

fn decision_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Decision> {
    Ok(Decision {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        context: row.get(3)?,
        decision: row.get(4)?,
        status: DecisionStatus::parse(&row.get::<_, String>(5)?)?,
        decided_on: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        revision: row.get(9)?,
    })
}

/// Decision history, newest first.
pub(super) fn decisions(connection: &Connection, project: &str) -> Result<Vec<Decision>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {DECISION_COLUMNS} FROM project_decisions WHERE project_id = ?1
         ORDER BY created_at DESC, id"
    ))?;
    let rows = statement.query_map([project], decision_from_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn decision(connection: &Connection, id: &str) -> Result<Option<Decision>> {
    Ok(connection
        .query_row(
            &format!("SELECT {DECISION_COLUMNS} FROM project_decisions WHERE id = ?1"),
            [id],
            decision_from_row,
        )
        .optional()?)
}

// ---- Shared write helpers ----

fn count(transaction: &Transaction<'_>, table: &str, project: &str) -> Result<i64> {
    Ok(transaction.query_row(
        &format!("SELECT count(*) FROM {table} WHERE project_id = ?1"),
        [project],
        |row| row.get(0),
    )?)
}

fn next_order(transaction: &Transaction<'_>, table: &str, project: &str) -> Result<i64> {
    Ok(transaction.query_row(
        &format!("SELECT coalesce(max(sort_order), 0) + 1 FROM {table} WHERE project_id = ?1"),
        [project],
        |row| row.get(0),
    )?)
}

fn dates(start: Option<String>, end: Option<String>) -> Result<(Option<String>, Option<String>)> {
    let start = tasks::local_date(start, "startDate")?;
    let end = tasks::local_date(end, "endDate")?;
    if let (Some(start), Some(end)) = (&start, &end) {
        if end < start {
            return Err(AppError::validation("endDate"));
        }
    }
    Ok((start, end))
}

/// The item's project must still accept work (not archived).
fn require_open(transaction: &Transaction<'_>, project: &str) -> Result<()> {
    writable_project(transaction, project, "projectId").map(|_| ())
}

// ---- Objectives ----

pub fn create_objective(
    connection: &mut Connection,
    new: NewObjective,
    now_ms: i64,
) -> Result<(Objective, bool)> {
    uuid(&new.id, "id")?;
    let body = text(&new.text, 500, "text")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = objective(&transaction, &new.id)? {
        return if existing.project_id == new.project_id
            && existing.kind == new.kind
            && existing.text == body
        {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    writable_project(&transaction, &new.project_id, "projectId")?;
    if count(&transaction, "project_objectives", &new.project_id)? >= MAX_OBJECTIVES {
        return Err(AppError::validation("projectId"));
    }
    let order = next_order(&transaction, "project_objectives", &new.project_id)?;
    transaction.execute(
        "INSERT INTO project_objectives (id, project_id, kind, text, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![new.id, new.project_id, new.kind.as_str(), body, order, now_ms],
    )?;
    touch(&transaction, &new.project_id, now_ms)?;
    let created = objective(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_objective(
    connection: &mut Connection,
    edit: ObjectiveEdit,
    now_ms: i64,
) -> Result<(Objective, bool)> {
    uuid(&edit.id, "id")?;
    let body = text(&edit.text, 500, "text")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = objective(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    check_revision(current.revision, edit.expected_revision)?;
    require_open(&transaction, &current.project_id)?;
    if current.text == body && current.met_at.is_some() == edit.met {
        return Ok((current, false));
    }
    let met_at = if edit.met {
        Some(current.met_at.unwrap_or(now_ms))
    } else {
        None
    };
    transaction.execute(
        "UPDATE project_objectives SET text = ?2, met_at = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = ?1",
        params![edit.id, body, met_at, now_ms],
    )?;
    touch(&transaction, &current.project_id, now_ms)?;
    let updated = objective(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((updated, true))
}

pub fn delete_objective(
    connection: &mut Connection,
    delete: ItemDelete,
    now_ms: i64,
) -> Result<()> {
    uuid(&delete.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = objective(&transaction, &delete.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    check_revision(current.revision, delete.expected_revision)?;
    require_open(&transaction, &current.project_id)?;
    transaction.execute("DELETE FROM project_objectives WHERE id = ?1", [&delete.id])?;
    touch(&transaction, &current.project_id, now_ms)?;
    transaction.commit()?;
    Ok(())
}

// ---- Phases ----

pub fn create_phase(
    connection: &mut Connection,
    new: NewPhase,
    now_ms: i64,
) -> Result<(Phase, bool)> {
    uuid(&new.id, "id")?;
    let title = text(&new.title, 200, "title")?;
    let notes = long_text(new.notes, 4000, "notes")?;
    let (start, end) = dates(new.start_date, new.end_date)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = phase(&transaction, &new.id)? {
        return if existing.project_id == new.project_id && existing.title == title {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    writable_project(&transaction, &new.project_id, "projectId")?;
    if count(&transaction, "project_phases", &new.project_id)? >= MAX_PHASES {
        return Err(AppError::validation("projectId"));
    }
    let order = next_order(&transaction, "project_phases", &new.project_id)?;
    transaction.execute(
        "INSERT INTO project_phases (id, project_id, title, notes, start_date, end_date, status,
             sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            new.id,
            new.project_id,
            title,
            notes,
            start,
            end,
            new.status.as_str(),
            order,
            now_ms
        ],
    )?;
    touch(&transaction, &new.project_id, now_ms)?;
    let created = phase(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((created, true))
}

pub fn edit_phase(
    connection: &mut Connection,
    edit: PhaseEdit,
    now_ms: i64,
) -> Result<(Phase, bool)> {
    uuid(&edit.id, "id")?;
    let title = text(&edit.title, 200, "title")?;
    let notes = long_text(edit.notes, 4000, "notes")?;
    let (start, end) = dates(edit.start_date, edit.end_date)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = phase(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    check_revision(current.revision, edit.expected_revision)?;
    require_open(&transaction, &current.project_id)?;
    if current.title == title
        && current.notes == notes
        && current.start_date == start
        && current.end_date == end
        && current.status == edit.status
    {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE project_phases SET title = ?2, notes = ?3, start_date = ?4, end_date = ?5,
             status = ?6, updated_at = ?7, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            title,
            notes,
            start,
            end,
            edit.status.as_str(),
            now_ms
        ],
    )?;
    touch(&transaction, &current.project_id, now_ms)?;
    let updated = phase(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((updated, true))
}

pub fn delete_phase(connection: &mut Connection, delete: ItemDelete, now_ms: i64) -> Result<()> {
    uuid(&delete.id, "id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = phase(&transaction, &delete.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    check_revision(current.revision, delete.expected_revision)?;
    require_open(&transaction, &current.project_id)?;
    transaction.execute("DELETE FROM project_phases WHERE id = ?1", [&delete.id])?;
    touch(&transaction, &current.project_id, now_ms)?;
    transaction.commit()?;
    Ok(())
}

// ---- Decisions ----

fn decided_on(value: Option<String>) -> Result<Option<String>> {
    tasks::local_date(value, "decidedOn")
}

pub fn create_decision(
    connection: &mut Connection,
    new: NewDecision,
    now_ms: i64,
) -> Result<(Decision, bool)> {
    let id = uuid(&new.id, "id")?;
    let title = text(&new.title, 200, "title")?;
    let context = long_text(new.context, 10_000, "context")?;
    let body = long_text(new.decision, 10_000, "decision")?;
    let date = decided_on(new.decided_on)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(existing) = decision(&transaction, &new.id)? {
        return if existing.project_id == new.project_id && existing.title == title {
            Ok((existing, false))
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    writable_project(&transaction, &new.project_id, "projectId")?;
    if count(&transaction, "project_decisions", &new.project_id)? >= MAX_DECISIONS {
        return Err(AppError::validation("projectId"));
    }
    transaction.execute(
        "INSERT INTO project_decisions (id, project_id, title, context, decision, status, decided_on,
             created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            new.id,
            new.project_id,
            title,
            context,
            body,
            new.status.as_str(),
            date,
            now_ms
        ],
    )?;
    touch(&transaction, &new.project_id, now_ms)?;
    activity::record(
        &transaction,
        Activity {
            kind: ActivityKind::ProjectDecisionRecorded,
            entity_id: id,
            area_id: None,
            occurred_at_ms: now_ms,
            // One "recorded" event per decision, even across retries.
            operation_id: Some(id),
        },
    )?;
    let created = decision(&transaction, &new.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((created, true))
}

/// Edits a decision. Decisions are never deleted; mark one superseded.
pub fn edit_decision(
    connection: &mut Connection,
    edit: DecisionEdit,
    now_ms: i64,
) -> Result<(Decision, bool)> {
    uuid(&edit.id, "id")?;
    let title = text(&edit.title, 200, "title")?;
    let context = long_text(edit.context, 10_000, "context")?;
    let body = long_text(edit.decision, 10_000, "decision")?;
    let date = decided_on(edit.decided_on)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = decision(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    check_revision(current.revision, edit.expected_revision)?;
    require_open(&transaction, &current.project_id)?;
    if current.title == title
        && current.context == context
        && current.decision == body
        && current.status == edit.status
        && current.decided_on == date
    {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE project_decisions SET title = ?2, context = ?3, decision = ?4, status = ?5,
             decided_on = ?6, updated_at = ?7, revision = revision + 1
         WHERE id = ?1",
        params![
            edit.id,
            title,
            context,
            body,
            edit.status.as_str(),
            date,
            now_ms
        ],
    )?;
    touch(&transaction, &current.project_id, now_ms)?;
    let updated = decision(&transaction, &edit.id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((updated, true))
}

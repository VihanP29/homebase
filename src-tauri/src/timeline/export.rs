//! Historical export of a date range as JSON or CSV text. Private titles are
//! always redacted (the generic title the timeline shows) and private notes
//! are never included. The UI asks for confirmation; `confirmed` must be true.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{
    query::{collect, TargetState, TimelineItem, TimelineQuery},
    Group,
};
use crate::{AppError, Result};

/// The most rows one export may hold.
pub const MAX_EXPORT_ITEMS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Json,
    Csv,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportRequest {
    pub from: String,
    pub to: String,
    pub time_zone: String,
    pub format: ExportFormat,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub include_hidden: bool,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub text: String,
    pub format: ExportFormat,
    pub count: usize,
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    date: String,
    time: Option<String>,
    kind: String,
    event_type: String,
    group: Group,
    title: String,
    project: Option<String>,
    topic: Option<String>,
    area: Option<String>,
    status: TargetState,
    private: bool,
    hidden: bool,
    entity_type: Option<String>,
    entity_id: Option<String>,
    /// Standard manual entries only.
    note: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Document<'a> {
    format: &'static str,
    from: &'a str,
    to: &'a str,
    time_zone: &'a str,
    exported_at: i64,
    items: &'a [Row],
}

fn row(item: TimelineItem) -> Row {
    let note = match (&item.entry, item.private) {
        (Some(entry), false) if !entry.note.is_empty() => Some(entry.note.clone()),
        _ => None,
    };
    Row {
        date: item.local_date,
        time: item.local_time,
        kind: item.label,
        event_type: item.event_type,
        group: item.group,
        title: item.title,
        project: item.project.map(|r| r.name),
        topic: item.topic.map(|r| r.name),
        area: item.area.map(|r| r.name),
        status: item.state,
        private: item.private,
        hidden: item.hidden_at.is_some(),
        entity_type: item.entity_type,
        entity_id: item.entity_id,
        note,
    }
}

/// A CSV field: quoted when needed, and a leading formula character is
/// neutralised so spreadsheets do not evaluate exported text.
fn field(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

fn csv(rows: &[Row]) -> String {
    let mut text = String::from(
        "date,time,kind,event_type,group,title,project,topic,area,status,private,hidden,entity_type,entity_id,note\r\n",
    );
    for row in rows {
        let status = match row.status {
            TargetState::Live => "live",
            TargetState::Archived => "archived",
            TargetState::Deleted => "deleted",
        };
        let cells = [
            row.date.as_str(),
            row.time.as_deref().unwrap_or(""),
            row.kind.as_str(),
            row.event_type.as_str(),
            row.group.as_str(),
            row.title.as_str(),
            row.project.as_deref().unwrap_or(""),
            row.topic.as_deref().unwrap_or(""),
            row.area.as_deref().unwrap_or(""),
            status,
            if row.private { "yes" } else { "no" },
            if row.hidden { "yes" } else { "no" },
            row.entity_type.as_deref().unwrap_or(""),
            row.entity_id.as_deref().unwrap_or(""),
            row.note.as_deref().unwrap_or(""),
        ];
        text.push_str(&cells.map(field).join(","));
        text.push_str("\r\n");
    }
    text
}

pub fn export(
    connection: &Connection,
    request: &ExportRequest,
    now_ms: i64,
) -> Result<ExportResult> {
    if !request.confirmed {
        return Err(AppError::validation("confirmed"));
    }
    let query = TimelineQuery {
        from: request.from.clone(),
        to: request.to.clone(),
        time_zone: request.time_zone.clone(),
        groups: request.groups.clone(),
        project_id: None,
        topic_id: None,
        area_id: None,
        search: None,
        include_hidden: request.include_hidden,
        redact: true,
    };
    let (view, items) = collect(connection, &query, MAX_EXPORT_ITEMS)?;
    if view.truncated {
        return Err(AppError::validation("to"));
    }
    // Oldest first reads naturally in a file.
    let rows: Vec<Row> = items.into_iter().rev().map(row).collect();
    let text = match request.format {
        ExportFormat::Json => serde_json::to_string_pretty(&Document {
            format: "homebase.timeline.v1",
            from: &view.from,
            to: &view.to,
            time_zone: &request.time_zone,
            exported_at: now_ms,
            items: &rows,
        })?,
        ExportFormat::Csv => csv(&rows),
    };
    let extension = match request.format {
        ExportFormat::Json => "json",
        ExportFormat::Csv => "csv",
    };
    Ok(ExportResult {
        text,
        format: request.format,
        count: rows.len(),
        file_name: format!("homebase-timeline-{}-to-{}.{extension}", view.from, view.to),
    })
}

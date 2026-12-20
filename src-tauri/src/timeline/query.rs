//! Timeline reads: a local-date range grouped by day, kind, project, topic
//! and area filters, search over resolved titles, and a daily-count heatmap.
//!
//! Titles are resolved at read time by plain read-only SQL on each module's
//! table. A missing target degrades to "Deleted item"; an archived one keeps
//! its title and reports `archived`. Private entities never show user text.

use std::collections::{BTreeMap, HashMap};

use jiff::{civil::Date, tz::TimeZone};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use super::{
    entries, group_of, label_of, Entry, Group, Privacy, MANUAL_TYPE, MAX_ITEMS, MAX_RANGE_DAYS,
    MAX_SEARCH_CHARS,
};
use crate::{tasks::uuid, time, AppError, Result};

/// The widest heatmap range (inclusive days).
pub const MAX_HEATMAP_DAYS: i64 = 371;
pub const DELETED_TITLE: &str = "Deleted item";
pub const PRIVATE_ENTRY_TITLE: &str = "Private entry";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TimelineQuery {
    /// First local date (inclusive).
    pub from: String,
    /// Last local date (inclusive).
    pub to: String,
    pub time_zone: String,
    /// Kind groups to show; empty or absent shows every group.
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub topic_id: Option<String>,
    #[serde(default)]
    pub area_id: Option<String>,
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub include_hidden: bool,
    /// Show private manual entries as "Private entry" without their note.
    /// On unless the Timeline workspace itself asks (widgets keep it on).
    #[serde(default = "yes")]
    pub redact: bool,
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetState {
    Live,
    Archived,
    Deleted,
}

/// Where an item links: an entity type the UI maps to a route, and its id
/// (`planner_day` carries a local date).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Event,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineItem {
    pub id: String,
    pub source: Source,
    pub event_type: String,
    pub group: Group,
    pub label: String,
    pub title: String,
    /// Null for a manual entry without a time.
    pub occurred_at: Option<i64>,
    pub local_date: String,
    pub local_time: Option<String>,
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    /// Null when the target is gone (or for manual entries).
    pub target: Option<Target>,
    pub state: TargetState,
    /// The title is generic because the entity (or entry) is private.
    pub private: bool,
    pub hidden_at: Option<i64>,
    pub project: Option<Ref>,
    pub topic: Option<Ref>,
    pub area: Option<Ref>,
    /// The manual entry itself (for editing), unless it is redacted.
    pub entry: Option<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub date: String,
    pub items: Vec<TimelineItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupCount {
    pub group: Group,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterOptions {
    pub projects: Vec<Ref>,
    pub topics: Vec<Ref>,
    pub areas: Vec<Ref>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineView {
    pub from: String,
    pub to: String,
    /// Newest day first; days without items are left out.
    pub days: Vec<Day>,
    /// Items matching every filter (before truncation).
    pub total: usize,
    pub truncated: bool,
    /// Counts per group for the range and the other filters (tab counts and
    /// the summary panel).
    pub counts: Vec<GroupCount>,
    /// Hidden events in the range (shown only with `includeHidden`).
    pub hidden_count: usize,
    pub options: FilterOptions,
}

pub(crate) struct Range {
    pub from: Date,
    pub to: Date,
    pub zone: TimeZone,
}

pub(crate) fn range(from: &str, to: &str, zone: &str, max_days: i64) -> Result<Range> {
    let zone = time::zone(zone, "timeZone")?;
    let from = time::date(from, "from")?;
    let to = time::date(to, "to")?;
    let span = i64::from((to - from).get_days());
    if span < 0 || span >= max_days {
        return Err(AppError::validation("to"));
    }
    Ok(Range { from, to, zone })
}

pub fn timeline(connection: &Connection, query: &TimelineQuery) -> Result<TimelineView> {
    let (view, _) = collect(connection, query, MAX_ITEMS)?;
    Ok(view)
}

#[derive(Debug, Clone)]
struct Resolved {
    title: String,
    archived: bool,
    private: bool,
    project_id: Option<String>,
    topic_id: Option<String>,
    area_id: Option<String>,
    target: Option<Target>,
}

/// `(entity_type, SQL)`: each SQL selects id, title, archived, private,
/// project id, topic id, area id, target type and target id for the ids in
/// the JSON array `?1`. Only user text that is not private is selected.
const RESOLVERS: &[(&str, &str)] = &[
    // Labels stay generic even in exports and Home activity previews.
    (
        "savings_goal",
        "SELECT id, 'Savings goal', archived_at IS NOT NULL, 0, NULL, NULL, NULL, 'savings_goal', id
         FROM savings_goals WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "shopping_item",
        "SELECT id, 'Shopping item', archived_at IS NOT NULL, 0, NULL, NULL, NULL, 'shopping_item', id
         FROM shopping_items WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "task",
        "SELECT t.id, t.title, t.archived_at IS NOT NULL, 0, t.project_id, NULL, l.area_id, 'task', t.id
         FROM tasks t JOIN task_lists l ON l.id = t.list_id WHERE t.id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "project",
        "SELECT id, name, archived_at IS NOT NULL, 0, id, NULL, area_id, 'project', id
         FROM projects WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "milestone",
        "SELECT m.id, m.title, m.archived_at IS NOT NULL OR p.archived_at IS NOT NULL, 0, m.project_id,
                NULL, p.area_id, 'milestone', m.id
         FROM milestones m JOIN projects p ON p.id = m.project_id
         WHERE m.id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "project_decision",
        "SELECT d.id, d.title, p.archived_at IS NOT NULL, 0, d.project_id, NULL, p.area_id, 'project', d.project_id
         FROM project_decisions d JOIN projects p ON p.id = d.project_id
         WHERE d.id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "focus_session",
        "SELECT f.id, f.title, 0, 0, t.project_id, NULL, l.area_id, 'planner_day', f.local_date
         FROM focus_sessions f LEFT JOIN tasks t ON t.id = f.task_id LEFT JOIN task_lists l ON l.id = t.list_id
         WHERE f.id IN (SELECT value FROM json_each(?1))",
    ),
    (
        // The reflection is private; only the date is shown.
        "daily_review",
        "SELECT id, 'End-of-day review · ' || local_date, 0, 0, NULL, NULL, NULL, 'planner_day', local_date
         FROM daily_reviews WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "learning_session",
        "SELECT s.id, lt.title, lt.archived_at IS NOT NULL, 0, NULL, lt.id, lt.area_id, 'learning_topic', lt.id
         FROM learning_sessions s JOIN learning_topics lt ON lt.id = s.topic_id
         WHERE s.id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "learning_topic",
        "SELECT id, title, archived_at IS NOT NULL, 0, NULL, id, area_id, 'learning_topic', id
         FROM learning_topics WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "explore_item",
        "SELECT id, title, archived_at IS NOT NULL, 0, NULL, NULL, NULL, 'explore_item', id
         FROM explore_items WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "resource",
        "SELECT id, title, archived_at IS NOT NULL, 0, NULL, NULL, NULL, 'resource', id
         FROM resources WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "inbox_item",
        "SELECT id,
                CASE WHEN privacy = 'private' THEN 'Private capture'
                     ELSE coalesce(nullif(substr(trim(raw_text), 1, 120), ''), original_url, 'File capture') END,
                archived_at IS NOT NULL, privacy = 'private', NULL, NULL, NULL, 'inbox_item', id
         FROM inbox_items WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "note",
        "SELECT id,
                CASE WHEN privacy = 'private' THEN 'Private note'
                     ELSE coalesce(title, nullif(substr(trim(body), 1, 80), ''), 'Untitled note') END,
                archived_at IS NOT NULL, privacy = 'private', NULL, NULL, NULL, 'note', id
         FROM notes WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        // Journal entries never show a title or text here, whatever their privacy.
        "journal_entry",
        "SELECT id, 'Journal entry', archived_at IS NOT NULL, 1, NULL, NULL, NULL, 'journal_entry', id
         FROM journal_entries WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        // Reviews by week only; the reflection never appears.
        "weekly_review",
        "SELECT id, 'Weekly Reset · week of ' || week_start, 0, 0, NULL, NULL, NULL, 'weekly_review', id
         FROM weekly_reviews WHERE id IN (SELECT value FROM json_each(?1))",
    ),
    (
        "goal",
        "SELECT id, title, archived_at IS NOT NULL, 0, NULL, NULL, area_id, 'goal', id
         FROM goals WHERE id IN (SELECT value FROM json_each(?1))",
    ),
];

struct Event {
    id: String,
    event_type: String,
    occurred_at: i64,
    entity_type: String,
    entity_id: String,
    area_id: Option<String>,
    hidden_at: Option<i64>,
}

fn resolve(
    connection: &Connection,
    events: &[Event],
) -> Result<HashMap<(String, String), Resolved>> {
    let mut wanted: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for event in events {
        wanted
            .entry(event.entity_type.as_str())
            .or_default()
            .push(event.entity_id.as_str());
    }
    let mut resolved = HashMap::new();
    for (entity_type, ids) in wanted {
        let Some((_, sql)) = RESOLVERS.iter().find(|(kind, _)| *kind == entity_type) else {
            continue;
        };
        let ids = serde_json::to_string(&ids)?;
        let mut statement = connection.prepare_cached(sql)?;
        let rows = statement.query_map([ids], |row| {
            let target_type: Option<String> = row.get(7)?;
            let target_id: Option<String> = row.get(8)?;
            Ok((
                row.get::<_, String>(0)?,
                Resolved {
                    title: row.get(1)?,
                    archived: row.get(2)?,
                    private: row.get(3)?,
                    project_id: row.get(4)?,
                    topic_id: row.get(5)?,
                    area_id: row.get(6)?,
                    target: target_type
                        .zip(target_id)
                        .map(|(kind, id)| Target { kind, id }),
                },
            ))
        })?;
        for row in rows {
            let (id, value) = row?;
            resolved.insert((entity_type.to_owned(), id), value);
        }
    }
    Ok(resolved)
}

fn names(connection: &Connection, sql: &str) -> Result<HashMap<String, (String, bool)>> {
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            (row.get::<_, String>(1)?, row.get::<_, bool>(2)?),
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
}

fn options_of(map: &HashMap<String, (String, bool)>) -> Vec<Ref> {
    let mut list: Vec<Ref> = map
        .iter()
        .filter(|(_, (_, archived))| !archived)
        .map(|(id, (name, _))| Ref {
            id: id.clone(),
            name: name.clone(),
        })
        .collect();
    list.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    list
}

fn reference(map: &HashMap<String, (String, bool)>, id: Option<&String>) -> Option<Ref> {
    let id = id?;
    map.get(id).map(|(name, _)| Ref {
        id: id.clone(),
        name: name.clone(),
    })
}

fn optional_id(value: &Option<String>, field: &'static str) -> Result<()> {
    if let Some(id) = value {
        uuid(id, field)?;
    }
    Ok(())
}

pub(crate) fn load_entries(connection: &Connection, from: &str, to: &str) -> Result<Vec<Entry>> {
    let mut statement = connection.prepare(
        "SELECT id, local_date, local_time, title, note, area_id, privacy, created_at, updated_at, revision
         FROM timeline_entries WHERE local_date BETWEEN ?1 AND ?2",
    )?;
    let rows = statement.query_map(params![from, to], entries::from_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Shared by the query, the widget and the export. Returns the view and the
/// matching items in display order (not truncated beyond `limit`).
pub(crate) fn collect(
    connection: &Connection,
    query: &TimelineQuery,
    limit: usize,
) -> Result<(TimelineView, Vec<TimelineItem>)> {
    let range = range(&query.from, &query.to, &query.time_zone, MAX_RANGE_DAYS)?;
    optional_id(&query.project_id, "projectId")?;
    optional_id(&query.topic_id, "topicId")?;
    optional_id(&query.area_id, "areaId")?;
    let search = match query.search.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(text) if text.chars().count() > MAX_SEARCH_CHARS => {
            return Err(AppError::validation("search"))
        }
        Some(text) => Some(text.to_lowercase()),
    };
    let end = time::add_days(range.to, 1)?;
    let interval = time::day_range(range.from, end, &range.zone)?;

    let mut statement = connection.prepare(
        "SELECT id, event_type, occurred_at, entity_type, entity_id, area_id, hidden_at
         FROM activity_events WHERE occurred_at >= ?1 AND occurred_at < ?2",
    )?;
    let events = statement
        .query_map(params![interval.start_ms, interval.end_ms], |row| {
            Ok(Event {
                id: row.get(0)?,
                event_type: row.get(1)?,
                occurred_at: row.get(2)?,
                entity_type: row.get(3)?,
                entity_id: row.get(4)?,
                area_id: row.get(5)?,
                hidden_at: row.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let resolved = resolve(connection, &events)?;
    let projects = names(
        connection,
        "SELECT id, name, archived_at IS NOT NULL FROM projects",
    )?;
    let topics = names(
        connection,
        "SELECT id, title, archived_at IS NOT NULL FROM learning_topics",
    )?;
    let areas = names(
        connection,
        "SELECT id, name, archived_at IS NOT NULL FROM areas",
    )?;

    let mut hidden_count = 0;
    // (sort key, item); newest first.
    let mut items: Vec<(i64, TimelineItem)> = Vec::new();
    for event in events {
        if event.hidden_at.is_some() {
            hidden_count += 1;
            if !query.include_hidden {
                continue;
            }
        }
        let found = resolved.get(&(event.entity_type.clone(), event.entity_id.clone()));
        let (title, state, private, target, project_id, topic_id, area_id) = match found {
            Some(found) => (
                found.title.clone(),
                if found.archived {
                    TargetState::Archived
                } else {
                    TargetState::Live
                },
                found.private,
                found.target.clone(),
                found.project_id.clone(),
                found.topic_id.clone(),
                event.area_id.clone().or_else(|| found.area_id.clone()),
            ),
            None => (
                DELETED_TITLE.to_owned(),
                TargetState::Deleted,
                false,
                None,
                None,
                None,
                event.area_id.clone(),
            ),
        };
        let (date, wall) = time::to_local(event.occurred_at, &range.zone)?;
        items.push((
            event.occurred_at,
            TimelineItem {
                id: event.id,
                source: Source::Event,
                group: group_of(&event.event_type),
                label: label_of(&event.event_type).to_owned(),
                event_type: event.event_type,
                title,
                occurred_at: Some(event.occurred_at),
                local_date: time::format_date(date),
                local_time: Some(time::format_time(wall)),
                entity_type: Some(event.entity_type),
                entity_id: Some(event.entity_id),
                target,
                state,
                private,
                hidden_at: event.hidden_at,
                project: reference(&projects, project_id.as_ref()),
                topic: reference(&topics, topic_id.as_ref()),
                area: reference(&areas, area_id.as_ref()),
                entry: None,
            },
        ));
    }

    for entry in load_entries(
        connection,
        &time::format_date(range.from),
        &time::format_date(range.to),
    )? {
        let date = time::date(&entry.local_date, "localDate")?;
        let (occurred_at, key) = match entry.local_time.as_deref() {
            Some(wall) => {
                let instant =
                    time::to_instant(date, time::wall_time(wall, "localTime")?, &range.zone)?;
                (Some(instant), instant)
            }
            // Untimed entries sort after the day's timed items (newest first).
            None => (None, time::start_of_day(date, &range.zone)? - 1),
        };
        let private = entry.privacy == Privacy::Private;
        let redacted = private && query.redact;
        items.push((
            key,
            TimelineItem {
                id: entry.id.clone(),
                source: Source::Manual,
                event_type: MANUAL_TYPE.to_owned(),
                group: Group::Manual,
                label: label_of(MANUAL_TYPE).to_owned(),
                title: if redacted {
                    PRIVATE_ENTRY_TITLE.to_owned()
                } else {
                    entry.title.clone()
                },
                occurred_at,
                local_date: entry.local_date.clone(),
                local_time: entry.local_time.clone(),
                entity_type: None,
                entity_id: None,
                target: None,
                state: TargetState::Live,
                private,
                hidden_at: None,
                project: None,
                topic: None,
                area: reference(&areas, entry.area_id.as_ref()),
                entry: (!redacted).then_some(entry),
            },
        ));
    }

    let matches = |item: &TimelineItem| {
        if query
            .project_id
            .as_ref()
            .is_some_and(|id| item.project.as_ref().map(|p| &p.id) != Some(id))
            || query
                .topic_id
                .as_ref()
                .is_some_and(|id| item.topic.as_ref().map(|t| &t.id) != Some(id))
            || query
                .area_id
                .as_ref()
                .is_some_and(|id| item.area.as_ref().map(|a| &a.id) != Some(id))
        {
            return false;
        }
        let Some(search) = &search else { return true };
        let mut haystack = vec![item.title.as_str(), item.label.as_str()];
        for reference in [&item.project, &item.topic, &item.area]
            .into_iter()
            .flatten()
        {
            haystack.push(reference.name.as_str());
        }
        if let Some(entry) = &item.entry {
            haystack.push(entry.note.as_str());
        }
        haystack
            .iter()
            .any(|text| text.to_lowercase().contains(search.as_str()))
    };
    items.retain(|(_, item)| matches(item));

    let mut counts: BTreeMap<Group, usize> = BTreeMap::new();
    for (_, item) in &items {
        *counts.entry(item.group).or_default() += 1;
    }
    if !query.groups.is_empty() {
        items.retain(|(_, item)| query.groups.contains(&item.group));
    }
    items.sort_by(|(a, x), (b, y)| {
        y.local_date
            .cmp(&x.local_date)
            .then(b.cmp(a))
            .then(y.id.cmp(&x.id))
    });
    let total = items.len();
    let truncated = total > limit;
    items.truncate(limit);
    let items: Vec<TimelineItem> = items.into_iter().map(|(_, item)| item).collect();

    let mut days: Vec<Day> = Vec::new();
    for item in &items {
        match days.last_mut() {
            Some(day) if day.date == item.local_date => day.items.push(item.clone()),
            _ => days.push(Day {
                date: item.local_date.clone(),
                items: vec![item.clone()],
            }),
        }
    }
    let view = TimelineView {
        from: time::format_date(range.from),
        to: time::format_date(range.to),
        days,
        total,
        truncated,
        counts: Group::ALL
            .iter()
            .filter_map(|group| {
                counts.get(group).map(|&count| GroupCount {
                    group: *group,
                    count,
                })
            })
            .collect(),
        hidden_count,
        options: FilterOptions {
            projects: options_of(&projects),
            topics: options_of(&topics),
            areas: options_of(&areas),
        },
    };
    Ok((view, items))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeatmapQuery {
    pub from: String,
    pub to: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeatmapDay {
    pub date: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeatmapView {
    pub from: String,
    pub to: String,
    /// Days with at least one visible event or manual entry, oldest first.
    pub days: Vec<HeatmapDay>,
    pub max: usize,
}

/// Visible (not hidden) events and manual entries per local day.
pub fn heatmap(connection: &Connection, query: &HeatmapQuery) -> Result<HeatmapView> {
    let range = range(&query.from, &query.to, &query.time_zone, MAX_HEATMAP_DAYS)?;
    let end = time::add_days(range.to, 1)?;
    let interval = time::day_range(range.from, end, &range.zone)?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut statement = connection.prepare(
        "SELECT occurred_at FROM activity_events
         WHERE occurred_at >= ?1 AND occurred_at < ?2 AND hidden_at IS NULL",
    )?;
    for instant in statement.query_map(params![interval.start_ms, interval.end_ms], |row| {
        row.get::<_, i64>(0)
    })? {
        let (date, _) = time::to_local(instant?, &range.zone)?;
        *counts.entry(time::format_date(date)).or_default() += 1;
    }
    let mut statement = connection.prepare(
        "SELECT local_date, count(*) FROM timeline_entries
         WHERE local_date BETWEEN ?1 AND ?2 GROUP BY local_date",
    )?;
    for row in statement.query_map(
        params![time::format_date(range.from), time::format_date(range.to)],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
    )? {
        let (date, count) = row?;
        *counts.entry(date).or_default() += usize::try_from(count).unwrap_or(0);
    }
    let max = counts.values().copied().max().unwrap_or(0);
    Ok(HeatmapView {
        from: time::format_date(range.from),
        to: time::format_date(range.to),
        days: counts
            .into_iter()
            .map(|(date, count)| HeatmapDay { date, count })
            .collect(),
        max,
    })
}

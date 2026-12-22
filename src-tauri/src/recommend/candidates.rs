//! Candidate gathering: plain SQL over the 013–017 core columns only, so it
//! works whatever the Explore, Library, Learning and Projects modules add.

use std::collections::HashMap;

use rusqlite::{params, Connection, Row};

use super::{Category, Energy, EntityRef, EntityType, Medium, Setting};
use crate::Result;

/// Longest description carried into a suggestion.
const DESCRIPTION_CHARS: usize = 240;

/// Where the item stands in its own module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceState {
    /// A saved Explore item.
    Saved,
    Unread,
    InProgress,
    Curious,
    Queued,
    RevisitLater,
    Someday,
    OnHold,
}

#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    pub entity: EntityRef,
    pub title: String,
    pub description: String,
    pub category: Category,
    /// Known length in minutes.
    pub minutes: Option<u32>,
    /// Topics and projects can fill any window as a session.
    pub session: bool,
    pub interest: Option<u8>,
    pub energy: Option<Energy>,
    pub setting: Option<Setting>,
    pub medium: Option<Medium>,
    pub cost_level: Option<u8>,
    pub location: Option<String>,
    pub url: Option<String>,
    pub saved_at: i64,
    /// Last viewed, opened, studied or worked on.
    pub last_seen_at: Option<i64>,
    pub state: SourceState,
    /// Topic category text or area, for related discovery.
    pub area_id: Option<String>,
    pub topic_category: String,
    pub revision: i64,
}

fn clip(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= DESCRIPTION_CHARS {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(DESCRIPTION_CHARS - 1).collect();
    clipped.push('…');
    clipped
}

fn minutes(value: Option<i64>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

fn level(value: Option<i64>) -> Option<u8> {
    value.and_then(|value| u8::try_from(value).ok())
}

fn setting(value: Option<String>) -> Option<Setting> {
    match value.as_deref() {
        Some("indoor") => Some(Setting::Indoor),
        Some("outdoor") => Some(Setting::Outdoor),
        Some("either") => Some(Setting::Either),
        _ => None,
    }
}

fn medium(value: Option<String>, category: Category) -> Option<Medium> {
    match value.as_deref() {
        Some("digital") => Some(Medium::Digital),
        Some("physical") => Some(Medium::Physical),
        Some("either") => Some(Medium::Either),
        // Screen media are digital when the user has not said otherwise.
        _ => matches!(
            category,
            Category::MovieTv | Category::Video | Category::Podcast | Category::Article
        )
        .then_some(Medium::Digital),
    }
}

fn explore(row: &Row<'_>) -> rusqlite::Result<Option<Candidate>> {
    let category: String = row.get(2)?;
    let Some(category) = Category::parse(&category) else {
        return Ok(None);
    };
    Ok(Some(Candidate {
        entity: EntityRef::new(EntityType::ExploreItem, row.get::<_, String>(0)?),
        title: row.get(1)?,
        description: clip(&row.get::<_, String>(3)?),
        category,
        url: row.get(4)?,
        minutes: minutes(row.get(5)?),
        session: false,
        cost_level: level(row.get(6)?),
        location: row.get(7)?,
        interest: level(row.get(8)?),
        setting: setting(row.get(9)?),
        medium: medium(row.get(10)?, category),
        energy: row
            .get::<_, Option<String>>(11)?
            .as_deref()
            .and_then(Energy::parse),
        last_seen_at: row.get(12)?,
        saved_at: row.get(13)?,
        revision: row.get(14)?,
        state: SourceState::Saved,
        area_id: None,
        topic_category: String::new(),
    }))
}

fn resource(row: &Row<'_>) -> rusqlite::Result<Option<Candidate>> {
    let category = match row.get::<_, String>(2)?.as_str() {
        "video" => Category::Video,
        "article" => Category::Article,
        _ => return Ok(None),
    };
    let state = match row.get::<_, String>(5)?.as_str() {
        "in_progress" => SourceState::InProgress,
        _ => SourceState::Unread,
    };
    Ok(Some(Candidate {
        entity: EntityRef::new(EntityType::Resource, row.get::<_, String>(0)?),
        title: row.get(1)?,
        description: clip(&row.get::<_, String>(3)?),
        category,
        url: row.get(4)?,
        minutes: None,
        session: false,
        interest: None,
        energy: None,
        setting: None,
        medium: Some(Medium::Digital),
        // A saved link costs nothing to open.
        cost_level: Some(0),
        location: None,
        state,
        last_seen_at: row.get(6)?,
        saved_at: row.get(7)?,
        revision: row.get(8)?,
        area_id: None,
        topic_category: String::new(),
    }))
}

fn topic(row: &Row<'_>) -> rusqlite::Result<Option<Candidate>> {
    let state = match row.get::<_, String>(4)?.as_str() {
        "curious" => SourceState::Curious,
        "queued" => SourceState::Queued,
        "revisit_later" => SourceState::RevisitLater,
        _ => return Ok(None),
    };
    let next_step: String = row.get(5)?;
    let description: String = row.get(2)?;
    Ok(Some(Candidate {
        entity: EntityRef::new(EntityType::LearningTopic, row.get::<_, String>(0)?),
        title: row.get(1)?,
        description: if next_step.trim().is_empty() {
            clip(&description)
        } else {
            clip(&format!("Next: {}", next_step.trim()))
        },
        topic_category: row.get::<_, String>(3)?.trim().to_lowercase(),
        category: Category::Learning,
        state,
        interest: level(row.get(6)?),
        minutes: minutes(row.get(7)?),
        session: true,
        last_seen_at: row.get(8)?,
        saved_at: row.get(9)?,
        revision: row.get(10)?,
        area_id: row.get(11)?,
        energy: None,
        setting: None,
        medium: None,
        cost_level: None,
        location: None,
        url: None,
    }))
}

fn project(row: &Row<'_>) -> rusqlite::Result<Option<Candidate>> {
    let state = match row.get::<_, String>(3)?.as_str() {
        "someday" => SourceState::Someday,
        "on_hold" => SourceState::OnHold,
        _ => return Ok(None),
    };
    Ok(Some(Candidate {
        entity: EntityRef::new(EntityType::Project, row.get::<_, String>(0)?),
        title: row.get(1)?,
        description: clip(&row.get::<_, String>(2)?),
        category: Category::Project,
        state,
        last_seen_at: row.get(4)?,
        saved_at: row.get(5)?,
        revision: row.get(6)?,
        area_id: row.get(7)?,
        minutes: None,
        session: true,
        interest: None,
        energy: None,
        setting: None,
        medium: None,
        cost_level: None,
        location: None,
        url: None,
        topic_category: String::new(),
    }))
}

fn journal(row: &Row<'_>) -> rusqlite::Result<Option<Candidate>> {
    Ok(Some(Candidate {
        entity: EntityRef::new(EntityType::JournalEntry, row.get::<_, String>(0)?),
        title: format!("Journal entry · {}", row.get::<_, String>(1)?),
        description: String::new(),
        category: Category::Journal,
        state: SourceState::Saved,
        saved_at: row.get(2)?,
        revision: row.get(3)?,
        last_seen_at: None,
        minutes: None,
        session: false,
        interest: None,
        energy: None,
        setting: None,
        medium: None,
        cost_level: None,
        location: None,
        url: None,
        area_id: None,
        topic_category: String::new(),
    }))
}

fn collect(
    connection: &Connection,
    sql: &str,
    map: fn(&Row<'_>) -> rusqlite::Result<Option<Candidate>>,
    into: &mut Vec<Candidate>,
) -> Result<()> {
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([], map)?;
    for row in rows {
        if let Some(candidate) = row? {
            into.push(candidate);
        }
    }
    Ok(())
}

/// Every source row that could be suggested, before feedback or context.
/// A Library resource that an Explore item already points at is left out,
/// so the same video is never suggested twice.
pub(crate) fn gather(connection: &Connection) -> Result<Vec<Candidate>> {
    let mut candidates = Vec::new();
    collect(
        connection,
        "SELECT id, title, category, description, url, estimated_minutes, cost_level, location,
                interest_level, setting, medium, energy, last_viewed_at, created_at, revision
         FROM explore_items WHERE archived_at IS NULL AND state = 'saved'",
        explore,
        &mut candidates,
    )?;
    collect(
        connection,
        "SELECT r.id, r.title, r.content_type, r.notes, r.url, r.reading_status, r.last_opened_at,
                r.created_at, r.revision
         FROM resources r
         WHERE r.archived_at IS NULL AND r.link_broken_at IS NULL
           AND r.content_type IN ('video', 'article') AND r.reading_status IN ('unread', 'in_progress')
           AND NOT EXISTS (SELECT 1 FROM explore_items e WHERE e.resource_id = r.id AND e.archived_at IS NULL)",
        resource,
        &mut candidates,
    )?;
    collect(
        connection,
        "SELECT id, title, description, category, state, next_step, interest_level, estimated_minutes,
                last_session_at, created_at, revision, area_id
         FROM learning_topics
         WHERE archived_at IS NULL AND state IN ('curious', 'queued', 'revisit_later')",
        topic,
        &mut candidates,
    )?;
    collect(
        connection,
        "SELECT id, name, description, status, last_worked_at, created_at, revision, area_id
         FROM projects WHERE archived_at IS NULL AND status IN ('someday', 'on_hold')",
        project,
        &mut candidates,
    )?;
    collect(
        connection,
        "SELECT id, local_date, created_at, revision FROM journal_entries
         WHERE archived_at IS NULL AND allow_rediscovery=1",
        journal,
        &mut candidates,
    )?;
    Ok(candidates)
}

/// Explicit links from one entity to others, with a phrase naming the link.
pub(crate) fn links(
    connection: &Connection,
    entity: &EntityRef,
) -> Result<HashMap<EntityRef, String>> {
    let id = entity.entity_id.as_str();
    let title = super::feedback::title(connection, entity)?.unwrap_or_default();
    let mut found: HashMap<EntityRef, String> = HashMap::new();
    let mut add = |sql: &str, entity_type: EntityType, phrase: String| -> Result<()> {
        let mut statement = connection.prepare(sql)?;
        let ids = statement.query_map(params![id], |row| row.get::<_, String>(0))?;
        for linked in ids {
            found
                .entry(EntityRef::new(entity_type, linked?))
                .or_insert_with(|| phrase.clone());
        }
        Ok(())
    };
    let linked = format!("linked to “{title}”");
    match entity.entity_type {
        EntityType::ExploreItem => {
            add(
                "SELECT resource_id FROM explore_items WHERE id = ?1 AND resource_id IS NOT NULL",
                EntityType::Resource,
                linked.clone(),
            )?;
        }
        EntityType::Resource => {
            add(
                "SELECT id FROM explore_items WHERE resource_id = ?1",
                EntityType::ExploreItem,
                linked.clone(),
            )?;
            add(
                "SELECT topic_id FROM topic_resources WHERE resource_id = ?1",
                EntityType::LearningTopic,
                format!("a topic that uses “{title}”"),
            )?;
            add(
                "SELECT project_id FROM project_resources WHERE resource_id = ?1",
                EntityType::Project,
                format!("a project that uses “{title}”"),
            )?;
        }
        EntityType::LearningTopic => {
            add(
                "SELECT resource_id FROM topic_resources WHERE topic_id = ?1",
                EntityType::Resource,
                format!("a resource for “{title}”"),
            )?;
            add(
                "SELECT project_id FROM project_topics WHERE topic_id = ?1",
                EntityType::Project,
                linked.clone(),
            )?;
        }
        EntityType::JournalEntry => {}
        EntityType::Project => {
            add(
                "SELECT topic_id FROM project_topics WHERE project_id = ?1",
                EntityType::LearningTopic,
                linked.clone(),
            )?;
            add(
                "SELECT resource_id FROM project_resources WHERE project_id = ?1",
                EntityType::Resource,
                format!("a resource for “{title}”"),
            )?;
        }
    }
    Ok(found)
}

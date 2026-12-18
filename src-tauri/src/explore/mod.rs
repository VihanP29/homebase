//! Explore (M4 Agent L): a low-pressure collection of things to experience,
//! investigate or remember (PROJECT_BRIEF §11). Core rows live in 017's
//! `explore_items` (ADR-045); `019_explore.sql` adds bookmarks, tags,
//! experience history, conversions and Inbox provenance.
//!
//! Explore never imposes an obligation: there are no due dates, no overdue
//! state and no failure wording. Converting an item into a task or a project
//! is always an explicit, confirmed action that keeps the item and records
//! the link.

pub mod convert;
pub mod inbox;
#[cfg(test)]
mod tests;
mod write;

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, Row};
use serde::{Deserialize, Serialize};

use crate::{
    capture::{attachments, url, Attachment},
    resources,
    tags::Tag,
    tasks::uuid,
    AppError, ErrorCode, Result,
};

pub use convert::{convert, ConversionResult, ConvertExplore, ConvertTarget};
pub use inbox::{
    convert_inbox_item, convert_inbox_item_in, ExploreInboxConversion, InboxToExplore,
};
pub use write::{
    create, edit, record_viewed, save_to_library, set_archived, set_bookmarked, set_state,
    CreateResult, LibrarySave, SaveResult,
};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_DESCRIPTION_CHARS: usize = 5000;
pub const MAX_LOCATION_CHARS: usize = 300;
pub const MAX_MINUTES: u32 = 100_000;
pub const MIN_URL_CHARS: usize = 8;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub(crate) fn parse(value: &str) -> rusqlite::Result<Self> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(rusqlite::Error::InvalidColumnType(
                        0,
                        stringify!($name).into(),
                        rusqlite::types::Type::Text,
                    )),
                }
            }
        }
    };
}

text_enum!(Category {
    MovieTv => "movie_tv",
    Book => "book",
    Podcast => "podcast",
    Video => "video",
    Article => "article",
    Restaurant => "restaurant",
    Place => "place",
    Travel => "travel",
    Hobby => "hobby",
    Recipe => "recipe",
    Interest => "interest",
    StartupIdea => "startup_idea",
    Question => "question",
    Inspiration => "inspiration",
    Try => "try",
});

text_enum!(Setting {
    Indoor => "indoor",
    Outdoor => "outdoor",
    Either => "either",
});

text_enum!(Medium {
    Digital => "digital",
    Physical => "physical",
    Either => "either",
});

text_enum!(Energy {
    Low => "low",
    Medium => "medium",
    High => "high",
});

text_enum!(State {
    Saved => "saved",
    Experienced => "experienced",
});

text_enum!(TargetType {
    Task => "task",
    Project => "project",
});

/// One intentional conversion of an Explore item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversion {
    pub id: String,
    pub target_type: TargetType,
    /// Null once the task or project is permanently deleted.
    pub task_id: Option<String>,
    pub project_id: Option<String>,
    pub converted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreItem {
    pub id: String,
    pub title: String,
    pub category: Category,
    pub description: String,
    pub url: Option<String>,
    /// Lowercase host of the link, for display.
    pub host: Option<String>,
    /// The same link as a Library resource, when the user saved it there.
    pub resource_id: Option<String>,
    pub image: Option<Attachment>,
    pub estimated_minutes: Option<u32>,
    /// 0 free, 1 low, 2 medium, 3 high.
    pub cost_level: Option<u8>,
    pub location: Option<String>,
    pub interest_level: Option<u8>,
    pub setting: Option<Setting>,
    pub medium: Option<Medium>,
    pub energy: Option<Energy>,
    pub state: State,
    pub experienced_at: Option<i64>,
    /// How many times the user marked it experienced (revisits included).
    pub times_experienced: i64,
    pub bookmarked_at: Option<i64>,
    pub last_viewed_at: Option<i64>,
    pub tags: Vec<Tag>,
    /// Intentional conversions, oldest first.
    pub conversions: Vec<Conversion>,
    /// The Inbox capture this item came from, if any.
    pub source_inbox_item_id: Option<String>,
    /// Date saved.
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
    pub revision: i64,
}

/// An Inbox capture converted into an Explore item (for the Inbox's
/// converted state; 006's `inbox_conversions` holds tasks and notes only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedCapture {
    pub item_id: String,
    pub explore_item_id: Option<String>,
    pub converted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Every item, archived ones included: bookmarked first, then newest.
    pub items: Vec<ExploreItem>,
    /// Tags used by at least one Explore item.
    pub tags: Vec<Tag>,
    pub inbox_conversions: Vec<ConvertedCapture>,
}

/// Shared optional properties of a create or an edit (validated together).
#[derive(Debug, Clone, Default)]
pub struct Properties {
    pub description: String,
    pub url: Option<String>,
    pub image_attachment_id: Option<String>,
    pub estimated_minutes: Option<u32>,
    pub cost_level: Option<u8>,
    pub location: Option<String>,
    pub interest_level: Option<u8>,
    pub setting: Option<Setting>,
    pub medium: Option<Medium>,
    pub energy: Option<Energy>,
    pub tags: Vec<String>,
}

macro_rules! properties_of {
    ($value:expr) => {
        Properties {
            description: $value.description.clone(),
            url: $value.url.clone(),
            image_attachment_id: $value.image_attachment_id.clone(),
            estimated_minutes: $value.estimated_minutes,
            cost_level: $value.cost_level,
            location: $value.location.clone(),
            interest_level: $value.interest_level,
            setting: $value.setting,
            medium: $value.medium,
            energy: $value.energy,
            tags: $value.tags.clone(),
        }
    };
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewExploreItem {
    /// Client-generated so a retried create returns the same item.
    pub id: String,
    pub title: String,
    pub category: Category,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub image_attachment_id: Option<String>,
    #[serde(default)]
    pub estimated_minutes: Option<u32>,
    #[serde(default)]
    pub cost_level: Option<u8>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub interest_level: Option<u8>,
    #[serde(default)]
    pub setting: Option<Setting>,
    #[serde(default)]
    pub medium: Option<Medium>,
    #[serde(default)]
    pub energy: Option<Energy>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Link an existing Library resource.
    #[serde(default)]
    pub resource_id: Option<String>,
    /// Also keep the link in the Library (client-generated resource id). An
    /// existing resource for the same URL is reused, never duplicated.
    #[serde(default)]
    pub library_resource_id: Option<String>,
}

/// Full replacement of an item's editable fields, guarded by its revision.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExploreEdit {
    pub id: String,
    pub expected_revision: i64,
    pub title: String,
    pub category: Category,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub image_attachment_id: Option<String>,
    #[serde(default)]
    pub estimated_minutes: Option<u32>,
    #[serde(default)]
    pub cost_level: Option<u8>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub interest_level: Option<u8>,
    #[serde(default)]
    pub setting: Option<Setting>,
    #[serde(default)]
    pub medium: Option<Medium>,
    #[serde(default)]
    pub energy: Option<Energy>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Null unlinks the Library resource (the resource itself stays).
    #[serde(default)]
    pub resource_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookmarkChange {
    pub id: String,
    pub expected_revision: i64,
    pub bookmarked: bool,
}

/// `experienced` marks it experienced; `saved` revisits an experienced item.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateChange {
    pub id: String,
    pub expected_revision: i64,
    pub state: State,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveChange {
    pub id: String,
    pub expected_revision: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemId {
    pub id: String,
}

impl NewExploreItem {
    pub fn properties(&self) -> Properties {
        properties_of!(self)
    }
}

impl ExploreEdit {
    pub fn properties(&self) -> Properties {
        properties_of!(self)
    }
}

// ---- Validation ----

pub fn title(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation("title"));
    }
    Ok(trimmed.to_owned())
}

/// The validated form of [`Properties`].
#[derive(Debug, Clone)]
pub(crate) struct Valid {
    pub description: String,
    pub link: Option<url::WebUrl>,
    pub image: Option<Attachment>,
    pub estimated_minutes: Option<u32>,
    pub cost_level: Option<u8>,
    pub location: Option<String>,
    pub interest_level: Option<u8>,
    pub setting: Option<Setting>,
    pub medium: Option<Medium>,
    pub energy: Option<Energy>,
    pub tags: Vec<String>,
}

pub(crate) fn validate(connection: &Connection, properties: Properties) -> Result<Valid> {
    if properties.description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(AppError::validation("description"));
    }
    let link = match properties.url.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(value) => {
            let link = url::parse(value).ok_or(AppError::validation("url"))?;
            if link.original.chars().count() < MIN_URL_CHARS {
                return Err(AppError::validation("url"));
            }
            Some(link)
        }
    };
    let image = properties
        .image_attachment_id
        .as_deref()
        .map(|id| image(connection, id))
        .transpose()?;
    if properties
        .estimated_minutes
        .is_some_and(|minutes| !(1..=MAX_MINUTES).contains(&minutes))
    {
        return Err(AppError::validation("estimatedMinutes"));
    }
    if properties.cost_level.is_some_and(|level| level > 3) {
        return Err(AppError::validation("costLevel"));
    }
    if properties
        .interest_level
        .is_some_and(|level| !(1..=5).contains(&level))
    {
        return Err(AppError::validation("interestLevel"));
    }
    let location = match properties.location.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(value) if value.chars().count() > MAX_LOCATION_CHARS => {
            return Err(AppError::validation("location"))
        }
        Some(value) => Some(value.to_owned()),
    };
    let tags = crate::tags::normalize_set(&properties.tags)?
        .into_iter()
        .map(|(display, _)| display)
        .collect();
    Ok(Valid {
        description: properties.description,
        link,
        image,
        estimated_minutes: properties.estimated_minutes,
        cost_level: properties.cost_level,
        location,
        interest_level: properties.interest_level,
        setting: properties.setting,
        medium: properties.medium,
        energy: properties.energy,
        tags,
    })
}

/// An Explore image must be a stored image attachment.
pub(crate) fn image(connection: &Connection, id: &str) -> Result<Attachment> {
    let attachment = attachments::require(connection, id, "imageAttachmentId")?;
    if attachment.mime_type.starts_with("image/") {
        Ok(attachment)
    } else {
        Err(AppError::validation("imageAttachmentId"))
    }
}

/// A Library resource an item can link to: it exists and is not archived.
pub(crate) fn require_resource(connection: &Connection, id: &str) -> Result<()> {
    uuid(id, "resourceId")?;
    match resources::get(connection, id)? {
        Some(resource) if resource.archived_at.is_none() => Ok(()),
        _ => Err(AppError::validation("resourceId")),
    }
}

// ---- Reads ----

const SELECT: &str = "SELECT e.id, e.title, e.category, e.description, e.url, e.resource_id,
        e.estimated_minutes, e.cost_level, e.location, e.interest_level, e.setting, e.medium,
        e.energy, e.state, e.experienced_at, e.bookmarked_at, e.last_viewed_at, e.created_at,
        e.updated_at, e.archived_at, e.revision,
        (SELECT count(*) FROM explore_experiences x WHERE x.explore_item_id = e.id),
        (SELECT c.inbox_item_id FROM explore_inbox_conversions c WHERE c.explore_item_id = e.id
         ORDER BY c.converted_at, c.inbox_item_id LIMIT 1),
        a.id, a.original_name, a.mime_type, a.byte_size, a.created_at
    FROM explore_items e LEFT JOIN attachments a ON a.id = e.image_attachment_id";

fn optional<T>(
    row: &Row<'_>,
    index: usize,
    parse: fn(&str) -> rusqlite::Result<T>,
) -> rusqlite::Result<Option<T>> {
    row.get::<_, Option<String>>(index)?
        .as_deref()
        .map(parse)
        .transpose()
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<ExploreItem> {
    let url: Option<String> = row.get(4)?;
    let host = url
        .as_deref()
        .and_then(url::parse)
        .and_then(|link| resources::host(&link.normalized));
    Ok(ExploreItem {
        id: row.get(0)?,
        title: row.get(1)?,
        category: Category::parse(&row.get::<_, String>(2)?)?,
        description: row.get(3)?,
        url,
        host,
        resource_id: row.get(5)?,
        estimated_minutes: row.get(6)?,
        cost_level: row.get(7)?,
        location: row.get(8)?,
        interest_level: row.get(9)?,
        setting: optional(row, 10, Setting::parse)?,
        medium: optional(row, 11, Medium::parse)?,
        energy: optional(row, 12, Energy::parse)?,
        state: State::parse(&row.get::<_, String>(13)?)?,
        experienced_at: row.get(14)?,
        bookmarked_at: row.get(15)?,
        last_viewed_at: row.get(16)?,
        created_at: row.get(17)?,
        updated_at: row.get(18)?,
        archived_at: row.get(19)?,
        revision: row.get(20)?,
        times_experienced: row.get(21)?,
        source_inbox_item_id: row.get(22)?,
        image: attachments::from_row(row, 23)?,
        tags: Vec::new(),
        conversions: Vec::new(),
    })
}

fn load(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<ExploreItem>> {
    let mut statement = connection.prepare(&format!(
        "{SELECT} {filter} ORDER BY e.archived_at IS NOT NULL, e.bookmarked_at IS NULL,
             e.bookmarked_at DESC, e.created_at DESC, e.id"
    ))?;
    let mut items = statement
        .query_map(args, from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if items.is_empty() {
        return Ok(items);
    }
    let wanted: HashSet<String> = items.iter().map(|item| item.id.clone()).collect();
    let mut tags: HashMap<String, Vec<Tag>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT et.explore_item_id, t.id, t.name FROM explore_item_tags et
         JOIN tags t ON t.id = et.tag_id ORDER BY t.normalized_name",
    )?;
    for row in statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Tag {
                id: row.get(1)?,
                name: row.get(2)?,
            },
        ))
    })? {
        let (item, tag) = row?;
        if wanted.contains(&item) {
            tags.entry(item).or_default().push(tag);
        }
    }
    let mut conversions: HashMap<String, Vec<Conversion>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT explore_item_id, id, target_type, task_id, project_id, converted_at
         FROM explore_conversions ORDER BY converted_at, id",
    )?;
    for row in statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Conversion {
                id: row.get(1)?,
                target_type: TargetType::parse(&row.get::<_, String>(2)?)?,
                task_id: row.get(3)?,
                project_id: row.get(4)?,
                converted_at: row.get(5)?,
            },
        ))
    })? {
        let (item, conversion) = row?;
        if wanted.contains(&item) {
            conversions.entry(item).or_default().push(conversion);
        }
    }
    for item in &mut items {
        item.tags = tags.remove(&item.id).unwrap_or_default();
        item.conversions = conversions.remove(&item.id).unwrap_or_default();
    }
    Ok(items)
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<ExploreItem>> {
    uuid(id, "id")?;
    Ok(load(connection, "WHERE e.id = ?1", &[&id])?.pop())
}

pub fn require(connection: &Connection, id: &str) -> Result<ExploreItem> {
    get(connection, id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

pub fn overview(connection: &Connection) -> Result<Overview> {
    let items = load(connection, "", &[])?;
    let mut statement = connection.prepare(
        "SELECT DISTINCT t.id, t.name, t.normalized_name FROM tags t
         JOIN explore_item_tags et ON et.tag_id = t.id ORDER BY t.normalized_name",
    )?;
    let tags = statement
        .query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut statement = connection.prepare(
        "SELECT inbox_item_id, explore_item_id, converted_at FROM explore_inbox_conversions
         ORDER BY converted_at DESC, inbox_item_id",
    )?;
    let inbox_conversions = statement
        .query_map([], |row| {
            Ok(ConvertedCapture {
                item_id: row.get(0)?,
                explore_item_id: row.get(1)?,
                converted_at: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Overview {
        items,
        tags,
        inbox_conversions,
    })
}

/// Checks the schema `019_explore.sql` introduced (from version 19 on).
pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT bookmarked_at FROM explore_items LIMIT 0",
        "SELECT explore_item_id, tag_id, created_at FROM explore_item_tags LIMIT 0",
        "SELECT id, explore_item_id, experienced_at FROM explore_experiences LIMIT 0",
        "SELECT id, explore_item_id, target_type, task_id, project_id, operation_id, converted_at
         FROM explore_conversions LIMIT 0",
        "SELECT inbox_item_id, explore_item_id, operation_id, converted_at
         FROM explore_inbox_conversions LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let guard: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema
                        WHERE type = 'trigger' AND name = 'explore_items_keep_image')",
        [],
        |row| row.get(0),
    )?;
    if !guard {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

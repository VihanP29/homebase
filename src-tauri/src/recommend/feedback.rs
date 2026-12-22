//! Feedback and preferences. Everything here is read by every surface
//! (Free-Time, the rediscovery widget, the weekly-review hook), so a hide
//! or snooze made anywhere applies everywhere and survives restarts.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Category, EntityRef, EntityType, DAY_MS};
use crate::{AppError, ErrorCode, Result};

const MAX_REVISION: i64 = 9_007_199_254_740_991;
pub const MAX_SNOOZE_DAYS: u16 = 365;
pub const MAX_COOLDOWN_DAYS: u32 = 365;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    Shown,
    Started,
    SavedForLater,
    Experienced,
    Hidden,
    Snoozed,
    NoLongerRelevant,
}

impl FeedbackKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Started => "started",
            Self::SavedForLater => "saved_for_later",
            Self::Experienced => "experienced",
            Self::Hidden => "hidden",
            Self::Snoozed => "snoozed",
            Self::NoLongerRelevant => "no_longer_relevant",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [
            Self::Shown,
            Self::Started,
            Self::SavedForLater,
            Self::Experienced,
            Self::Hidden,
            Self::Snoozed,
            Self::NoLongerRelevant,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == value)
    }

    /// Kept by a history reset unless the user also clears dismissals.
    pub const fn is_dismissal(self) -> bool {
        matches!(
            self,
            Self::Experienced | Self::Hidden | Self::NoLongerRelevant
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    FreeTime,
    Rediscovery,
    WeeklyReview,
}

impl Surface {
    const fn as_str(self) -> &'static str {
        match self {
            Self::FreeTime => "free_time",
            Self::Rediscovery => "rediscovery",
            Self::WeeklyReview => "weekly_review",
        }
    }
}

/// How often forgotten items come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    Rarely,
    Sometimes,
    Often,
}

impl Frequency {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "rarely" => Some(Self::Rarely),
            "sometimes" => Some(Self::Sometimes),
            "often" => Some(Self::Often),
            _ => None,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Rarely => "rarely",
            Self::Sometimes => "sometimes",
            Self::Often => "often",
        }
    }

    /// Days an item must sit untouched before it counts as forgotten.
    pub const fn forgotten_days(self) -> i64 {
        match self {
            Self::Rarely => 60,
            Self::Sometimes => 30,
            Self::Often => 14,
        }
    }

    /// Forgotten items resurfaced at once (widget, weekly review).
    pub const fn resurface_count(self) -> u32 {
        match self {
            Self::Rarely => 1,
            Self::Sometimes => 3,
            Self::Often => 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationSettings {
    pub enabled: bool,
    pub frequency: Frequency,
    pub cooldown_days: u32,
    pub excluded_categories: Vec<Category>,
    pub history_reset_at: Option<i64>,
    /// Hidden, no-longer-relevant and experienced items.
    pub dismissed_count: u32,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsUpdate {
    pub expected_revision: i64,
    pub enabled: bool,
    pub frequency: Frequency,
    pub cooldown_days: u32,
    pub excluded_categories: Vec<Category>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeedbackInput {
    /// Client-generated; a retry with the same id is recorded once.
    pub id: String,
    pub entity: EntityRef,
    pub kind: FeedbackKind,
    pub surface: Surface,
    /// Required for `snoozed`: 1–365 days.
    #[serde(default)]
    pub snooze_days: Option<u16>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeedbackUndo {
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackResult {
    pub changed: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryReset {
    /// Also forget hidden, no-longer-relevant and experienced items.
    #[serde(default)]
    pub clear_dismissals: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetResult {
    pub removed: u32,
    pub settings: RecommendationSettings,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreInput {
    pub entity: EntityRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenItem {
    pub entity: EntityRef,
    /// None when the source was deleted.
    pub title: Option<String>,
    pub kind: FeedbackKind,
    pub at: i64,
}

/// One entity's feedback, folded from the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Exposure {
    pub dismissal: Option<FeedbackKind>,
    pub snoozed_until: Option<i64>,
    /// Last time it was passed over or saved for later.
    pub cooldown_from: Option<i64>,
    pub last_started_at: Option<i64>,
    pub shown: u32,
    pub saved_for_later: bool,
}

impl Exposure {
    fn fold(&mut self, kind: FeedbackKind, at: i64, snoozed_until: Option<i64>) {
        match kind {
            FeedbackKind::Shown => {
                self.shown += 1;
                self.cooldown_from = self.cooldown_from.max(Some(at));
            }
            FeedbackKind::SavedForLater => {
                self.saved_for_later = true;
                self.cooldown_from = self.cooldown_from.max(Some(at));
            }
            FeedbackKind::Started => self.last_started_at = self.last_started_at.max(Some(at)),
            FeedbackKind::Snoozed => self.snoozed_until = self.snoozed_until.max(snoozed_until),
            FeedbackKind::Experienced | FeedbackKind::Hidden | FeedbackKind::NoLongerRelevant => {
                self.dismissal.get_or_insert(kind);
            }
        }
    }
}

pub(crate) fn load_exposure(connection: &Connection) -> Result<HashMap<EntityRef, Exposure>> {
    let mut statement = connection.prepare(
        "SELECT entity_type, entity_id, kind, occurred_at, snoozed_until
         FROM recommendation_feedback ORDER BY occurred_at, id",
    )?;
    let mut rows = statement.query([])?;
    let mut exposure: HashMap<EntityRef, Exposure> = HashMap::new();
    while let Some(row) = rows.next()? {
        let (Some(entity_type), Some(kind)) = (
            EntityType::parse(&row.get::<_, String>(0)?),
            FeedbackKind::parse(&row.get::<_, String>(2)?),
        ) else {
            continue;
        };
        exposure
            .entry(EntityRef::new(entity_type, row.get::<_, String>(1)?))
            .or_default()
            .fold(kind, row.get(3)?, row.get(4)?);
    }
    Ok(exposure)
}

pub(crate) fn read_settings(connection: &Connection) -> Result<RecommendationSettings> {
    let (enabled, frequency, cooldown_days, history_reset_at, revision) = connection.query_row(
        "SELECT enabled, frequency, cooldown_days, history_reset_at, revision
         FROM recommendation_settings WHERE id = 1",
        [],
        |row| {
            Ok((
                row.get::<_, bool>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u32>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        },
    )?;
    let mut statement = connection
        .prepare("SELECT category FROM recommendation_excluded_categories ORDER BY category")?;
    let mut excluded_categories = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(|category| category.map(|value| Category::parse(&value)).transpose())
        .collect::<rusqlite::Result<Vec<_>>>()?;
    excluded_categories.sort();
    let dismissed_count: u32 = connection.query_row(
        "SELECT count(DISTINCT entity_type || ':' || entity_id) FROM recommendation_feedback
         WHERE kind IN ('experienced', 'hidden', 'no_longer_relevant')",
        [],
        |row| row.get(0),
    )?;
    Ok(RecommendationSettings {
        enabled,
        frequency: Frequency::parse(&frequency).ok_or(AppError::new(ErrorCode::Unexpected))?,
        cooldown_days,
        excluded_categories,
        history_reset_at,
        dismissed_count,
        revision,
    })
}

pub(crate) fn update_settings(
    transaction: &Transaction<'_>,
    update: &SettingsUpdate,
    now: i64,
) -> Result<(RecommendationSettings, bool)> {
    if !(1..=MAX_COOLDOWN_DAYS).contains(&update.cooldown_days) {
        return Err(AppError::validation("cooldownDays"));
    }
    let current = read_settings(transaction)?;
    if update.expected_revision != current.revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let mut excluded = update.excluded_categories.clone();
    excluded.sort();
    excluded.dedup();
    if current.enabled == update.enabled
        && current.frequency == update.frequency
        && current.cooldown_days == update.cooldown_days
        && current.excluded_categories == excluded
    {
        return Ok((current, false));
    }
    if current.revision >= MAX_REVISION {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    transaction.execute(
        "UPDATE recommendation_settings
         SET enabled = ?1, frequency = ?2, cooldown_days = ?3, updated_at = ?4, revision = revision + 1
         WHERE id = 1",
        params![
            update.enabled,
            update.frequency.as_str(),
            update.cooldown_days,
            now
        ],
    )?;
    transaction.execute("DELETE FROM recommendation_excluded_categories", [])?;
    for category in &excluded {
        transaction.execute(
            "INSERT INTO recommendation_excluded_categories (category, created_at) VALUES (?1, ?2)",
            params![category.as_str(), now],
        )?;
    }
    Ok((read_settings(transaction)?, true))
}

/// The source row's title, whatever its state; None when it is gone.
pub(crate) fn title(connection: &Connection, entity: &EntityRef) -> Result<Option<String>> {
    if entity.entity_type == EntityType::JournalEntry {
        return Ok(connection
            .query_row(
                "SELECT 'Journal entry · ' || local_date FROM journal_entries
             WHERE id=?1 AND allow_rediscovery=1 AND archived_at IS NULL",
                [&entity.entity_id],
                |row| row.get(0),
            )
            .optional()?);
    }
    let (table, column) = entity.entity_type.table();
    Ok(connection
        .query_row(
            &format!("SELECT {column} FROM {table} WHERE id = ?1"),
            params![entity.entity_id],
            |row| row.get(0),
        )
        .optional()?)
}

pub(crate) fn record(
    transaction: &Transaction<'_>,
    input: &FeedbackInput,
    now: i64,
) -> Result<FeedbackResult> {
    Uuid::parse_str(&input.id).map_err(|_| AppError::validation("id"))?;
    input.entity.validate()?;
    let snoozed_until = match (input.kind, input.snooze_days) {
        (FeedbackKind::Snoozed, Some(days)) if (1..=MAX_SNOOZE_DAYS).contains(&days) => {
            Some(now + i64::from(days) * DAY_MS)
        }
        (FeedbackKind::Snoozed, _) => return Err(AppError::validation("snoozeDays")),
        (_, Some(_)) => return Err(AppError::validation("snoozeDays")),
        (_, None) => None,
    };
    if let Some(existing) = transaction
        .query_row(
            "SELECT entity_type, entity_id, kind FROM recommendation_feedback WHERE id = ?1",
            params![input.id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?
    {
        // A retry is a no-op; reusing an id for something else is refused.
        return if existing
            == (
                input.entity.entity_type.as_str().to_owned(),
                input.entity.entity_id.clone(),
                input.kind.as_str().to_owned(),
            ) {
            Ok(FeedbackResult { changed: false })
        } else {
            Err(AppError::new(ErrorCode::Conflict))
        };
    }
    if title(transaction, &input.entity)?.is_none() {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    transaction.execute(
        "INSERT INTO recommendation_feedback (id, entity_type, entity_id, kind, surface, snoozed_until, occurred_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            input.id,
            input.entity.entity_type.as_str(),
            input.entity.entity_id,
            input.kind.as_str(),
            input.surface.as_str(),
            snoozed_until,
            now
        ],
    )?;
    Ok(FeedbackResult { changed: true })
}

/// Undo one feedback entry (the "Undo" after Hide or Snooze).
pub(crate) fn undo(transaction: &Transaction<'_>, undo: &FeedbackUndo) -> Result<FeedbackResult> {
    Uuid::parse_str(&undo.id).map_err(|_| AppError::validation("id"))?;
    let removed = transaction.execute(
        "DELETE FROM recommendation_feedback WHERE id = ?1",
        params![undo.id],
    )?;
    Ok(FeedbackResult {
        changed: removed > 0,
    })
}

/// Bring an item back: forget its dismissals and snoozes.
pub(crate) fn restore(
    transaction: &Transaction<'_>,
    input: &RestoreInput,
) -> Result<FeedbackResult> {
    input.entity.validate()?;
    let removed = transaction.execute(
        "DELETE FROM recommendation_feedback
         WHERE entity_type = ?1 AND entity_id = ?2
           AND kind IN ('experienced', 'hidden', 'no_longer_relevant', 'snoozed')",
        params![input.entity.entity_type.as_str(), input.entity.entity_id],
    )?;
    Ok(FeedbackResult {
        changed: removed > 0,
    })
}

/// Reset recommendation history. Dismissals stay unless the user asks.
pub(crate) fn reset(
    transaction: &Transaction<'_>,
    reset: &HistoryReset,
    now: i64,
) -> Result<ResetResult> {
    let removed = if reset.clear_dismissals {
        transaction.execute("DELETE FROM recommendation_feedback", [])?
    } else {
        transaction.execute(
            "DELETE FROM recommendation_feedback
             WHERE kind IN ('shown', 'started', 'saved_for_later', 'snoozed')",
            [],
        )?
    };
    transaction.execute(
        "UPDATE recommendation_settings
         SET history_reset_at = ?1, updated_at = ?1, revision = min(revision + 1, ?2) WHERE id = 1",
        params![now, MAX_REVISION],
    )?;
    Ok(ResetResult {
        removed: u32::try_from(removed).unwrap_or(u32::MAX),
        settings: read_settings(transaction)?,
    })
}

/// Dismissed items, newest first, for Settings → Recommendations.
pub(crate) fn hidden(connection: &Connection) -> Result<Vec<HiddenItem>> {
    let mut statement = connection.prepare(
        "SELECT entity_type, entity_id, kind, max(occurred_at) FROM recommendation_feedback
         WHERE kind IN ('experienced', 'hidden', 'no_longer_relevant')
         GROUP BY entity_type, entity_id ORDER BY max(occurred_at) DESC, entity_id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut items = Vec::with_capacity(rows.len());
    for (entity_type, entity_id, kind, at) in rows {
        let (Some(entity_type), Some(kind)) =
            (EntityType::parse(&entity_type), FeedbackKind::parse(&kind))
        else {
            continue;
        };
        let entity = EntityRef::new(entity_type, entity_id);
        items.push(HiddenItem {
            title: title(connection, &entity)?,
            entity,
            kind,
            at,
        });
    }
    Ok(items)
}

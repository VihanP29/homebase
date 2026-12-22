//! Recommendations: Free-Time Mode, forgotten-item resurfacing and the
//! weekly-review hook (owner: Agent M, migration `020_recommendations.sql`).
//!
//! - `candidates`: plain SQL over the 013–017 core rows: saved Explore items,
//!   unread or in-progress Library videos and articles, learning topics that
//!   are curious, queued or set to revisit later, and Someday or On hold
//!   projects. Nothing is copied; every read reflects the source tables.
//! - `score`: deterministic rule-based filtering and weighted scoring. Every
//!   suggestion carries human-readable reasons; no AI, no network.
//! - `feedback`: what the user did with a suggestion (shown, started, saved
//!   for later, experienced, hidden, snoozed, no longer relevant) and the
//!   preferences that apply on every surface: global disable, resurfacing
//!   frequency, cooldown, category exclusions and history reset.
//!
//! "Another suggestion" is stateless here: the caller passes the session's
//! seed and the items already passed over, so a session never repeats.
//! Unused leisure is never counted or framed as a failure.

mod candidates;
mod feedback;
mod score;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use feedback::{
    FeedbackInput, FeedbackKind, FeedbackResult, FeedbackUndo, HiddenItem, HistoryReset,
    RecommendationSettings, ResetResult, RestoreInput, SettingsUpdate, Surface,
};

use crate::{AppError, ErrorCode, Result};
use candidates::Candidate;
use feedback::Exposure;
use score::Scored;

pub(crate) const DAY_MS: i64 = 86_400_000;
/// Items passed over in one session that a request may carry.
pub const MAX_SKIPPED: usize = 500;
/// "Other ideas" shown beside the main suggestion.
pub const OTHER_IDEAS: usize = 3;
pub const MAX_RELATED: u32 = 10;
pub const MAX_REDISCOVERY: u32 = 60;
pub const MAX_LOCATION: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    ExploreItem,
    Resource,
    LearningTopic,
    Project,
    JournalEntry,
}

impl EntityType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExploreItem => "explore_item",
            Self::Resource => "resource",
            Self::LearningTopic => "learning_topic",
            Self::Project => "project",
            Self::JournalEntry => "journal_entry",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "explore_item" => Some(Self::ExploreItem),
            "resource" => Some(Self::Resource),
            "learning_topic" => Some(Self::LearningTopic),
            "project" => Some(Self::Project),
            "journal_entry" => Some(Self::JournalEntry),
            _ => None,
        }
    }

    /// The source table, for existence checks and titles.
    pub(crate) const fn table(self) -> (&'static str, &'static str) {
        match self {
            Self::ExploreItem => ("explore_items", "title"),
            Self::Resource => ("resources", "title"),
            Self::LearningTopic => ("learning_topics", "title"),
            Self::Project => ("projects", "name"),
            Self::JournalEntry => ("journal_entries", "title"),
        }
    }
}

/// A recommendable entity in its own module.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntityRef {
    pub entity_type: EntityType,
    pub entity_id: String,
}

impl EntityRef {
    pub fn new(entity_type: EntityType, entity_id: impl Into<String>) -> Self {
        Self {
            entity_type,
            entity_id: entity_id.into(),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        Uuid::parse_str(&self.entity_id)
            .map(|_| ())
            .map_err(|_| AppError::validation("entityId"))
    }
}

/// What a suggestion is, for exclusions and labels. Explore's categories,
/// with Library videos and articles sharing `video` and `article`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    MovieTv,
    Book,
    Podcast,
    Video,
    Article,
    Restaurant,
    Place,
    Travel,
    Hobby,
    Recipe,
    Interest,
    StartupIdea,
    Question,
    Inspiration,
    Try,
    Learning,
    Project,
    Journal,
}

impl Category {
    pub const ALL: [Category; 18] = [
        Self::MovieTv,
        Self::Book,
        Self::Podcast,
        Self::Video,
        Self::Article,
        Self::Restaurant,
        Self::Place,
        Self::Travel,
        Self::Hobby,
        Self::Recipe,
        Self::Interest,
        Self::StartupIdea,
        Self::Question,
        Self::Inspiration,
        Self::Try,
        Self::Learning,
        Self::Project,
        Self::Journal,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MovieTv => "movie_tv",
            Self::Book => "book",
            Self::Podcast => "podcast",
            Self::Video => "video",
            Self::Article => "article",
            Self::Restaurant => "restaurant",
            Self::Place => "place",
            Self::Travel => "travel",
            Self::Hobby => "hobby",
            Self::Recipe => "recipe",
            Self::Interest => "interest",
            Self::StartupIdea => "startup_idea",
            Self::Question => "question",
            Self::Inspiration => "inspiration",
            Self::Try => "try",
            Self::Learning => "learning",
            Self::Project => "project",
            Self::Journal => "journal",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.as_str() == value)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MovieTv => "Movie or show",
            Self::Book => "Book",
            Self::Podcast => "Podcast",
            Self::Video => "Video",
            Self::Article => "Article",
            Self::Restaurant => "Restaurant",
            Self::Place => "Place",
            Self::Travel => "Travel",
            Self::Hobby => "Hobby",
            Self::Recipe => "Recipe",
            Self::Interest => "Personal interest",
            Self::StartupIdea => "Startup idea",
            Self::Question => "Question",
            Self::Inspiration => "Inspiration",
            Self::Try => "Something to try",
            Self::Learning => "Learning topic",
            Self::Project => "Project idea",
            Self::Journal => "Journal entry",
        }
    }

    pub const fn activity(self) -> Activity {
        match self {
            Self::MovieTv | Self::Video => Activity::Watch,
            Self::Book | Self::Article => Activity::Read,
            Self::Podcast => Activity::Listen,
            Self::Restaurant | Self::Place | Self::Travel => Activity::GoOut,
            Self::Hobby | Self::Recipe | Self::Try | Self::Project => Activity::Make,
            Self::Interest
            | Self::StartupIdea
            | Self::Question
            | Self::Inspiration
            | Self::Journal => Activity::Reflect,
            Self::Learning => Activity::Learn,
        }
    }

    /// Rediscovery tabs.
    pub const fn group(self) -> Group {
        match self {
            Self::MovieTv | Self::Video | Self::Podcast => Group::Watch,
            Self::Book | Self::Article => Group::Read,
            Self::Restaurant | Self::Place | Self::Travel => Group::Places,
            Self::Learning => Group::Learning,
            _ => Group::Ideas,
        }
    }
}

/// "I want to…" in the context chooser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Watch,
    Read,
    Listen,
    Learn,
    GoOut,
    Make,
    Reflect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Watch,
    Read,
    Ideas,
    Places,
    Learning,
}

/// The available-time choices (PROJECT_BRIEF §12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeWindow {
    /// 5–15 minutes.
    Quick,
    /// 15–30 minutes.
    Short,
    /// 30–60 minutes.
    Hour,
    /// 1–2 hours.
    Long,
    /// An entire afternoon (2–5 hours).
    Afternoon,
}

impl TimeWindow {
    pub const ALL: [TimeWindow; 5] = [
        Self::Quick,
        Self::Short,
        Self::Hour,
        Self::Long,
        Self::Afternoon,
    ];

    /// Inclusive minutes.
    pub const fn bounds(self) -> (u32, u32) {
        match self {
            Self::Quick => (5, 15),
            Self::Short => (15, 30),
            Self::Hour => (30, 60),
            Self::Long => (60, 120),
            Self::Afternoon => (120, 300),
        }
    }

    /// "fits {phrase}".
    pub const fn phrase(self) -> &'static str {
        match self {
            Self::Quick => "a 15-minute break",
            Self::Short => "a 30-minute break",
            Self::Hour => "a free hour",
            Self::Long => "a couple of hours",
            Self::Afternoon => "an afternoon",
        }
    }

    /// Learning topics and projects can fill a window as a session.
    pub const fn session(self) -> Option<&'static str> {
        match self {
            Self::Quick => None,
            Self::Short => Some("a 30-minute session"),
            Self::Hour => Some("an hour-long session"),
            Self::Long => Some("a longer session"),
            Self::Afternoon => Some("an afternoon session"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Energy {
    Low,
    Medium,
    High,
}

impl Energy {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

/// Indoor or outdoor preference. An item may suit either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Indoor,
    Outdoor,
    Either,
}

/// Digital or physical activity. An item may suit either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Medium {
    Digital,
    Physical,
    Either,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Budget {
    Free,
    Low,
    Medium,
    Any,
}

impl Budget {
    /// Highest Explore `cost_level` (0 free … 3 high) the budget allows.
    pub const fn max_cost(self) -> u8 {
        match self {
            Self::Free => 0,
            Self::Low => 1,
            Self::Medium => 2,
            Self::Any => 3,
        }
    }
}

/// What the user chose in Free-Time Mode. Absent filters mean "any".
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FreeTimeContext {
    pub window: TimeWindow,
    #[serde(default)]
    pub energy: Option<Energy>,
    #[serde(default)]
    pub activity: Option<Activity>,
    /// `indoor` or `outdoor`; `either` means no preference.
    #[serde(default)]
    pub setting: Option<Setting>,
    /// `digital` or `physical`; `either` means no preference.
    #[serde(default)]
    pub medium: Option<Medium>,
    #[serde(default)]
    pub budget: Option<Budget>,
    #[serde(default)]
    pub location: Option<String>,
}

impl FreeTimeContext {
    pub fn new(window: TimeWindow) -> Self {
        Self {
            window,
            energy: None,
            activity: None,
            setting: None,
            medium: None,
            budget: None,
            location: None,
        }
    }

    fn validate(&self) -> Result<()> {
        if let Some(location) = &self.location {
            if location.chars().count() > MAX_LOCATION {
                return Err(AppError::validation("location"));
            }
        }
        Ok(())
    }

    /// The same window with every other filter relaxed.
    fn relaxed(&self) -> Self {
        Self::new(self.window)
    }

    fn with_window(&self, window: TimeWindow) -> Self {
        Self {
            window,
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestMode {
    /// Best match for the context.
    #[default]
    Best,
    /// "Surprise me": a seeded random pick from everything eligible.
    Surprise,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SuggestQuery {
    pub context: FreeTimeContext,
    /// The session's seed: equal scores order the same way all session.
    #[serde(default)]
    pub seed: u32,
    /// Suggestions already passed over this session; never repeated.
    #[serde(default)]
    pub skipped: Vec<EntityRef>,
    #[serde(default)]
    pub mode: SuggestMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonCode {
    Duration,
    Interest,
    Recency,
    State,
    SavedForLater,
    Energy,
    Setting,
    Medium,
    Budget,
    Location,
    Source,
    Related,
    Random,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    pub code: ReasonCode,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub entity: EntityRef,
    pub title: String,
    pub description: String,
    pub category: Category,
    pub category_label: &'static str,
    pub activity: Activity,
    pub group: Group,
    pub minutes: Option<u32>,
    pub location: Option<String>,
    pub url: Option<String>,
    pub cost_level: Option<u8>,
    pub saved_at: i64,
    pub last_seen_at: Option<i64>,
    pub score: i32,
    pub reasons: Vec<Reason>,
    /// The first reasons joined: "fits a 30-minute break · you rated it 4/5".
    pub why: String,
    /// The source row's revision, for archive from the rediscovery widget.
    pub revision: i64,
}

/// Why nothing fits, so the page can suggest something gentle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NothingFits {
    /// The shortest longer window with something in it.
    pub longer_window: Option<TimeWindow>,
    /// Relaxing energy, activity, setting, medium, budget or location helps.
    pub relax_filters: bool,
    /// Everything that fits was already shown this session.
    pub all_seen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionSet {
    pub enabled: bool,
    /// Anything eligible at all, before the context is applied.
    pub has_candidates: bool,
    pub primary: Option<Suggestion>,
    pub others: Vec<Suggestion>,
    /// Matches not yet shown this session, including the primary.
    pub remaining: u32,
    pub nothing_fits: Option<NothingFits>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RelatedQuery {
    pub entity: EntityRef,
    #[serde(default = "default_related")]
    pub limit: u32,
}

const fn default_related() -> u32 {
    3
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RediscoveryQuery {
    /// The whole forgotten list (the Rediscover view) instead of the
    /// frequency-limited few (widget, weekly review).
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rediscovery {
    pub enabled: bool,
    pub frequency: feedback::Frequency,
    pub items: Vec<Suggestion>,
    /// Forgotten items in all, before the frequency limit.
    pub total: u32,
}

/// Everything the engine needs for one read, loaded once.
struct Snapshot {
    settings: RecommendationSettings,
    candidates: Vec<Candidate>,
    exposure: HashMap<EntityRef, Exposure>,
}

impl Snapshot {
    fn load(connection: &Connection) -> Result<Self> {
        Ok(Self {
            settings: feedback::read_settings(connection)?,
            candidates: candidates::gather(connection)?,
            exposure: feedback::load_exposure(connection)?,
        })
    }

    fn exposure(&self, entity: &EntityRef) -> Exposure {
        self.exposure.get(entity).cloned().unwrap_or_default()
    }

    /// Candidates every surface may show: not dismissed, snoozed, cooling
    /// down or in an excluded category.
    fn eligible(&self, now: i64) -> impl Iterator<Item = (&Candidate, Exposure)> {
        self.candidates.iter().filter_map(move |candidate| {
            let exposure = self.exposure(&candidate.entity);
            score::blocked(candidate, &exposure, &self.settings, now)
                .is_none()
                .then_some((candidate, exposure))
        })
    }

    fn matches(&self, context: &FreeTimeContext, seed: u32, now: i64) -> Vec<Scored<'_>> {
        let mut scored: Vec<Scored> = self
            .eligible(now)
            .filter_map(|(candidate, exposure)| {
                score::free_time(candidate, &exposure, context, seed, now)
            })
            .collect();
        score::rank(&mut scored);
        scored
    }
}

/// Free-Time Mode: the best match for the context (or a seeded surprise),
/// a few other ideas and, when nothing fits, a gentle hint.
pub fn suggest(connection: &Connection, query: &SuggestQuery, now: i64) -> Result<SuggestionSet> {
    query.context.validate()?;
    if query.skipped.len() > MAX_SKIPPED {
        return Err(AppError::validation("skipped"));
    }
    query.skipped.iter().try_for_each(EntityRef::validate)?;
    let snapshot = Snapshot::load(connection)?;
    if !snapshot.settings.enabled {
        return Ok(SuggestionSet {
            enabled: false,
            has_candidates: false,
            primary: None,
            others: Vec::new(),
            remaining: 0,
            nothing_fits: None,
        });
    }
    let skipped: HashSet<&EntityRef> = query.skipped.iter().collect();
    let has_candidates = snapshot.eligible(now).next().is_some();
    let ranked = match query.mode {
        SuggestMode::Best => snapshot.matches(&query.context, query.seed, now),
        SuggestMode::Surprise => {
            let mut picks: Vec<Scored> = snapshot
                .eligible(now)
                .map(|(candidate, exposure)| score::surprise(candidate, &exposure, query.seed, now))
                .collect();
            score::rank(&mut picks);
            picks
        }
    };
    let total = ranked.len();
    let mut fresh = ranked
        .into_iter()
        .filter(|scored| !skipped.contains(&scored.candidate.entity))
        .map(|scored| scored.into_suggestion())
        .collect::<Vec<_>>();
    let remaining = u32::try_from(fresh.len()).unwrap_or(u32::MAX);
    let nothing_fits = (fresh.is_empty() && has_candidates)
        .then(|| nothing_fits(&snapshot, query, total > 0, now));
    let primary = (!fresh.is_empty()).then(|| fresh.remove(0));
    fresh.truncate(OTHER_IDEAS);
    Ok(SuggestionSet {
        enabled: true,
        has_candidates,
        primary,
        others: fresh,
        remaining,
        nothing_fits,
    })
}

fn nothing_fits(
    snapshot: &Snapshot,
    query: &SuggestQuery,
    any_matched: bool,
    now: i64,
) -> NothingFits {
    let context = &query.context;
    let fits = |context: &FreeTimeContext| !snapshot.matches(context, query.seed, now).is_empty();
    let longer_window = TimeWindow::ALL
        .into_iter()
        .filter(|window| *window > context.window)
        .find(|window| fits(&context.with_window(*window)));
    let relax_filters = query.mode == SuggestMode::Best
        && context.relaxed() != *context
        && fits(&context.relaxed());
    NothingFits {
        longer_window,
        relax_filters,
        all_seen: any_matched,
    }
}

/// Items related to one entity, through explicit links first (an Explore
/// item's resource, topic resources, project topics and resources), then
/// the same category or area. The entity itself is never included.
pub fn related(connection: &Connection, query: &RelatedQuery, now: i64) -> Result<Vec<Suggestion>> {
    query.entity.validate()?;
    if query.limit == 0 || query.limit > MAX_RELATED {
        return Err(AppError::validation("limit"));
    }
    let snapshot = Snapshot::load(connection)?;
    if !snapshot.settings.enabled {
        return Ok(Vec::new());
    }
    let links = candidates::links(connection, &query.entity)?;
    let target = snapshot
        .candidates
        .iter()
        .find(|candidate| candidate.entity == query.entity);
    let mut scored: Vec<Scored> = snapshot
        .eligible(now)
        .filter(|(candidate, _)| candidate.entity != query.entity)
        .filter_map(|(candidate, exposure)| {
            let link = links.get(&candidate.entity).map(String::as_str);
            score::related(candidate, &exposure, target, link, now)
        })
        .collect();
    score::rank(&mut scored);
    Ok(scored
        .into_iter()
        .take(query.limit as usize)
        .map(Scored::into_suggestion)
        .collect())
}

/// Forgotten items: eligible and untouched for the frequency's threshold.
pub fn rediscover(
    connection: &Connection,
    query: &RediscoveryQuery,
    now: i64,
) -> Result<Rediscovery> {
    let snapshot = Snapshot::load(connection)?;
    let frequency = snapshot.settings.frequency;
    if !snapshot.settings.enabled {
        return Ok(Rediscovery {
            enabled: false,
            frequency,
            items: Vec::new(),
            total: 0,
        });
    }
    let mut scored: Vec<Scored> = snapshot
        .eligible(now)
        .filter_map(|(candidate, exposure)| {
            score::forgotten(candidate, &exposure, frequency.forgotten_days(), now)
        })
        .collect();
    // Rediscovery favours the longest-forgotten among equal scores, so the
    // order is stable and explainable ("saved months ago") rather than hashed.
    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(a.candidate.saved_at.cmp(&b.candidate.saved_at))
            .then_with(|| a.candidate.entity.cmp(&b.candidate.entity))
    });
    let total = u32::try_from(scored.len()).unwrap_or(u32::MAX);
    let limit = if query.all {
        MAX_REDISCOVERY
    } else {
        frequency.resurface_count()
    };
    Ok(Rediscovery {
        enabled: true,
        frequency,
        items: scored
            .into_iter()
            .take(limit as usize)
            .map(Scored::into_suggestion)
            .collect(),
        total,
    })
}

/// Weekly Reset hook (M5): the few forgotten items worth a look this week,
/// honouring disable, frequency, exclusions, hides, snoozes and cooldown.
pub fn weekly_review_candidates(connection: &Connection, now: i64) -> Result<Vec<Suggestion>> {
    Ok(rediscover(connection, &RediscoveryQuery { all: false }, now)?.items)
}

pub fn settings(connection: &Connection) -> Result<RecommendationSettings> {
    feedback::read_settings(connection)
}

pub fn update_settings(
    connection: &mut Connection,
    update: SettingsUpdate,
    now: i64,
) -> Result<(RecommendationSettings, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = feedback::update_settings(&transaction, &update, now)?;
    transaction.commit()?;
    Ok(result)
}

pub fn record_feedback(
    connection: &mut Connection,
    input: FeedbackInput,
    now: i64,
) -> Result<FeedbackResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = feedback::record(&transaction, &input, now)?;
    transaction.commit()?;
    Ok(result)
}

pub fn undo_feedback(connection: &mut Connection, undo: FeedbackUndo) -> Result<FeedbackResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = feedback::undo(&transaction, &undo)?;
    transaction.commit()?;
    Ok(result)
}

pub fn reset_history(
    connection: &mut Connection,
    reset: HistoryReset,
    now: i64,
) -> Result<ResetResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = feedback::reset(&transaction, &reset, now)?;
    transaction.commit()?;
    Ok(result)
}

pub fn hidden(connection: &Connection) -> Result<Vec<HiddenItem>> {
    feedback::hidden(connection)
}

pub fn restore(connection: &mut Connection, input: RestoreInput) -> Result<FeedbackResult> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = feedback::restore(&transaction, &input)?;
    transaction.commit()?;
    Ok(result)
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, enabled, frequency, cooldown_days, history_reset_at, updated_at, revision
         FROM recommendation_settings LIMIT 0",
    )?;
    connection
        .prepare("SELECT category, created_at FROM recommendation_excluded_categories LIMIT 0")?;
    connection.prepare(
        "SELECT id, entity_type, entity_id, kind, surface, snoozed_until, occurred_at
         FROM recommendation_feedback LIMIT 0",
    )?;
    let row: i64 = connection.query_row(
        "SELECT count(*) FROM recommendation_settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    if row != 1 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

pub(crate) fn validate_journal_rediscovery(connection: &Connection) -> Result<()> {
    let triggers: u32 = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type='trigger'
         AND name IN ('journal_discard_recommendations_after_delete', 'journal_discard_recommendations_on_opt_out')",
        [], |row| row.get(0),
    )?;
    if triggers != 2 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

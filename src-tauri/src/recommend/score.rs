//! Deterministic, explainable rules. A context filter that an item clearly
//! fails removes it; anything unknown about an item never removes it but
//! earns no bonus. Points are integers, so equal inputs always rank equally,
//! and ties break by a seeded hash, then by entity.

use super::{
    candidates::{Candidate, SourceState},
    feedback::Exposure,
    Activity, Category, Energy, EntityType, FreeTimeContext, Medium, Reason, ReasonCode,
    RecommendationSettings, Setting, Suggestion, DAY_MS,
};

/// Reasons joined into `why`.
const WHY_REASONS: usize = 3;
/// An item saved this long ago, unseen, is worth mentioning.
const RECENCY_DAYS: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Block {
    Dismissed,
    Snoozed,
    CoolingDown,
    Excluded,
}

/// Why a candidate is kept off every surface, if it is.
pub(crate) fn blocked(
    candidate: &Candidate,
    exposure: &Exposure,
    settings: &RecommendationSettings,
    now: i64,
) -> Option<Block> {
    if exposure.dismissal.is_some() {
        Some(Block::Dismissed)
    } else if exposure.snoozed_until.is_some_and(|until| until > now) {
        Some(Block::Snoozed)
    } else if exposure
        .cooldown_from
        .is_some_and(|from| from + i64::from(settings.cooldown_days) * DAY_MS > now)
    {
        Some(Block::CoolingDown)
    } else if settings.excluded_categories.contains(&candidate.category) {
        Some(Block::Excluded)
    } else {
        None
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Scored<'a> {
    pub candidate: &'a Candidate,
    pub score: i32,
    pub tie: u64,
    pub reasons: Vec<Reason>,
}

impl Scored<'_> {
    pub(crate) fn into_suggestion(self) -> Suggestion {
        let candidate = self.candidate;
        let why = self
            .reasons
            .iter()
            .take(WHY_REASONS)
            .map(|reason| reason.text.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        Suggestion {
            entity: candidate.entity.clone(),
            title: candidate.title.clone(),
            description: candidate.description.clone(),
            category: candidate.category,
            category_label: candidate.category.label(),
            activity: candidate.category.activity(),
            group: candidate.category.group(),
            minutes: candidate.minutes,
            location: candidate.location.clone(),
            url: candidate.url.clone(),
            cost_level: candidate.cost_level,
            saved_at: candidate.saved_at,
            last_seen_at: candidate.last_seen_at,
            score: self.score,
            why,
            reasons: self.reasons,
            revision: candidate.revision,
        }
    }
}

/// Highest score first; equal scores by the seeded hash, then by entity.
pub(crate) fn rank(scored: &mut [Scored<'_>]) {
    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(a.tie.cmp(&b.tie))
            .then_with(|| a.candidate.entity.cmp(&b.candidate.entity))
    });
}

/// FNV-1a over the seed and the entity: stable across runs and platforms.
pub(crate) fn tie(seed: u32, entity_type: EntityType, entity_id: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let bytes = seed
        .to_le_bytes()
        .into_iter()
        .chain(entity_type.as_str().bytes())
        .chain(entity_id.bytes());
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

struct Builder {
    score: i32,
    reasons: Vec<(i32, Reason)>,
}

impl Builder {
    fn new() -> Self {
        Self {
            score: 0,
            reasons: Vec::new(),
        }
    }

    fn add(&mut self, points: i32) {
        self.score += points;
    }

    /// Points with a reason. Reasons order by points, ties by insertion.
    fn because(&mut self, points: i32, code: ReasonCode, text: impl Into<String>) {
        self.score += points;
        self.reasons.push((
            points,
            Reason {
                code,
                text: text.into(),
            },
        ));
    }

    fn finish<'a>(
        mut self,
        candidate: &'a Candidate,
        seed: u32,
        lead: Option<ReasonCode>,
    ) -> Scored<'a> {
        // A stable sort keeps insertion order for equal points; the lead
        // reason (the time fit in Free-Time, the source in Rediscover)
        // always comes first.
        self.reasons.sort_by(|(a, first), (b, second)| {
            let lead_a = Some(first.code) == lead;
            let lead_b = Some(second.code) == lead;
            lead_b.cmp(&lead_a).then(b.cmp(a))
        });
        Scored {
            candidate,
            score: self.score,
            tie: tie(
                seed,
                candidate.entity.entity_type,
                &candidate.entity.entity_id,
            ),
            reasons: self.reasons.into_iter().map(|(_, reason)| reason).collect(),
        }
    }
}

/// "today", "3 days ago", "6 weeks ago", "3 months ago".
pub(crate) fn ago(days: i64) -> String {
    match days {
        i64::MIN..=0 => "today".into(),
        1 => "yesterday".into(),
        2..=13 => format!("{days} days ago"),
        14..=59 => format!("{} weeks ago", days / 7),
        60..=364 => format!("{} months ago", days / 30),
        _ => "over a year ago".into(),
    }
}

fn days_between(earlier: i64, now: i64) -> i64 {
    (now - earlier).max(0) / DAY_MS
}

fn seen_verb(candidate: &Candidate) -> &'static str {
    match candidate.entity.entity_type {
        EntityType::LearningTopic => "last studied",
        EntityType::Project => "last worked on",
        _ => "last opened",
    }
}

fn unseen(candidate: &Candidate) -> &'static str {
    match (candidate.entity.entity_type, candidate.category.activity()) {
        (EntityType::Resource, Activity::Watch) => "not watched yet",
        (EntityType::Resource, Activity::Read) => "not read yet",
        _ => "not seen since",
    }
}

/// Days since saved, and whether it was seen since.
fn recency(builder: &mut Builder, candidate: &Candidate, now: i64) {
    let saved_days = days_between(candidate.saved_at, now);
    let touched = candidate
        .last_seen_at
        .unwrap_or(candidate.saved_at)
        .max(candidate.saved_at);
    let quiet_days = days_between(touched, now);
    let points = i32::try_from((quiet_days / 7).min(12) * 2).unwrap_or(24);
    if saved_days < RECENCY_DAYS {
        builder.add(points);
        return;
    }
    let text = match candidate.last_seen_at {
        None => format!("saved {}, {}", ago(saved_days), unseen(candidate)),
        Some(_) if quiet_days >= 14 => {
            format!(
                "saved {}, {} {}",
                ago(saved_days),
                seen_verb(candidate),
                ago(quiet_days)
            )
        }
        Some(_) => {
            builder.add(points);
            return;
        }
    };
    builder.because(points.max(1), ReasonCode::Recency, text);
}

fn interest(builder: &mut Builder, candidate: &Candidate) {
    match candidate.interest {
        Some(level) => {
            let points = i32::from(level) * 6;
            if level >= 3 {
                builder.because(
                    points,
                    ReasonCode::Interest,
                    format!("you rated it {level}/5"),
                );
            } else {
                builder.add(points);
            }
        }
        None => builder.add(10),
    }
}

fn state(builder: &mut Builder, candidate: &Candidate) {
    match candidate.state {
        SourceState::InProgress => builder.because(8, ReasonCode::State, "you already started it"),
        SourceState::RevisitLater => {
            builder.because(8, ReasonCode::State, "you marked it to revisit")
        }
        SourceState::Queued => builder.because(6, ReasonCode::State, "it’s in your learning queue"),
        SourceState::Curious => {
            builder.because(3, ReasonCode::State, "something you were curious about")
        }
        SourceState::Someday | SourceState::OnHold => builder.add(2),
        SourceState::Saved | SourceState::Unread => {}
    }
}

/// Previous exposure: passed over before ranks a little lower; saved for
/// later (once the cooldown is over) a little higher.
fn exposure(builder: &mut Builder, exposure: &Exposure) {
    let shown = i32::try_from(exposure.shown.min(3)).unwrap_or(3);
    builder.add(-6 * shown);
    if exposure.saved_for_later {
        builder.because(6, ReasonCode::SavedForLater, "you saved it for later");
    }
}

const fn energy_word(energy: Energy) -> &'static str {
    match energy {
        Energy::Low => "suits a low-energy moment",
        Energy::Medium => "suits your energy",
        Energy::High => "good for when you have energy",
    }
}

/// Free-Time Mode: None when the context rules the item out.
pub(crate) fn free_time<'a>(
    candidate: &'a Candidate,
    feedback: &Exposure,
    context: &FreeTimeContext,
    seed: u32,
    now: i64,
) -> Option<Scored<'a>> {
    let mut builder = Builder::new();
    let (low, high) = context.window.bounds();

    // Duration: a known length longer than the window never fits.
    match candidate.minutes {
        Some(minutes) if minutes <= high => {
            if minutes >= low {
                builder.because(
                    30,
                    ReasonCode::Duration,
                    format!("fits {}", context.window.phrase()),
                );
            } else {
                builder.because(
                    15,
                    ReasonCode::Duration,
                    format!(
                        "a quick {minutes} minutes, well within {}",
                        context.window.phrase()
                    ),
                );
            }
        }
        _ if candidate.session => {
            let session = context.window.session()?;
            builder.because(20, ReasonCode::Duration, format!("room for {session}"));
        }
        Some(_) => return None,
        // Unknown length: still offered (unknowns never exclude), ranked
        // below items known to fit, and said so plainly.
        None => builder.because(
            5,
            ReasonCode::Duration,
            format!(
                "no time estimate yet, so check it fits {}",
                context.window.phrase()
            ),
        ),
    }

    if let Some(activity) = context.activity {
        if candidate.category.activity() != activity {
            return None;
        }
    }

    if let Some(wanted) = context.energy {
        match candidate.energy {
            Some(energy) if energy > wanted => return None,
            Some(energy) if energy == wanted => {
                builder.because(10, ReasonCode::Energy, energy_word(energy))
            }
            Some(_) => builder.add(4),
            None => {}
        }
    }

    match (context.setting, candidate.setting) {
        (Some(Setting::Either) | None, _) | (_, None) => {}
        (Some(_), Some(Setting::Either)) => builder.add(4),
        (Some(wanted), Some(setting)) if wanted == setting => builder.because(
            8,
            ReasonCode::Setting,
            if setting == Setting::Outdoor {
                "gets you outside"
            } else {
                "something for indoors"
            },
        ),
        (Some(_), Some(_)) => return None,
    }

    match (context.medium, candidate.medium) {
        (Some(Medium::Either) | None, _) | (_, None) => {}
        (Some(_), Some(Medium::Either)) => builder.add(4),
        (Some(wanted), Some(medium)) if wanted == medium => builder.because(
            8,
            ReasonCode::Medium,
            if medium == Medium::Physical {
                "away from screens"
            } else {
                "something on screen"
            },
        ),
        (Some(_), Some(_)) => return None,
    }

    if let (Some(budget), Some(cost)) = (context.budget, candidate.cost_level) {
        if cost > budget.max_cost() {
            return None;
        }
        if cost == 0 && budget.max_cost() < 3 {
            builder.because(4, ReasonCode::Budget, "free");
        } else {
            builder.add(4);
        }
    }

    let wanted_place = context
        .location
        .as_deref()
        .map(str::trim)
        .filter(|place| !place.is_empty());
    if let (Some(wanted), Some(place)) = (wanted_place, candidate.location.as_deref()) {
        let (wanted_lower, place_lower) = (wanted.to_lowercase(), place.to_lowercase());
        if !place_lower.contains(&wanted_lower) && !wanted_lower.contains(&place_lower) {
            return None;
        }
        builder.because(6, ReasonCode::Location, format!("near {}", place.trim()));
    }

    interest(&mut builder, candidate);
    recency(&mut builder, candidate, now);
    state(&mut builder, candidate);
    exposure(&mut builder, feedback);
    Some(builder.finish(candidate, seed, Some(ReasonCode::Duration)))
}

/// "Surprise me": ranked by the seed alone, still honouring feedback.
pub(crate) fn surprise<'a>(
    candidate: &'a Candidate,
    feedback: &Exposure,
    seed: u32,
    now: i64,
) -> Scored<'a> {
    let mut builder = Builder::new();
    builder.because(
        0,
        ReasonCode::Random,
        "a random pick from what you’ve saved",
    );
    if let Some(level) = candidate.interest.filter(|level| *level >= 3) {
        builder.because(0, ReasonCode::Interest, format!("you rated it {level}/5"));
    }
    let mut detail = Builder::new();
    recency(&mut detail, candidate, now);
    state(&mut detail, candidate);
    exposure(&mut detail, feedback);
    for (_, reason) in detail.reasons {
        builder.because(0, reason.code, reason.text);
    }
    builder.finish(candidate, seed, Some(ReasonCode::Random))
}

/// The lead reason for a forgotten item, by source.
fn source_reason(candidate: &Candidate) -> &'static str {
    match (candidate.state, candidate.category) {
        (SourceState::RevisitLater, _) => "a paused topic you may want to revisit",
        (SourceState::Curious, _) => "something you were curious about",
        (SourceState::Queued, _) => "still waiting in your learning queue",
        (SourceState::Someday, _) => "an older idea in your project backlog",
        (SourceState::OnHold, _) => "a project you put on hold",
        (SourceState::InProgress, _) => "you started it and can pick it up again",
        (SourceState::Unread, Category::Video) => "a video you saved to watch",
        (SourceState::Unread, _) => "an article you saved to read",
        (_, Category::Restaurant | Category::Place | Category::Travel) => {
            "somewhere you wanted to go"
        }
        (_, Category::Journal) => "a journal entry you chose to revisit",
        (_, Category::Interest | Category::Hobby) => "you marked this as a personal interest",
        (_, Category::Try | Category::Recipe) => "something you wanted to try",
        _ => "something you saved to explore",
    }
}

/// Rediscovery: untouched for `forgotten_days` (saved, seen or started).
pub(crate) fn forgotten<'a>(
    candidate: &'a Candidate,
    feedback: &Exposure,
    forgotten_days: i64,
    now: i64,
) -> Option<Scored<'a>> {
    let touched = [
        Some(candidate.saved_at),
        candidate.last_seen_at,
        feedback.last_started_at,
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(candidate.saved_at);
    if days_between(touched, now) < forgotten_days {
        return None;
    }
    let mut builder = Builder::new();
    builder.because(0, ReasonCode::Source, source_reason(candidate));
    interest(&mut builder, candidate);
    recency(&mut builder, candidate, now);
    let mut detail = Builder::new();
    state(&mut detail, candidate);
    builder.add(detail.score);
    exposure(&mut builder, feedback);
    Some(builder.finish(candidate, 0, Some(ReasonCode::Source)))
}

/// Related discovery: explicit links first, then the same category or area.
pub(crate) fn related<'a>(
    candidate: &'a Candidate,
    feedback: &Exposure,
    target: Option<&Candidate>,
    link: Option<&str>,
    now: i64,
) -> Option<Scored<'a>> {
    let mut builder = Builder::new();
    if let Some(link) = link {
        builder.because(100, ReasonCode::Related, link);
    } else {
        let target = target?;
        if target.category == candidate.category && candidate.category != Category::Learning {
            builder.because(
                40,
                ReasonCode::Related,
                format!("also a {}", candidate.category.label().to_lowercase()),
            );
        } else if !target.topic_category.is_empty()
            && target.topic_category == candidate.topic_category
        {
            builder.because(
                40,
                ReasonCode::Related,
                format!("also about {}", candidate.topic_category),
            );
        } else if target.area_id.is_some() && target.area_id == candidate.area_id {
            builder.because(
                30,
                ReasonCode::Related,
                format!("same area as “{}”", target.title),
            );
        } else {
            return None;
        }
    }
    interest(&mut builder, candidate);
    recency(&mut builder, candidate, now);
    exposure(&mut builder, feedback);
    Some(builder.finish(candidate, 0, Some(ReasonCode::Related)))
}

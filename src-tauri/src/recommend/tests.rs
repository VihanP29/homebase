//! Every rule, on isolated temporary profiles with synthetic rows.

use rusqlite::{params, Connection};
use uuid::Uuid;

use super::{
    feedback::{
        FeedbackInput, FeedbackKind, FeedbackUndo, Frequency, HistoryReset, RestoreInput,
        SettingsUpdate, Surface,
    },
    score, *,
};
use crate::db::Profile;

const NOW: i64 = 1_800_000_000_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn days_ago(days: i64) -> i64 {
    NOW - days * DAY_MS
}

fn setup() -> (tempfile::TempDir, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let connection = profile.open().unwrap();
    drop(profile);
    (temp, connection)
}

#[derive(Default)]
struct Item<'a> {
    category: &'a str,
    minutes: Option<i64>,
    interest: Option<i64>,
    cost: Option<i64>,
    location: Option<&'a str>,
    setting: Option<&'a str>,
    medium: Option<&'a str>,
    energy: Option<&'a str>,
    saved_days: i64,
    viewed_days: Option<i64>,
    resource_id: Option<&'a str>,
}

fn explore(db: &Connection, title: &str, item: Item<'_>) -> EntityRef {
    let id = id();
    db.execute(
        "INSERT INTO explore_items (id, title, category, estimated_minutes, interest_level, cost_level, location,
             setting, medium, energy, last_viewed_at, resource_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        params![
            id,
            title,
            if item.category.is_empty() { "video" } else { item.category },
            item.minutes,
            item.interest,
            item.cost,
            item.location,
            item.setting,
            item.medium,
            item.energy,
            item.viewed_days.map(days_ago),
            item.resource_id,
            days_ago(item.saved_days)
        ],
    )
    .unwrap();
    EntityRef::new(EntityType::ExploreItem, id)
}

fn resource(
    db: &Connection,
    title: &str,
    content_type: &str,
    status: &str,
    saved_days: i64,
) -> EntityRef {
    let id = id();
    let url = format!("https://example.com/{id}");
    db.execute(
        "INSERT INTO resources (id, kind, title, url, normalized_url, content_type, reading_status, created_at, updated_at)
         VALUES (?1, 'link', ?2, ?3, ?3, ?4, ?5, ?6, ?6)",
        params![id, title, url, content_type, status, days_ago(saved_days)],
    )
    .unwrap();
    EntityRef::new(EntityType::Resource, id)
}

fn topic(
    db: &Connection,
    title: &str,
    state: &str,
    minutes: Option<i64>,
    saved_days: i64,
) -> EntityRef {
    let id = id();
    db.execute(
        "INSERT INTO learning_topics (id, title, state, estimated_minutes, category, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'databases', ?5, ?5)",
        params![id, title, state, minutes, days_ago(saved_days)],
    )
    .unwrap();
    EntityRef::new(EntityType::LearningTopic, id)
}

fn project(db: &Connection, name: &str, status: &str, saved_days: i64) -> EntityRef {
    let (id, board) = (id(), id());
    db.execute(
        "INSERT INTO boards (id, title, kind, created_at, updated_at) VALUES (?1, ?2, 'project', 1, 1)",
        params![board, name],
    )
    .unwrap();
    db.execute(
        "INSERT INTO projects (id, name, status, board_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, name, status, board, days_ago(saved_days)],
    )
    .unwrap();
    EntityRef::new(EntityType::Project, id)
}

fn context(window: TimeWindow) -> FreeTimeContext {
    FreeTimeContext::new(window)
}

fn query(context: FreeTimeContext) -> SuggestQuery {
    SuggestQuery {
        context,
        seed: 7,
        skipped: Vec::new(),
        mode: SuggestMode::Best,
    }
}

fn titles(set: &SuggestionSet) -> Vec<String> {
    set.primary
        .iter()
        .chain(set.others.iter())
        .map(|item| item.title.clone())
        .collect()
}

fn all_matches(db: &Connection, context: FreeTimeContext) -> Vec<String> {
    let mut seen = Vec::new();
    let mut skipped = Vec::new();
    loop {
        let set = suggest(
            db,
            &SuggestQuery {
                context: context.clone(),
                seed: 7,
                skipped: skipped.clone(),
                mode: SuggestMode::Best,
            },
            NOW,
        )
        .unwrap();
        let Some(primary) = set.primary else { break };
        seen.push(primary.title.clone());
        skipped.push(primary.entity);
    }
    seen
}

fn feedback(db: &mut Connection, entity: &EntityRef, kind: FeedbackKind, now: i64) -> String {
    let feedback_id = id();
    let result = record_feedback(
        db,
        FeedbackInput {
            id: feedback_id.clone(),
            entity: entity.clone(),
            kind,
            surface: Surface::FreeTime,
            snooze_days: (kind == FeedbackKind::Snoozed).then_some(7),
        },
        now,
    )
    .unwrap();
    assert!(result.changed);
    feedback_id
}

fn update(db: &mut Connection, change: impl FnOnce(&mut SettingsUpdate)) -> RecommendationSettings {
    let current = settings(db).unwrap();
    let mut next = SettingsUpdate {
        expected_revision: current.revision,
        enabled: current.enabled,
        frequency: current.frequency,
        cooldown_days: current.cooldown_days,
        excluded_categories: current.excluded_categories,
    };
    change(&mut next);
    update_settings(db, next, NOW).unwrap().0
}

#[test]
fn duration_must_fit_the_window() {
    let (_temp, db) = setup();
    explore(
        &db,
        "Short video",
        Item {
            minutes: Some(24),
            ..Item::default()
        },
    );
    explore(
        &db,
        "Tiny clip",
        Item {
            minutes: Some(8),
            ..Item::default()
        },
    );
    explore(
        &db,
        "Long film",
        Item {
            category: "movie_tv",
            minutes: Some(110),
            ..Item::default()
        },
    );
    explore(&db, "Unknown length", Item::default());
    let fits = all_matches(&db, context(TimeWindow::Short));
    assert!(fits.contains(&"Short video".into()));
    assert!(fits.contains(&"Tiny clip".into()));
    assert!(fits.contains(&"Unknown length".into()));
    assert!(!fits.contains(&"Long film".into()));
    // In-window beats shorter beats unknown.
    assert_eq!(fits[..3], ["Short video", "Tiny clip", "Unknown length"]);
    // An unknown length is offered with a plain time reason, never silently.
    let unknown = suggest(&db, &query(context(TimeWindow::Short)), NOW)
        .unwrap()
        .others
        .into_iter()
        .find(|item| item.title == "Unknown length")
        .expect("offered");
    assert!(unknown.minutes.is_none());
    assert!(
        unknown.why.starts_with("no time estimate yet"),
        "{}",
        unknown.why
    );
    assert!(all_matches(&db, context(TimeWindow::Long)).contains(&"Long film".into()));
}

#[test]
fn topics_and_projects_fit_as_sessions_but_not_in_a_quick_break() {
    let (_temp, db) = setup();
    topic(&db, "Vector databases", "queued", Some(600), 3);
    topic(&db, "Short topic", "curious", Some(20), 3);
    project(&db, "Garden planner", "someday", 3);
    project(&db, "Active project", "active", 3);
    let short = all_matches(&db, context(TimeWindow::Short));
    assert!(short.contains(&"Vector databases".into()));
    assert!(short.contains(&"Garden planner".into()));
    assert!(!short.contains(&"Active project".into()));
    let quick = all_matches(&db, context(TimeWindow::Quick));
    assert!(!quick.contains(&"Vector databases".into()));
    assert!(!quick.contains(&"Garden planner".into()));
    let set = suggest(&db, &query(context(TimeWindow::Hour)), NOW).unwrap();
    let topic = titles(&set);
    assert!(topic.contains(&"Short topic".into()));
}

#[test]
fn each_context_filter_removes_clear_mismatches_only() {
    let (_temp, db) = setup();
    explore(
        &db,
        "Hike",
        Item {
            category: "place",
            minutes: Some(25),
            setting: Some("outdoor"),
            medium: Some("physical"),
            energy: Some("high"),
            cost: Some(0),
            location: Some("Brooklyn"),
            ..Item::default()
        },
    );
    explore(
        &db,
        "Cafe",
        Item {
            category: "restaurant",
            minutes: Some(25),
            setting: Some("indoor"),
            cost: Some(2),
            location: Some("Paris"),
            ..Item::default()
        },
    );
    explore(
        &db,
        "Sketching",
        Item {
            category: "hobby",
            minutes: Some(25),
            energy: Some("low"),
            ..Item::default()
        },
    );
    explore(
        &db,
        "Documentary",
        Item {
            category: "video",
            minutes: Some(25),
            ..Item::default()
        },
    );

    let mut low = context(TimeWindow::Short);
    low.energy = Some(Energy::Low);
    let fits = all_matches(&db, low);
    assert!(!fits.contains(&"Hike".into()), "too much energy");
    assert!(fits.contains(&"Sketching".into()) && fits.contains(&"Cafe".into()));

    let mut outdoor = context(TimeWindow::Short);
    outdoor.setting = Some(Setting::Outdoor);
    let fits = all_matches(&db, outdoor);
    assert!(fits.contains(&"Hike".into()) && !fits.contains(&"Cafe".into()));
    assert!(fits.contains(&"Sketching".into()), "unknown setting passes");

    let mut physical = context(TimeWindow::Short);
    physical.medium = Some(Medium::Physical);
    let fits = all_matches(&db, physical);
    assert!(
        fits.contains(&"Hike".into()) && !fits.contains(&"Documentary".into()),
        "screen media default to digital"
    );

    let mut free = context(TimeWindow::Short);
    free.budget = Some(Budget::Free);
    let fits = all_matches(&db, free);
    assert!(fits.contains(&"Hike".into()) && !fits.contains(&"Cafe".into()));

    let mut watch = context(TimeWindow::Short);
    watch.activity = Some(Activity::Watch);
    assert_eq!(all_matches(&db, watch), ["Documentary"]);

    let mut near = context(TimeWindow::Short);
    near.location = Some(" brooklyn ".into());
    let fits = all_matches(&db, near);
    assert!(fits.contains(&"Hike".into()) && !fits.contains(&"Cafe".into()));
    assert!(fits.contains(&"Documentary".into()), "no location passes");

    let mut either = context(TimeWindow::Short);
    either.setting = Some(Setting::Either);
    either.medium = Some(Medium::Either);
    either.budget = Some(Budget::Any);
    assert_eq!(all_matches(&db, either).len(), 4);
}

#[test]
fn scoring_orders_by_points_then_seeded_hash_then_entity() {
    let (_temp, db) = setup();
    explore(
        &db,
        "Loved",
        Item {
            minutes: Some(20),
            interest: Some(5),
            ..Item::default()
        },
    );
    explore(
        &db,
        "Liked",
        Item {
            minutes: Some(20),
            interest: Some(3),
            ..Item::default()
        },
    );
    for n in 0..4 {
        explore(
            &db,
            &format!("Twin {n}"),
            Item {
                minutes: Some(20),
                interest: Some(1),
                ..Item::default()
            },
        );
    }
    let first = all_matches(&db, context(TimeWindow::Short));
    assert_eq!(first[..2], ["Loved", "Liked"]);
    // Deterministic: the same seed gives the same order every time.
    assert_eq!(first, all_matches(&db, context(TimeWindow::Short)));

    // Ties follow the seeded hash; a different seed may reorder only ties.
    let candidates = candidates::gather(&db).unwrap();
    let mut twins: Vec<_> = candidates
        .iter()
        .filter(|c| c.title.starts_with("Twin"))
        .collect();
    twins.sort_by_key(|c| score::tie(7, c.entity.entity_type, &c.entity.entity_id));
    let expected: Vec<String> = twins.iter().map(|c| c.title.clone()).collect();
    assert_eq!(first[2..], expected[..]);
    assert_eq!(
        score::tie(7, EntityType::Project, "a"),
        score::tie(7, EntityType::Project, "a"),
        "stable hash"
    );
    assert_ne!(
        score::tie(7, EntityType::Project, "a"),
        score::tie(8, EntityType::Project, "a")
    );
}

#[test]
fn explanations_name_the_reasons() {
    let (_temp, db) = setup();
    explore(
        &db,
        "Database talk",
        Item {
            minutes: Some(24),
            interest: Some(4),
            saved_days: 95,
            ..Item::default()
        },
    );
    let set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
    let primary = set.primary.unwrap();
    assert_eq!(
        primary.why,
        "fits a 30-minute break · you rated it 4/5 · saved 3 months ago, not seen since"
    );
    assert_eq!(primary.reasons[0].code, ReasonCode::Duration);

    let (_temp, db) = setup();
    resource(&db, "Unread article", "article", "unread", 42);
    topic(&db, "Paused topic", "revisit_later", None, 20);
    let mut set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
    let mut items = vec![set.primary.take().unwrap()];
    items.extend(set.others);
    let article = items.iter().find(|i| i.title == "Unread article").unwrap();
    assert!(
        article.why.contains("saved 6 weeks ago, not read yet"),
        "{}",
        article.why
    );
    let topic = items.iter().find(|i| i.title == "Paused topic").unwrap();
    assert!(
        topic.why.starts_with("room for a 30-minute session"),
        "{}",
        topic.why
    );
    assert!(
        topic.why.contains("you marked it to revisit"),
        "{}",
        topic.why
    );
    assert!(!items
        .iter()
        .any(|i| i.why.contains("fail") || i.why.contains("overdue") || i.why.contains("missed")));
}

#[test]
fn ages_read_naturally() {
    assert_eq!(score::ago(0), "today");
    assert_eq!(score::ago(1), "yesterday");
    assert_eq!(score::ago(5), "5 days ago");
    assert_eq!(score::ago(42), "6 weeks ago");
    assert_eq!(score::ago(95), "3 months ago");
    assert_eq!(score::ago(400), "over a year ago");
}

#[test]
fn excluded_categories_apply_to_every_source_and_surface() {
    let (_temp, mut db) = setup();
    explore(
        &db,
        "Explore video",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    resource(&db, "Library video", "video", "unread", 90);
    resource(&db, "Library article", "article", "unread", 90);
    update(&mut db, |next| {
        next.excluded_categories = vec![Category::Video, Category::Video]
    });
    assert_eq!(
        settings(&db).unwrap().excluded_categories,
        [Category::Video]
    );
    assert_eq!(
        all_matches(&db, context(TimeWindow::Short)),
        ["Library article"]
    );
    let forgotten = rediscover(&db, &RediscoveryQuery { all: true }, NOW).unwrap();
    assert_eq!(forgotten.items.len(), 1);
    assert_eq!(weekly_review_candidates(&db, NOW).unwrap().len(), 1);
}

#[test]
fn hide_snooze_cooldown_and_no_longer_relevant_apply_everywhere() {
    let (_temp, mut db) = setup();
    let hidden = explore(
        &db,
        "Hidden",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    let snoozed = explore(
        &db,
        "Snoozed",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    let passed = explore(
        &db,
        "Passed",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    let stale = explore(
        &db,
        "Stale",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    let later = explore(
        &db,
        "Later",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    let done = explore(
        &db,
        "Done",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    explore(
        &db,
        "Kept",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    feedback(&mut db, &hidden, FeedbackKind::Hidden, NOW - 1000);
    feedback(&mut db, &snoozed, FeedbackKind::Snoozed, NOW - 1000);
    feedback(&mut db, &passed, FeedbackKind::Shown, NOW - 1000);
    feedback(&mut db, &stale, FeedbackKind::NoLongerRelevant, NOW - 1000);
    feedback(&mut db, &later, FeedbackKind::SavedForLater, NOW - 1000);
    feedback(&mut db, &done, FeedbackKind::Experienced, NOW - 1000);

    assert_eq!(all_matches(&db, context(TimeWindow::Short)), ["Kept"]);
    let forgotten = rediscover(&db, &RediscoveryQuery { all: true }, NOW).unwrap();
    assert_eq!(
        forgotten
            .items
            .iter()
            .map(|i| i.title.as_str())
            .collect::<Vec<_>>(),
        ["Kept"]
    );
    assert_eq!(weekly_review_candidates(&db, NOW).unwrap().len(), 1);

    // After a week the snooze and the cooldown end; dismissals stay.
    let later_now = NOW + 8 * DAY_MS;
    let set = suggest(&db, &query(context(TimeWindow::Short)), later_now).unwrap();
    let mut back = titles(&set);
    back.sort();
    assert_eq!(back, ["Kept", "Later", "Passed", "Snoozed"]);
    // Saved for later ranks above passed over.
    let order = set.primary.unwrap();
    assert_eq!(order.title, "Later");
    assert!(order.why.contains("you saved it for later"));

    // A longer cooldown keeps the passed-over item away longer.
    update(&mut db, |next| next.cooldown_days = 30);
    let set = suggest(&db, &query(context(TimeWindow::Short)), later_now).unwrap();
    assert!(!titles(&set).contains(&"Passed".into()));
}

#[test]
fn feedback_is_validated_idempotent_and_undoable() {
    let (_temp, mut db) = setup();
    let item = explore(
        &db,
        "Video",
        Item {
            minutes: Some(20),
            ..Item::default()
        },
    );
    let feedback_id = id();
    let input = |kind, days| FeedbackInput {
        id: feedback_id.clone(),
        entity: item.clone(),
        kind,
        surface: Surface::Rediscovery,
        snooze_days: days,
    };
    let error = record_feedback(&mut db, input(FeedbackKind::Snoozed, None), NOW).unwrap_err();
    assert_eq!(error.field, Some("snoozeDays"));
    assert_eq!(
        record_feedback(&mut db, input(FeedbackKind::Snoozed, Some(0)), NOW)
            .unwrap_err()
            .field,
        Some("snoozeDays")
    );
    assert_eq!(
        record_feedback(&mut db, input(FeedbackKind::Hidden, Some(3)), NOW)
            .unwrap_err()
            .field,
        Some("snoozeDays")
    );
    assert!(
        record_feedback(&mut db, input(FeedbackKind::Hidden, None), NOW)
            .unwrap()
            .changed
    );
    assert!(
        !record_feedback(&mut db, input(FeedbackKind::Hidden, None), NOW)
            .unwrap()
            .changed,
        "retry"
    );
    assert_eq!(
        record_feedback(&mut db, input(FeedbackKind::Started, None), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let missing = FeedbackInput {
        id: id(),
        entity: EntityRef::new(EntityType::Project, id()),
        kind: FeedbackKind::Hidden,
        surface: Surface::FreeTime,
        snooze_days: None,
    };
    assert_eq!(
        record_feedback(&mut db, missing, NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
    let bad = FeedbackInput {
        id: "nope".into(),
        ..input(FeedbackKind::Hidden, None)
    };
    assert_eq!(
        record_feedback(&mut db, bad, NOW).unwrap_err().field,
        Some("id")
    );
    assert!(all_matches(&db, context(TimeWindow::Short)).is_empty());
    assert_eq!(settings(&db).unwrap().dismissed_count, 1);
    assert_eq!(hidden(&db).unwrap()[0].title.as_deref(), Some("Video"));

    assert!(
        undo_feedback(
            &mut db,
            FeedbackUndo {
                id: feedback_id.clone()
            }
        )
        .unwrap()
        .changed
    );
    assert!(
        !undo_feedback(
            &mut db,
            FeedbackUndo {
                id: feedback_id.clone()
            }
        )
        .unwrap()
        .changed
    );
    assert_eq!(all_matches(&db, context(TimeWindow::Short)), ["Video"]);

    feedback(&mut db, &item, FeedbackKind::NoLongerRelevant, NOW);
    feedback(&mut db, &item, FeedbackKind::Snoozed, NOW);
    assert!(
        restore(
            &mut db,
            RestoreInput {
                entity: item.clone()
            }
        )
        .unwrap()
        .changed
    );
    assert_eq!(all_matches(&db, context(TimeWindow::Short)), ["Video"]);
    assert!(hidden(&db).unwrap().is_empty());
}

#[test]
fn another_never_repeats_within_a_session() {
    let (_temp, db) = setup();
    for n in 0..9 {
        explore(
            &db,
            &format!("Idea {n}"),
            Item {
                minutes: Some(20),
                interest: Some(n % 3 + 1),
                ..Item::default()
            },
        );
    }
    let seen = all_matches(&db, context(TimeWindow::Short));
    assert_eq!(seen.len(), 9);
    let mut unique = seen.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 9, "no repeats: {seen:?}");

    // Exhausted: a gentle "you've seen everything that fits".
    let skipped: Vec<EntityRef> = candidates::gather(&db)
        .unwrap()
        .into_iter()
        .map(|c| c.entity)
        .collect();
    let set = suggest(
        &db,
        &SuggestQuery {
            skipped,
            ..query(context(TimeWindow::Short))
        },
        NOW,
    )
    .unwrap();
    assert!(set.primary.is_none() && set.has_candidates);
    assert!(set.nothing_fits.unwrap().all_seen);

    let too_many = SuggestQuery {
        skipped: vec![EntityRef::new(EntityType::Project, id()); MAX_SKIPPED + 1],
        ..query(context(TimeWindow::Short))
    };
    assert_eq!(
        suggest(&db, &too_many, NOW).unwrap_err().field,
        Some("skipped")
    );
}

#[test]
fn others_are_the_next_matches_and_remaining_counts_the_rest() {
    let (_temp, db) = setup();
    for n in 0..6 {
        explore(
            &db,
            &format!("Idea {n}"),
            Item {
                minutes: Some(20),
                interest: Some(5 - n % 5),
                ..Item::default()
            },
        );
    }
    let set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
    assert_eq!(set.others.len(), OTHER_IDEAS);
    assert_eq!(set.remaining, 6);
    let all = all_matches(&db, context(TimeWindow::Short));
    assert_eq!(titles(&set), all[..4]);
}

#[test]
fn nothing_fits_suggests_a_longer_time_or_relaxing_filters() {
    let (_temp, db) = setup();
    let set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
    assert!(
        set.enabled && !set.has_candidates && set.nothing_fits.is_none(),
        "empty library"
    );

    explore(
        &db,
        "Long walk",
        Item {
            category: "place",
            minutes: Some(90),
            setting: Some("outdoor"),
            ..Item::default()
        },
    );
    let set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
    let hint = set.nothing_fits.unwrap();
    assert_eq!(hint.longer_window, Some(TimeWindow::Long));
    assert!(!hint.relax_filters && !hint.all_seen);

    explore(
        &db,
        "Indoor game",
        Item {
            category: "hobby",
            minutes: Some(20),
            setting: Some("indoor"),
            ..Item::default()
        },
    );
    let mut outdoor = context(TimeWindow::Short);
    outdoor.setting = Some(Setting::Outdoor);
    let hint = suggest(&db, &query(outdoor), NOW)
        .unwrap()
        .nothing_fits
        .unwrap();
    assert!(hint.relax_filters);
    assert_eq!(hint.longer_window, Some(TimeWindow::Long));
}

#[test]
fn surprise_is_seeded_and_ignores_context_but_not_feedback() {
    let (_temp, mut db) = setup();
    let long = explore(
        &db,
        "Long film",
        Item {
            category: "movie_tv",
            minutes: Some(150),
            ..Item::default()
        },
    );
    for n in 0..5 {
        explore(
            &db,
            &format!("Idea {n}"),
            Item {
                minutes: Some(10),
                ..Item::default()
            },
        );
    }
    let surprise = |db: &Connection, seed| {
        suggest(
            db,
            &SuggestQuery {
                seed,
                mode: SuggestMode::Surprise,
                ..query(context(TimeWindow::Quick))
            },
            NOW,
        )
        .unwrap()
    };
    let first = surprise(&db, 11);
    assert_eq!(
        first.primary.as_ref().map(|p| p.title.clone()),
        surprise(&db, 11).primary.map(|p| p.title)
    );
    assert_eq!(first.remaining, 6, "long items too");
    assert!(first.primary.unwrap().why.starts_with("a random pick"));
    let picks: std::collections::HashSet<String> = (0..20)
        .filter_map(|seed| surprise(&db, seed).primary.map(|p| p.title))
        .collect();
    assert!(picks.len() > 1, "different seeds pick differently");
    feedback(&mut db, &long, FeedbackKind::Hidden, NOW);
    assert_eq!(surprise(&db, 11).remaining, 5);
}

#[test]
fn related_discovery_follows_links_then_category_and_skips_itself() {
    let (_temp, mut db) = setup();
    let topic_ref = topic(&db, "Storage engines", "queued", None, 10);
    let video = resource(&db, "B-tree video", "video", "unread", 10);
    let other_topic = topic(&db, "Indexes", "curious", None, 10);
    let unrelated = explore(
        &db,
        "Beach",
        Item {
            category: "place",
            ..Item::default()
        },
    );
    let project_ref = project(&db, "Tiny database", "someday", 10);
    db.execute(
        "INSERT INTO topic_resources (topic_id, resource_id, created_at) VALUES (?1, ?2, 1)",
        params![topic_ref.entity_id, video.entity_id],
    )
    .unwrap();
    db.execute(
        "INSERT INTO project_topics (project_id, topic_id, created_at) VALUES (?1, ?2, 1)",
        params![project_ref.entity_id, topic_ref.entity_id],
    )
    .unwrap();
    let related_to = |db: &Connection, entity: &EntityRef| {
        related(
            db,
            &RelatedQuery {
                entity: entity.clone(),
                limit: 5,
            },
            NOW,
        )
        .unwrap()
    };
    let found = related_to(&db, &topic_ref);
    let refs: Vec<&EntityRef> = found.iter().map(|s| &s.entity).collect();
    assert!(refs.contains(&&video) && refs.contains(&&project_ref));
    assert!(refs.contains(&&other_topic), "same topic category");
    assert!(!refs.contains(&&topic_ref) && !refs.contains(&&unrelated));
    assert_eq!(found[2].entity, other_topic, "links first");
    assert!(found[0].why.contains("Storage engines"), "{}", found[0].why);
    assert_eq!(related_to(&db, &video)[0].entity, topic_ref);

    feedback(&mut db, &project_ref, FeedbackKind::Hidden, NOW);
    assert!(!related_to(&db, &topic_ref)
        .iter()
        .any(|s| s.entity == project_ref));
    let bad = RelatedQuery {
        entity: topic_ref.clone(),
        limit: 0,
    };
    assert_eq!(related(&db, &bad, NOW).unwrap_err().field, Some("limit"));
}

#[test]
fn library_items_linked_from_explore_are_suggested_once() {
    let (_temp, db) = setup();
    let video = resource(&db, "Shared video", "video", "unread", 10);
    explore(
        &db,
        "Shared video (Explore)",
        Item {
            minutes: Some(20),
            resource_id: Some(&video.entity_id),
            ..Item::default()
        },
    );
    resource(&db, "Done article", "article", "done", 10);
    resource(&db, "Website", "website", "unread", 10);
    assert_eq!(
        all_matches(&db, context(TimeWindow::Short)),
        ["Shared video (Explore)"]
    );
}

#[test]
fn disabling_hides_every_surface() {
    let (_temp, mut db) = setup();
    explore(
        &db,
        "Video",
        Item {
            minutes: Some(20),
            saved_days: 90,
            ..Item::default()
        },
    );
    let saved = update(&mut db, |next| next.enabled = false);
    assert!(!saved.enabled);
    let set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
    assert!(!set.enabled && set.primary.is_none());
    assert!(
        !rediscover(&db, &RediscoveryQuery { all: true }, NOW)
            .unwrap()
            .enabled
    );
    assert!(weekly_review_candidates(&db, NOW).unwrap().is_empty());
    let any = EntityRef::new(EntityType::ExploreItem, id());
    assert!(related(
        &db,
        &RelatedQuery {
            entity: any,
            limit: 3
        },
        NOW
    )
    .unwrap()
    .is_empty());
    update(&mut db, |next| next.enabled = true);
    assert!(suggest(&db, &query(context(TimeWindow::Short)), NOW)
        .unwrap()
        .primary
        .is_some());
}

#[test]
fn settings_check_revision_and_values() {
    let (_temp, mut db) = setup();
    let current = settings(&db).unwrap();
    assert!(current.enabled);
    assert_eq!(
        (current.frequency, current.cooldown_days, current.revision),
        (Frequency::Sometimes, 7, 0)
    );
    let change = |revision, cooldown| SettingsUpdate {
        expected_revision: revision,
        enabled: true,
        frequency: Frequency::Often,
        cooldown_days: cooldown,
        excluded_categories: vec![],
    };
    assert_eq!(
        update_settings(&mut db, change(0, 0), NOW)
            .unwrap_err()
            .field,
        Some("cooldownDays")
    );
    assert_eq!(
        update_settings(&mut db, change(0, 366), NOW)
            .unwrap_err()
            .field,
        Some("cooldownDays")
    );
    let (saved, changed) = update_settings(&mut db, change(0, 7), NOW).unwrap();
    assert!(changed && saved.revision == 1 && saved.frequency == Frequency::Often);
    assert!(
        !update_settings(&mut db, change(1, 7), NOW).unwrap().1,
        "no-op"
    );
    assert_eq!(
        update_settings(&mut db, change(0, 7), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
}

#[test]
fn frequency_sets_the_forgotten_age_and_count() {
    let (_temp, mut db) = setup();
    for (n, days) in [20, 40, 70, 80, 90, 100, 110, 120].into_iter().enumerate() {
        explore(
            &db,
            &format!("Saved {n}"),
            Item {
                saved_days: days,
                ..Item::default()
            },
        );
    }
    explore(
        &db,
        "Fresh",
        Item {
            saved_days: 3,
            ..Item::default()
        },
    );
    explore(
        &db,
        "Seen lately",
        Item {
            saved_days: 200,
            viewed_days: Some(5),
            ..Item::default()
        },
    );
    let widget = |db: &Connection| rediscover(db, &RediscoveryQuery { all: false }, NOW).unwrap();
    let page = |db: &Connection| rediscover(db, &RediscoveryQuery { all: true }, NOW).unwrap();
    assert_eq!((widget(&db).items.len(), page(&db).total), (3, 7));
    update(&mut db, |next| next.frequency = Frequency::Often);
    assert_eq!((widget(&db).items.len(), page(&db).total), (6, 8));
    update(&mut db, |next| next.frequency = Frequency::Rarely);
    assert_eq!((widget(&db).items.len(), page(&db).total), (1, 6));
    assert!(!page(&db)
        .items
        .iter()
        .any(|i| i.title == "Fresh" || i.title == "Seen lately"));
    // Oldest first among equals, with a source reason up front.
    let items = page(&db).items;
    assert_eq!(items[0].title, "Saved 7");
    assert!(
        items[0].why.starts_with("something you saved to explore"),
        "{}",
        items[0].why
    );
}

#[test]
fn rediscovery_reasons_follow_the_mock_and_started_items_drop_off() {
    let (_temp, mut db) = setup();
    let paused = topic(&db, "Photography composition", "revisit_later", None, 40);
    project(&db, "Agent handoff ideas", "someday", 50);
    explore(
        &db,
        "A new coffee shop",
        Item {
            category: "restaurant",
            saved_days: 35,
            ..Item::default()
        },
    );
    explore(
        &db,
        "Pottery",
        Item {
            category: "interest",
            saved_days: 60,
            ..Item::default()
        },
    );
    let items = rediscover(&db, &RediscoveryQuery { all: true }, NOW)
        .unwrap()
        .items;
    let why = |title: &str| items.iter().find(|i| i.title == title).unwrap().why.clone();
    assert!(why("Photography composition").starts_with("a paused topic you may want to revisit"));
    assert!(why("Agent handoff ideas").starts_with("an older idea in your project backlog"));
    assert!(why("A new coffee shop").starts_with("somewhere you wanted to go"));
    assert!(why("Pottery").starts_with("you marked this as a personal interest"));

    feedback(&mut db, &paused, FeedbackKind::Started, NOW - DAY_MS);
    let items = rediscover(&db, &RediscoveryQuery { all: true }, NOW)
        .unwrap()
        .items;
    assert!(!items.iter().any(|i| i.title == "Photography composition"));
    // Started is not a decline: Free-Time can still suggest continuing it.
    assert!(
        all_matches(&db, context(TimeWindow::Short)).contains(&"Photography composition".into())
    );
}

#[test]
fn history_reset_keeps_hides_unless_asked() {
    let (_temp, mut db) = setup();
    let hidden_item = explore(
        &db,
        "Hidden",
        Item {
            minutes: Some(20),
            ..Item::default()
        },
    );
    let passed = explore(
        &db,
        "Passed",
        Item {
            minutes: Some(20),
            ..Item::default()
        },
    );
    let snoozed = explore(
        &db,
        "Snoozed",
        Item {
            minutes: Some(20),
            ..Item::default()
        },
    );
    feedback(&mut db, &hidden_item, FeedbackKind::Hidden, NOW);
    feedback(&mut db, &passed, FeedbackKind::Shown, NOW);
    feedback(&mut db, &snoozed, FeedbackKind::Snoozed, NOW);
    let excluded = update(&mut db, |next| {
        next.excluded_categories = vec![Category::Book]
    });

    let result = reset_history(
        &mut db,
        HistoryReset {
            clear_dismissals: false,
        },
        NOW,
    )
    .unwrap();
    assert_eq!(result.removed, 2);
    assert_eq!(result.settings.history_reset_at, Some(NOW));
    assert_eq!(
        result.settings.excluded_categories, excluded.excluded_categories,
        "preferences kept"
    );
    let mut back = all_matches(&db, context(TimeWindow::Short));
    back.sort();
    assert_eq!(back, ["Passed", "Snoozed"]);

    let result = reset_history(
        &mut db,
        HistoryReset {
            clear_dismissals: true,
        },
        NOW,
    )
    .unwrap();
    assert_eq!(result.removed, 1);
    assert_eq!(all_matches(&db, context(TimeWindow::Short)).len(), 3);
}

#[test]
fn feedback_and_settings_persist_across_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let hidden_item;
    {
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        hidden_item = explore(
            &db,
            "Hidden",
            Item {
                minutes: Some(20),
                ..Item::default()
            },
        );
        explore(
            &db,
            "Kept",
            Item {
                minutes: Some(20),
                ..Item::default()
            },
        );
        feedback(&mut db, &hidden_item, FeedbackKind::Hidden, NOW);
        update(&mut db, |next| next.cooldown_days = 21);
    }
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    assert_eq!(all_matches(&db, context(TimeWindow::Short)), ["Kept"]);
    assert_eq!(settings(&db).unwrap().cooldown_days, 21);
    assert_eq!(hidden(&db).unwrap()[0].entity, hidden_item);
}

/// The M4 gate: a 30-minute recommendation respects duration and a
/// dismissal survives a restart and applies on every surface.
#[test]
fn thirty_minute_scenario() {
    let temp = tempfile::tempdir().unwrap();
    let dismissed;
    {
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        dismissed = explore(
            &db,
            "How databases store data",
            Item {
                minutes: Some(24),
                interest: Some(5),
                saved_days: 42,
                ..Item::default()
            },
        );
        explore(
            &db,
            "Modern concurrency patterns",
            Item {
                category: "article",
                minutes: Some(12),
                interest: Some(4),
                saved_days: 50,
                ..Item::default()
            },
        );
        explore(
            &db,
            "Two-hour lecture",
            Item {
                minutes: Some(120),
                interest: Some(5),
                saved_days: 60,
                ..Item::default()
            },
        );
        topic(&db, "Vector databases", "queued", None, 40);
        resource(&db, "Unread essay", "article", "unread", 45);

        let set = suggest(&db, &query(context(TimeWindow::Short)), NOW).unwrap();
        let primary = set.primary.clone().unwrap();
        assert_eq!(primary.title, "How databases store data");
        assert!(primary
            .why
            .starts_with("fits a 30-minute break · you rated it 5/5"));
        assert!(!titles(&set).contains(&"Two-hour lecture".into()));
        assert!(set.others.iter().all(|s| s.minutes.is_none_or(|m| m <= 30)));
        feedback(&mut db, &primary.entity, FeedbackKind::Hidden, NOW);
    }
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    let fits = all_matches(&db, context(TimeWindow::Short));
    assert_eq!(fits.len(), 3);
    assert!(!fits.contains(&"How databases store data".into()));
    assert!(!fits.contains(&"Two-hour lecture".into()));
    let forgotten = rediscover(&db, &RediscoveryQuery { all: true }, NOW).unwrap();
    assert!(!forgotten.items.iter().any(|i| i.entity == dismissed));
    assert!(!weekly_review_candidates(&db, NOW)
        .unwrap()
        .iter()
        .any(|i| i.entity == dismissed));
}

#[test]
fn context_requests_are_validated() {
    let (_temp, db) = setup();
    let mut far = context(TimeWindow::Short);
    far.location = Some("x".repeat(MAX_LOCATION + 1));
    assert_eq!(
        suggest(&db, &query(far), NOW).unwrap_err().field,
        Some("location")
    );
    let bad = SuggestQuery {
        skipped: vec![EntityRef::new(EntityType::Resource, "nope")],
        ..query(context(TimeWindow::Short))
    };
    assert_eq!(suggest(&db, &bad, NOW).unwrap_err().field, Some("entityId"));
    let decoded: SuggestQuery = serde_json::from_value(serde_json::json!({
        "context": { "window": "afternoon", "energy": "low", "activity": "go_out", "setting": "outdoor",
                     "medium": "physical", "budget": "free", "location": "Park" },
        "seed": 3, "skipped": [{ "entityType": "explore_item", "entityId": id() }], "mode": "surprise"
    }))
    .unwrap();
    assert_eq!(decoded.context.window, TimeWindow::Afternoon);
    assert!(serde_json::from_value::<SuggestQuery>(
        serde_json::json!({ "context": { "window": "forever" } })
    )
    .is_err());
    assert!(serde_json::from_value::<SuggestQuery>(
        serde_json::json!({ "context": { "window": "short" }, "extra": 1 })
    )
    .is_err());
}

#[test]
fn schema_has_its_settings_row() {
    let (_temp, db) = setup();
    validate_schema(&db).unwrap();
    db.execute("DELETE FROM recommendation_settings", [])
        .unwrap();
    assert_eq!(
        validate_schema(&db).unwrap_err().code,
        ErrorCode::Unavailable
    );
}

#[test]
fn journal_rediscovery_requires_opt_in_and_exposes_only_a_date() {
    let (_temp, mut db) = setup();
    let entry = id();
    db.execute(
        "INSERT INTO journal_entries (id,local_date,title,body,created_at,updated_at)
         VALUES (?1,'2026-12-01','Secret heading','Secret body',?2,?2)",
        params![entry, days_ago(45)],
    )
    .unwrap();
    let query = RediscoveryQuery { all: true };
    assert!(rediscover(&db, &query, NOW).unwrap().items.is_empty());
    db.execute(
        "UPDATE journal_entries SET allow_rediscovery=1 WHERE id=?1",
        [&entry],
    )
    .unwrap();
    let items = rediscover(&db, &query, NOW).unwrap().items;
    assert_eq!(items.len(), 1);
    let entity = EntityRef::new(EntityType::JournalEntry, &entry);
    assert_eq!(items[0].entity, entity);
    assert_eq!(items[0].title, "Journal entry · 2026-12-01");
    assert!(!serde_json::to_string(&items[0]).unwrap().contains("Secret"));
    assert_eq!(
        weekly_review_candidates(&db, NOW).unwrap()[0].entity,
        entity
    );
    record_feedback(
        &mut db,
        FeedbackInput {
            id: id(),
            entity,
            kind: FeedbackKind::Hidden,
            surface: Surface::Rediscovery,
            snooze_days: None,
        },
        NOW,
    )
    .unwrap();
    assert!(rediscover(&db, &query, NOW).unwrap().items.is_empty());
    assert_eq!(
        hidden(&db).unwrap()[0].title.as_deref(),
        Some("Journal entry · 2026-12-01")
    );
    db.execute(
        "UPDATE journal_entries SET allow_rediscovery=0 WHERE id=?1",
        [&entry],
    )
    .unwrap();
    assert!(hidden(&db).unwrap().is_empty());
    assert!(rediscover(&db, &query, NOW).unwrap().items.is_empty());
}

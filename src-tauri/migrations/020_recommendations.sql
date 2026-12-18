-- M4 Agent M: recommendation feedback, preferences and exclusions for
-- Free-Time Mode, forgotten-item resurfacing and the weekly-review hook.
-- Adds tables only; 013–017 are never altered. Candidates are read from the
-- 013–017 rows (Explore items, Library resources, learning topics, projects);
-- nothing here copies them.
--
-- Leisure carries no obligation: there are no counters of unused time and
-- nothing here is ever framed as missed or overdue (PROJECT_BRIEF §12).

-- One row of preferences. `frequency` sets how long an item must sit
-- untouched before it is resurfaced and how many resurface at once;
-- `cooldown_days` keeps an item the user passed over or saved for later
-- out of every surface for that long.
CREATE TABLE recommendation_settings (
    id INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    frequency TEXT NOT NULL DEFAULT 'sometimes' CHECK (frequency IN ('rarely', 'sometimes', 'often')),
    cooldown_days INTEGER NOT NULL DEFAULT 7 CHECK (cooldown_days BETWEEN 1 AND 365),
    -- When the history was last reset (NULL: never).
    history_reset_at INTEGER,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
INSERT INTO recommendation_settings (id, updated_at) VALUES (1, 0);

-- Categories the user never wants suggested. Explore's 15 categories (a
-- Library video or article counts as `video` or `article`), plus `learning`
-- (topics) and `project` (Someday and On hold projects).
CREATE TABLE recommendation_excluded_categories (
    category TEXT PRIMARY KEY NOT NULL CHECK (category IN (
        'movie_tv', 'book', 'podcast', 'video', 'article', 'restaurant', 'place', 'travel', 'hobby',
        'recipe', 'interest', 'startup_idea', 'question', 'inspiration', 'try', 'learning', 'project')),
    created_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- What the user did with a suggestion, keyed by the source entity. The
-- sources live in different tables, so there is no foreign key: a row whose
-- entity was deleted is simply never matched. `id` is client-generated, so
-- a retried write is recorded once.
--
-- - shown: passed over ("Another suggestion"); starts the cooldown.
-- - started: the user opened it; it is no longer forgotten.
-- - saved_for_later: kept, not now; starts the cooldown.
-- - experienced: done; never suggested again.
-- - hidden, no_longer_relevant: permanent dismissals.
-- - snoozed: out of every surface until `snoozed_until`.
--
-- Resetting history deletes exposure rows (shown, started, saved for later,
-- snoozed) and keeps dismissals (hidden, no longer relevant, experienced)
-- unless the user also chooses to clear them.
CREATE TABLE recommendation_feedback (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    entity_type TEXT NOT NULL CHECK (entity_type IN ('explore_item', 'resource', 'learning_topic', 'project')),
    entity_id TEXT NOT NULL CHECK (length(entity_id) = 36),
    kind TEXT NOT NULL CHECK (kind IN (
        'shown', 'started', 'saved_for_later', 'experienced', 'hidden', 'snoozed', 'no_longer_relevant')),
    surface TEXT NOT NULL CHECK (surface IN ('free_time', 'rediscovery', 'weekly_review')),
    snoozed_until INTEGER,
    occurred_at INTEGER NOT NULL,
    CHECK ((kind = 'snoozed') = (snoozed_until IS NOT NULL)),
    CHECK (snoozed_until IS NULL OR snoozed_until > occurred_at)
) STRICT;
CREATE INDEX recommendation_feedback_by_entity ON recommendation_feedback (entity_type, entity_id, occurred_at);
CREATE INDEX recommendation_feedback_by_kind ON recommendation_feedback (kind, occurred_at);

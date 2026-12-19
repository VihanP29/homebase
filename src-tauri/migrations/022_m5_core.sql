-- M5 core rows (lead, ADR-050). Journal entries, goals, habits and weekly
-- reviews are read by more than one M5 agent, so their core columns live here.
-- Agents O–R add details in 023–026 without altering this file.

CREATE TABLE journal_entries (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    -- The day the entry is about (YYYY-MM-DD); several entries per day are allowed.
    local_date TEXT NOT NULL CHECK (local_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    entry_type TEXT NOT NULL DEFAULT 'daily' CHECK (entry_type IN (
        'daily', 'quick', 'reflection', 'weekly', 'memory', 'project', 'learning')),
    title TEXT CHECK (title IS NULL OR length(trim(title)) BETWEEN 1 AND 200),
    body TEXT NOT NULL DEFAULT '' CHECK (length(body) <= 200000),
    mood INTEGER CHECK (mood IS NULL OR mood BETWEEN 1 AND 5),
    energy INTEGER CHECK (energy IS NULL OR energy BETWEEN 1 AND 5),
    -- Private by default: never in summaries, previews or recommendations.
    privacy TEXT NOT NULL DEFAULT 'private' CHECK (privacy IN ('private', 'standard')),
    -- Per-entry consent for resurfacing; off by default.
    allow_rediscovery INTEGER NOT NULL DEFAULT 0 CHECK (allow_rediscovery IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
) STRICT;
CREATE INDEX journal_entries_by_date ON journal_entries (local_date DESC, created_at DESC) WHERE archived_at IS NULL;

CREATE TABLE goals (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 5000),
    category TEXT NOT NULL DEFAULT 'personal' CHECK (category IN (
        'personal', 'career', 'learning', 'financial', 'health', 'project')),
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    -- Optional; a goal is an intention, not a deadline.
    target_date TEXT CHECK (target_date IS NULL OR target_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    state TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'paused', 'achieved', 'dropped')),
    progress_mode TEXT NOT NULL DEFAULT 'none' CHECK (progress_mode IN ('none', 'manual', 'target', 'linked')),
    manual_progress INTEGER CHECK (manual_progress IS NULL OR manual_progress BETWEEN 0 AND 100),
    target_value INTEGER CHECK (target_value IS NULL OR target_value > 0),
    current_value INTEGER CHECK (current_value IS NULL OR current_value >= 0),
    unit TEXT CHECK (unit IS NULL OR length(unit) BETWEEN 1 AND 40),
    achieved_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
) STRICT;
CREATE INDEX goals_by_state ON goals (state, sort_order) WHERE archived_at IS NULL;

CREATE TABLE habits (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 2000),
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    -- daily: target_count per day; weekly: target_count per week;
    -- days: on the weekdays in weekdays_mask (bit 0 = Monday).
    frequency TEXT NOT NULL DEFAULT 'daily' CHECK (frequency IN ('daily', 'weekly', 'days')),
    target_count INTEGER NOT NULL DEFAULT 1 CHECK (target_count BETWEEN 1 AND 50),
    weekdays_mask INTEGER NOT NULL DEFAULT 127 CHECK (weekdays_mask BETWEEN 1 AND 127),
    timezone TEXT NOT NULL CHECK (length(timezone) BETWEEN 1 AND 64),
    state TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'paused')),
    paused_at INTEGER,
    -- Streaks are opt-in; missing a day never erases history.
    show_streak INTEGER NOT NULL DEFAULT 0 CHECK (show_streak IN (0, 1)),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
) STRICT;

CREATE TABLE weekly_reviews (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    -- Monday of the reviewed week, in the user's time zone.
    week_start TEXT NOT NULL UNIQUE CHECK (week_start GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    timezone TEXT NOT NULL CHECK (length(timezone) BETWEEN 1 AND 64),
    state TEXT NOT NULL DEFAULT 'draft' CHECK (state IN ('draft', 'completed')),
    -- Sections the user chose to skip, as a JSON array of section keys.
    skipped_sections TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(skipped_sections) AND json_type(skipped_sections) = 'array'),
    -- Completed snapshot: frozen at completion, never recomputed.
    snapshot_json TEXT CHECK (snapshot_json IS NULL OR (length(snapshot_json) <= 1048576 AND json_valid(snapshot_json))),
    reflection TEXT NOT NULL DEFAULT '' CHECK (length(reflection) <= 20000),
    journal_entry_id TEXT REFERENCES journal_entries (id) ON DELETE SET NULL,
    started_at INTEGER NOT NULL,
    completed_at INTEGER,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0),
    CHECK ((state = 'completed') = (completed_at IS NOT NULL AND snapshot_json IS NOT NULL))
) STRICT;

INSERT INTO search_entity_types (entity_type) VALUES ('journal_entry'), ('goal'), ('habit'), ('weekly_review');

DROP VIEW search_sources;
CREATE VIEW search_sources (entity_type, entity_id, title, body, visibility, updated_at) AS
    SELECT 'task', id, title, notes, 'standard', updated_at FROM tasks WHERE archived_at IS NULL
    UNION ALL
    SELECT 'note', id,
        CASE WHEN privacy = 'private' THEN coalesce(title, 'Private note')
             ELSE coalesce(title, nullif(substr(trim(body), 1, 80), ''), 'Untitled note') END,
        CASE WHEN privacy = 'private' THEN '' ELSE body END,
        privacy, updated_at
    FROM notes WHERE archived_at IS NULL
    UNION ALL
    SELECT 'inbox_item', id,
        CASE WHEN privacy = 'private' THEN 'Private capture'
             ELSE coalesce(substr(trim(raw_text), 1, 120), original_url, 'File capture') END,
        CASE WHEN privacy = 'private' THEN '' ELSE trim(coalesce(raw_text, '') || ' ' || coalesce(original_url, '')) END,
        privacy, updated_at
    FROM inbox_items WHERE state = 'inbox'
    UNION ALL
    SELECT 'calendar_event', id, title, trim(location || ' ' || notes), 'standard', updated_at
    FROM calendar_events
    UNION ALL
    SELECT 'project', id, name, description, 'standard', updated_at FROM projects WHERE archived_at IS NULL
    UNION ALL
    SELECT 'board', id, title, '', 'standard', updated_at FROM boards WHERE archived_at IS NULL
    UNION ALL
    SELECT 'milestone', id, title, notes, 'standard', updated_at FROM milestones WHERE archived_at IS NULL
    UNION ALL
    SELECT 'resource', id, title, trim(coalesce(url, '') || ' ' || notes), 'standard', updated_at
    FROM resources WHERE archived_at IS NULL
    UNION ALL
    SELECT 'learning_topic', id, title, trim(description || ' ' || motivation || ' ' || category), 'standard', updated_at
    FROM learning_topics WHERE archived_at IS NULL
    UNION ALL
    SELECT 'explore_item', id, title, trim(description || ' ' || category || ' ' || coalesce(location, '')), 'standard', updated_at
    FROM explore_items WHERE archived_at IS NULL
    UNION ALL
    SELECT 'collection', id, title, description, 'standard', updated_at FROM resource_collections WHERE archived_at IS NULL
    UNION ALL
    -- Journal (ADR-050): never indexed by content. A private entry is found by
    -- its date only, and even a standard entry's body stays out of global search
    -- (the Journal has its own private search).
    SELECT 'journal_entry', id,
        CASE WHEN privacy = 'private' OR title IS NULL THEN 'Journal entry · ' || local_date
             ELSE title END,
        '', 'private', updated_at
    FROM journal_entries WHERE archived_at IS NULL
    UNION ALL
    SELECT 'goal', id, title, description, 'standard', updated_at FROM goals WHERE archived_at IS NULL
    UNION ALL
    SELECT 'habit', id, name, description, 'standard', updated_at FROM habits WHERE archived_at IS NULL
    UNION ALL
    -- Completed reviews only, by week; the reflection is never indexed.
    SELECT 'weekly_review', id, 'Weekly Reset · week of ' || week_start, '', 'standard', updated_at
    FROM weekly_reviews WHERE state = 'completed';

CREATE TRIGGER search_journal_entries_after_insert AFTER INSERT ON journal_entries BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'journal_entry' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_journal_entries_after_update AFTER UPDATE OF local_date, title, privacy, archived_at, updated_at ON journal_entries BEGIN
    DELETE FROM search_documents WHERE entity_type = 'journal_entry' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'journal_entry' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_journal_entries_after_delete AFTER DELETE ON journal_entries BEGIN
    DELETE FROM search_documents WHERE entity_type = 'journal_entry' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_goals_after_insert AFTER INSERT ON goals BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'goal' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_goals_after_update AFTER UPDATE OF title, description, archived_at, updated_at ON goals BEGIN
    DELETE FROM search_documents WHERE entity_type = 'goal' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'goal' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_goals_after_delete AFTER DELETE ON goals BEGIN
    DELETE FROM search_documents WHERE entity_type = 'goal' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_habits_after_insert AFTER INSERT ON habits BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'habit' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_habits_after_update AFTER UPDATE OF name, description, archived_at, updated_at ON habits BEGIN
    DELETE FROM search_documents WHERE entity_type = 'habit' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'habit' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_habits_after_delete AFTER DELETE ON habits BEGIN
    DELETE FROM search_documents WHERE entity_type = 'habit' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_weekly_reviews_after_insert AFTER INSERT ON weekly_reviews BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'weekly_review' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_weekly_reviews_after_update AFTER UPDATE OF state, week_start, updated_at ON weekly_reviews BEGIN
    DELETE FROM search_documents WHERE entity_type = 'weekly_review' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'weekly_review' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_weekly_reviews_after_delete AFTER DELETE ON weekly_reviews BEGIN
    DELETE FROM search_documents WHERE entity_type = 'weekly_review' AND entity_id = OLD.id;
END;

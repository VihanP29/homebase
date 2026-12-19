-- M5 Agent Q (Weekly Reset). Adds to 022's `weekly_reviews` without altering it:
-- typed priorities with a title snapshot, chosen highlights, the default set of
-- skipped sections, and guards that keep a completed review frozen.

-- Priorities chosen for the coming week. The title is copied at selection so
-- a later rename or deletion never rewrites the review; the target link is
-- cleared (not the row) when the target is permanently deleted.
CREATE TABLE weekly_review_priorities (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    review_id TEXT NOT NULL REFERENCES weekly_reviews (id) ON DELETE CASCADE,
    target_type TEXT NOT NULL CHECK (target_type IN ('task', 'project', 'learning_topic', 'goal')),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    topic_id TEXT REFERENCES learning_topics (id) ON DELETE SET NULL,
    goal_id TEXT REFERENCES goals (id) ON DELETE SET NULL,
    title_snapshot TEXT NOT NULL CHECK (length(trim(title_snapshot)) BETWEEN 1 AND 500),
    rank INTEGER NOT NULL CHECK (rank BETWEEN 0 AND 9),
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 500),
    -- Checked off during the following week; the only column that changes
    -- after the review is completed.
    done_at INTEGER,
    created_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    UNIQUE (review_id, rank),
    -- Only the column of its own type may hold a link.
    CHECK (CASE target_type
        WHEN 'task' THEN project_id IS NULL AND topic_id IS NULL AND goal_id IS NULL
        WHEN 'project' THEN task_id IS NULL AND topic_id IS NULL AND goal_id IS NULL
        WHEN 'learning_topic' THEN task_id IS NULL AND project_id IS NULL AND goal_id IS NULL
        ELSE task_id IS NULL AND project_id IS NULL AND topic_id IS NULL END)
) STRICT;
CREATE INDEX weekly_review_priorities_by_review ON weekly_review_priorities (review_id, rank);
CREATE UNIQUE INDEX weekly_review_priorities_one_task ON weekly_review_priorities (review_id, task_id)
    WHERE task_id IS NOT NULL;
CREATE UNIQUE INDEX weekly_review_priorities_one_project ON weekly_review_priorities (review_id, project_id)
    WHERE project_id IS NOT NULL;
CREATE UNIQUE INDEX weekly_review_priorities_one_topic ON weekly_review_priorities (review_id, topic_id)
    WHERE topic_id IS NOT NULL;
CREATE UNIQUE INDEX weekly_review_priorities_one_goal ON weekly_review_priorities (review_id, goal_id)
    WHERE goal_id IS NOT NULL;
CREATE INDEX weekly_review_priorities_by_task ON weekly_review_priorities (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX weekly_review_priorities_by_project ON weekly_review_priorities (project_id) WHERE project_id IS NOT NULL;
CREATE INDEX weekly_review_priorities_by_topic ON weekly_review_priorities (topic_id) WHERE topic_id IS NOT NULL;
CREATE INDEX weekly_review_priorities_by_goal ON weekly_review_priorities (goal_id) WHERE goal_id IS NOT NULL;

-- Highlights of the week the user kept (suggested from the week's data or
-- written by hand). Never private text: the reflection lives in 022.
CREATE TABLE weekly_review_highlights (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    review_id TEXT NOT NULL REFERENCES weekly_reviews (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 9),
    text TEXT NOT NULL CHECK (length(trim(text)) BETWEEN 1 AND 200),
    -- Suggestion key such as `milestone:<id>`, null for a written highlight.
    source_key TEXT CHECK (source_key IS NULL OR length(source_key) BETWEEN 1 AND 80),
    created_at INTEGER NOT NULL,
    UNIQUE (review_id, position)
) STRICT;

-- Sections skipped by default when a new week's review starts.
CREATE TABLE weekly_review_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    default_skipped_sections TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(default_skipped_sections) AND json_type(default_skipped_sections) = 'array'),
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
INSERT INTO weekly_review_settings (id) VALUES (1);

-- A completed review is a snapshot: its week, sections, snapshot, reflection
-- and completion never change again (the journal link may still be cleared
-- when the entry is deleted).
CREATE TRIGGER weekly_reviews_frozen BEFORE UPDATE ON weekly_reviews
WHEN OLD.state = 'completed' AND (
    NEW.state IS NOT OLD.state OR NEW.week_start IS NOT OLD.week_start
    OR NEW.timezone IS NOT OLD.timezone OR NEW.skipped_sections IS NOT OLD.skipped_sections
    OR NEW.snapshot_json IS NOT OLD.snapshot_json OR NEW.reflection IS NOT OLD.reflection
    OR NEW.completed_at IS NOT OLD.completed_at OR NEW.started_at IS NOT OLD.started_at)
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

CREATE TRIGGER weekly_review_priorities_frozen_insert BEFORE INSERT ON weekly_review_priorities
WHEN (SELECT state FROM weekly_reviews WHERE id = NEW.review_id) = 'completed'
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

CREATE TRIGGER weekly_review_priorities_frozen_update
BEFORE UPDATE OF review_id, target_type, title_snapshot, rank, note ON weekly_review_priorities
WHEN (SELECT state FROM weekly_reviews WHERE id = OLD.review_id) = 'completed'
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

CREATE TRIGGER weekly_review_priorities_frozen_delete BEFORE DELETE ON weekly_review_priorities
WHEN (SELECT state FROM weekly_reviews WHERE id = OLD.review_id) = 'completed'
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

CREATE TRIGGER weekly_review_highlights_frozen_insert BEFORE INSERT ON weekly_review_highlights
WHEN (SELECT state FROM weekly_reviews WHERE id = NEW.review_id) = 'completed'
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

CREATE TRIGGER weekly_review_highlights_frozen_update BEFORE UPDATE ON weekly_review_highlights
WHEN (SELECT state FROM weekly_reviews WHERE id = OLD.review_id) = 'completed'
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

CREATE TRIGGER weekly_review_highlights_frozen_delete BEFORE DELETE ON weekly_review_highlights
WHEN (SELECT state FROM weekly_reviews WHERE id = OLD.review_id) = 'completed'
BEGIN
    SELECT RAISE(ABORT, 'completed review is frozen');
END;

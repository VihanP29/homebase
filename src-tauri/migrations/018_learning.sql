-- M4 learning details (Agent K, PROJECT_BRIEF §10). Extends the 017 core
-- rows (learning_topics, project_topics, topic_resources) with questions,
-- exercises and optional milestones, prerequisite and related topic links,
-- structured paths, topic notes, learning sessions and Inbox conversions.
-- Nothing here carries a deadline: learning is low-pressure by design.

-- Questions (open or answered), exercises (optional practice) and optional
-- milestones share one shape: text, details, and when it was done.
CREATE TABLE learning_items (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('question', 'exercise', 'milestone')),
    text TEXT NOT NULL CHECK (length(trim(text)) BETWEEN 1 AND 500),
    -- A question's answer, an exercise's instructions, a milestone's notes.
    details TEXT NOT NULL DEFAULT '' CHECK (length(details) <= 5000),
    done_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE INDEX learning_items_by_topic ON learning_items (topic_id, kind, sort_order);

-- `topic_id` builds on `prerequisite_id`. Cycles are refused in Rust
-- (`learning::links`); the direct case by this CHECK.
CREATE TABLE learning_prerequisites (
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    prerequisite_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (topic_id, prerequisite_id),
    CHECK (topic_id <> prerequisite_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX learning_prerequisites_by_prerequisite ON learning_prerequisites (prerequisite_id);

-- Related topics are symmetric: one row per pair, smaller id first.
CREATE TABLE learning_related (
    topic_a TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    topic_b TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (topic_a, topic_b),
    CHECK (topic_a < topic_b)
) STRICT, WITHOUT ROWID;
CREATE INDEX learning_related_by_b ON learning_related (topic_b);

CREATE TABLE learning_paths (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 2000),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

CREATE TABLE learning_path_topics (
    path_id TEXT NOT NULL REFERENCES learning_paths (id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (path_id, topic_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX learning_path_topics_by_topic ON learning_path_topics (topic_id);

-- Canonical notes linked to a topic (like project_notes).
CREATE TABLE learning_topic_notes (
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    note_id TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (topic_id, note_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX learning_topic_notes_by_note ON learning_topic_notes (note_id);

-- A learning session. At most one is open (ended_at NULL) at a time.
-- `starting_point` copies the stopping point it resumed from, so history
-- reads the same even after the earlier session is edited.
CREATE TABLE learning_sessions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    resumed_from_id TEXT REFERENCES learning_sessions (id) ON DELETE SET NULL CHECK (resumed_from_id IS NOT id),
    starting_point TEXT NOT NULL DEFAULT '' CHECK (length(starting_point) <= 1000),
    started_at INTEGER NOT NULL,
    ended_at INTEGER CHECK (ended_at IS NULL OR ended_at >= started_at),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 10000),
    insights TEXT NOT NULL DEFAULT '' CHECK (length(insights) <= 5000),
    questions_remaining TEXT NOT NULL DEFAULT '' CHECK (length(questions_remaining) <= 5000),
    next_step TEXT NOT NULL DEFAULT '' CHECK (length(next_step) <= 1000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE UNIQUE INDEX learning_sessions_one_open ON learning_sessions ((ended_at IS NULL)) WHERE ended_at IS NULL;
CREATE INDEX learning_sessions_by_topic ON learning_sessions (topic_id, started_at DESC);

-- Other topics covered in a session (its own topic is always covered).
CREATE TABLE learning_session_topics (
    session_id TEXT NOT NULL REFERENCES learning_sessions (id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    PRIMARY KEY (session_id, topic_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX learning_session_topics_by_topic ON learning_session_topics (topic_id);

CREATE TABLE learning_session_resources (
    session_id TEXT NOT NULL REFERENCES learning_sessions (id) ON DELETE CASCADE,
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    PRIMARY KEY (session_id, resource_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX learning_session_resources_by_resource ON learning_session_resources (resource_id);

-- Learning preferences. Progress display is off unless the user opts in.
CREATE TABLE learning_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    show_progress INTEGER NOT NULL DEFAULT 0 CHECK (show_progress IN (0, 1)),
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
INSERT INTO learning_settings (id) VALUES (1);

-- Inbox captures converted into topics (single use; the capture is kept).
CREATE TABLE learning_inbox_conversions (
    inbox_item_id TEXT PRIMARY KEY NOT NULL REFERENCES inbox_items (id) ON DELETE RESTRICT,
    topic_id TEXT REFERENCES learning_topics (id) ON DELETE SET NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    converted_at INTEGER NOT NULL
) STRICT;
CREATE INDEX learning_inbox_conversions_by_topic ON learning_inbox_conversions (topic_id)
    WHERE topic_id IS NOT NULL;

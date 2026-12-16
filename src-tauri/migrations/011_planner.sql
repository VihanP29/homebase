-- M2 Daily Planner (owner: Agent F). Daily plans with priorities and an
-- available-time window, end-of-day reviews with per-task outcomes (history
-- is kept; a later review of the same day adds rows, never rewrites), and
-- focus sessions with an event log for pauses and idempotent retries.
-- Planned time itself lives in `time_blocks` (009, lead-owned).

-- One plan per local date. The available window is in wall-clock minutes of
-- that date (0 = midnight, 1440 = the next midnight); its length in real time
-- is computed in the requesting zone, so a DST day has 23 or 25 hours.
CREATE TABLE daily_plans (
    local_date TEXT PRIMARY KEY NOT NULL
        CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    available_start_minute INTEGER NOT NULL CHECK (available_start_minute BETWEEN 0 AND 1439),
    available_end_minute INTEGER NOT NULL CHECK (available_end_minute BETWEEN 1 AND 1440),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 10000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision BETWEEN 1 AND 9007199254740991),
    CHECK (available_end_minute > available_start_minute)
) STRICT;

-- The day's most important tasks, in order. Deleting a task drops it here.
CREATE TABLE daily_plan_priorities (
    local_date TEXT NOT NULL REFERENCES daily_plans (local_date) ON DELETE CASCADE,
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 4),
    PRIMARY KEY (local_date, task_id),
    UNIQUE (local_date, position)
) STRICT, WITHOUT ROWID;

CREATE INDEX daily_plan_priorities_by_task ON daily_plan_priorities (task_id);

-- An end-of-day review. The id is client-generated so a retried submit
-- applies its outcomes once. Totals are a snapshot at review time.
CREATE TABLE daily_reviews (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    local_date TEXT NOT NULL CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),
    reflection TEXT NOT NULL DEFAULT '' CHECK (length(reflection) <= 10000),
    planned_minutes INTEGER NOT NULL CHECK (planned_minutes >= 0),
    actual_minutes INTEGER NOT NULL CHECK (actual_minutes >= 0),
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX daily_reviews_by_date ON daily_reviews (local_date, created_at);

-- One row per reviewed task. `task_title` keeps the history readable after
-- the task is deleted. `rolled_to` is set exactly when the user chose to roll
-- the task forward; `previous_planned_date` records what the review changed.
CREATE TABLE daily_review_items (
    review_id TEXT NOT NULL REFERENCES daily_reviews (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    task_title TEXT NOT NULL CHECK (length(trim(task_title)) BETWEEN 1 AND 500),
    outcome TEXT NOT NULL CHECK (outcome IN ('done', 'rolled', 'unplanned', 'kept')),
    rolled_to TEXT CHECK (rolled_to IS NULL OR (length(rolled_to) = 10 AND date(rolled_to) IS rolled_to)),
    previous_planned_date TEXT
        CHECK (previous_planned_date IS NULL OR (length(previous_planned_date) = 10 AND date(previous_planned_date) IS previous_planned_date)),
    PRIMARY KEY (review_id, position),
    CHECK ((outcome = 'rolled') = (rolled_to IS NOT NULL))
) STRICT, WITHOUT ROWID;

CREATE INDEX daily_review_items_by_task ON daily_review_items (task_id) WHERE task_id IS NOT NULL;

-- Focus sessions. At most one is running or paused (partial unique index).
-- Actual focused time = ended_at (or now) - started_at - paused_ms, where
-- paused_ms accumulates closed pauses and paused_at marks an open pause.
CREATE TABLE focus_sessions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    block_id TEXT REFERENCES time_blocks (id) ON DELETE SET NULL,
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    mode TEXT NOT NULL CHECK (mode IN ('deep_work', 'pomodoro', 'short_break', 'long_break')),
    planned_minutes INTEGER NOT NULL CHECK (planned_minutes BETWEEN 1 AND 240),
    state TEXT NOT NULL CHECK (state IN ('running', 'paused', 'completed', 'skipped')),
    started_at INTEGER NOT NULL,
    paused_at INTEGER,
    paused_ms INTEGER NOT NULL DEFAULT 0 CHECK (paused_ms >= 0),
    ended_at INTEGER,
    local_date TEXT NOT NULL CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((state = 'paused') = (paused_at IS NOT NULL)),
    CHECK ((state IN ('completed', 'skipped')) = (ended_at IS NOT NULL)),
    CHECK (paused_at IS NULL OR paused_at >= started_at),
    CHECK (ended_at IS NULL OR ended_at >= started_at + paused_ms)
) STRICT;

CREATE UNIQUE INDEX focus_sessions_one_active ON focus_sessions ((state IN ('running', 'paused')))
    WHERE state IN ('running', 'paused');
CREATE INDEX focus_sessions_by_start ON focus_sessions (started_at);
CREATE INDEX focus_sessions_by_date ON focus_sessions (local_date);
CREATE INDEX focus_sessions_by_block ON focus_sessions (block_id) WHERE block_id IS NOT NULL;

-- Each start, pause, resume and stop with its operation id. A retried
-- operation id is a no-op; the log is the session's pause history.
CREATE TABLE focus_session_events (
    operation_id TEXT PRIMARY KEY NOT NULL CHECK (length(operation_id) = 36),
    session_id TEXT NOT NULL REFERENCES focus_sessions (id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (action IN ('start', 'pause', 'resume', 'finish', 'stop', 'skip')),
    occurred_at INTEGER NOT NULL
) STRICT;

CREATE INDEX focus_session_events_by_session ON focus_session_events (session_id, occurred_at);

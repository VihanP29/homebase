-- M5 Agent R: goal links, habit occurrences, pause history and habit
-- reminders on top of 022's canonical `goals` and `habits` (ADR-050).
-- Adds a column, tables, indexes and triggers only; 001–025 are never altered.
-- Nothing here records failure: a day without a log is simply a day without
-- a log, a paused period is never a miss, and history is never erased.

-- Optional local wall time (HH:MM, in the habit's time zone) for a reminder
-- on the next due day. NULL: no reminder.
ALTER TABLE habits ADD COLUMN reminder_time TEXT
    CHECK (reminder_time IS NULL OR (length(reminder_time) = 5 AND reminder_time GLOB '[0-2][0-9]:[0-5][0-9]'));

-- Goal links. Each is a plain join; removing the link never touches the
-- target, and permanently deleting a target removes only its link rows.
CREATE TABLE goal_projects (
    goal_id TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (goal_id, project_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX goal_projects_by_project ON goal_projects (project_id);

CREATE TABLE goal_tasks (
    goal_id TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (goal_id, task_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX goal_tasks_by_task ON goal_tasks (task_id);

CREATE TABLE goal_milestones (
    goal_id TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    milestone_id TEXT NOT NULL REFERENCES milestones (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (goal_id, milestone_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX goal_milestones_by_milestone ON goal_milestones (milestone_id);

CREATE TABLE goal_habits (
    goal_id TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    habit_id TEXT NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (goal_id, habit_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX goal_habits_by_habit ON goal_habits (habit_id);

-- One row per habit and local day (in the habit's time zone) with at least
-- one completion. Logging sets the day's count (idempotent); unlogging
-- removes the row. Missing days have no row and are never penalized.
CREATE TABLE habit_occurrences (
    habit_id TEXT NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
    local_date TEXT NOT NULL CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    count INTEGER NOT NULL CHECK (count BETWEEN 1 AND 50),
    recorded_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (habit_id, local_date)
) STRICT, WITHOUT ROWID;

-- Pause history. A pause covers the local days `paused_on` through
-- `resumed_on` (inclusive; open while `resumed_at` is NULL). Those days are
-- never counted as missed. Resuming closes the row; rows are never deleted,
-- so the habit's history survives any number of pauses.
CREATE TABLE habit_pauses (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    habit_id TEXT NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
    paused_at INTEGER NOT NULL,
    paused_on TEXT NOT NULL CHECK (length(paused_on) = 10 AND date(paused_on) IS paused_on),
    resumed_at INTEGER,
    resumed_on TEXT CHECK (resumed_on IS NULL OR (length(resumed_on) = 10 AND date(resumed_on) IS resumed_on)),
    CHECK ((resumed_at IS NULL) = (resumed_on IS NULL)),
    CHECK (resumed_at IS NULL OR resumed_at >= paused_at),
    CHECK (resumed_on IS NULL OR resumed_on >= paused_on)
) STRICT;
CREATE INDEX habit_pauses_by_habit ON habit_pauses (habit_id, paused_at);
-- At most one open pause per habit.
CREATE UNIQUE INDEX habit_pauses_one_open ON habit_pauses (habit_id) WHERE resumed_at IS NULL;

-- The one-off reminder created (through `reminders::create`) for a habit's
-- due day. The row is written before the reminder in its own transaction, so
-- a restart or retry reuses the same reminder id and never duplicates it.
-- `confirmed_at` is set once the reminder exists: an unconfirmed row whose
-- reminder is missing is retried with the same id, while a confirmed row whose
-- reminder is missing means the user deleted it, and it is not recreated.
-- `reminder_id` is intentionally not a foreign key: the reminder row is
-- created after this one, in its own transaction.
CREATE TABLE habit_reminders (
    habit_id TEXT NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
    due_date TEXT NOT NULL CHECK (length(due_date) = 10 AND date(due_date) IS due_date),
    reminder_id TEXT NOT NULL UNIQUE CHECK (length(reminder_id) = 36),
    fire_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    confirmed_at INTEGER,
    PRIMARY KEY (habit_id, due_date)
) STRICT, WITHOUT ROWID;

-- Keep 022's `paused_at` and the open pause row in step.
CREATE TRIGGER habits_pause_matches_history BEFORE UPDATE OF state ON habits
WHEN NEW.state = 'paused' AND NEW.paused_at IS NULL
BEGIN
    SELECT RAISE(ABORT, 'paused habit needs paused_at');
END;

-- M2 Agent G: recurring task series, their occurrences, reminders, the
-- reminder delivery log and the notification preference.
--
-- A series is a template plus a rule. Each occurrence is a real `tasks` row
-- linked through `recurrence_occurrences`, so completion, history, search and
-- every task surface work unchanged. Completing one occurrence never touches
-- another row. Rust enforces every invariant with a field-level error first;
-- CHECKs are the last line of defense.

CREATE TABLE recurrence_series (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    -- Template copied into each new occurrence.
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 500),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 20000),
    list_id TEXT NOT NULL REFERENCES task_lists (id) ON DELETE RESTRICT,
    priority INTEGER CHECK (priority IS NULL OR priority BETWEEN 1 AND 3),
    estimate_minutes INTEGER CHECK (estimate_minutes IS NULL OR estimate_minutes BETWEEN 1 AND 10080),
    -- Display names, normalized by Rust (at most 20 tags of 60 characters).
    tags_json TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(tags_json) AND json_type(tags_json) = 'array' AND length(tags_json) <= 2000),
    -- Rule. Weekdays are a bitmask, Monday = 1 ... Sunday = 64.
    frequency TEXT NOT NULL CHECK (frequency IN ('daily', 'weekly', 'monthly', 'yearly')),
    interval INTEGER NOT NULL DEFAULT 1 CHECK (interval BETWEEN 1 AND 365),
    weekdays INTEGER NOT NULL DEFAULT 0 CHECK (weekdays BETWEEN 0 AND 127),
    month_day INTEGER CHECK (month_day IS NULL OR month_day BETWEEN 1 AND 31),
    month INTEGER CHECK (month IS NULL OR month BETWEEN 1 AND 12),
    start_date TEXT NOT NULL CHECK (length(start_date) = 10 AND date(start_date) IS start_date),
    until_date TEXT CHECK (until_date IS NULL OR (length(until_date) = 10 AND date(until_date) IS until_date)),
    max_count INTEGER CHECK (max_count IS NULL OR max_count BETWEEN 1 AND 1000),
    -- Which task date an occurrence date sets.
    anchor TEXT NOT NULL CHECK (anchor IN ('due', 'planned')),
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),
    -- Last rule date already considered by materialization.
    materialized_through TEXT CHECK (materialized_through IS NULL
        OR (length(materialized_through) = 10 AND date(materialized_through) IS materialized_through)),
    state TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'paused', 'ended')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((frequency = 'weekly') = (weekdays <> 0)),
    CHECK ((frequency IN ('monthly', 'yearly')) = (month_day IS NOT NULL)),
    CHECK ((frequency = 'yearly') = (month IS NOT NULL)),
    CHECK (until_date IS NULL OR until_date >= start_date)
) STRICT;

CREATE INDEX recurrence_series_by_state ON recurrence_series (state);

-- One row per materialized rule date. The row outlives its task: when the
-- task is permanently deleted `task_id` becomes NULL and the date is never
-- generated again. `detached` marks an occurrence edited on its own, which
-- series edits leave alone. `state` is `cancelled` when a series edit or end
-- removed a future, untouched occurrence (its task is archived, not deleted).
CREATE TABLE recurrence_occurrences (
    series_id TEXT NOT NULL REFERENCES recurrence_series (id) ON DELETE CASCADE,
    occurrence_date TEXT NOT NULL
        CHECK (length(occurrence_date) = 10 AND date(occurrence_date) IS occurrence_date),
    task_id TEXT UNIQUE REFERENCES tasks (id) ON DELETE SET NULL,
    state TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'skipped', 'cancelled')),
    detached INTEGER NOT NULL DEFAULT 0 CHECK (detached IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (series_id, occurrence_date)
) STRICT, WITHOUT ROWID;

CREATE INDEX recurrence_occurrences_by_task ON recurrence_occurrences (task_id) WHERE task_id IS NOT NULL;

-- A reminder fires at a local date and wall time in a zone; `fire_at` is the
-- resolved instant (ADR-033). `due_at` is the next instant the scheduler acts
-- on: `fire_at` while scheduled, `snoozed_until` while snoozed, NULL once
-- delivered, missed or dismissed. Links are typed and at most one is set.
-- `calendar_event_id` has no foreign key yet: calendar events arrive on
-- another branch (Agent E) and the lead adds the constraint at integration.
CREATE TABLE reminders (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
    local_date TEXT NOT NULL CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    local_time TEXT NOT NULL CHECK (length(local_time) = 5 AND local_time GLOB '[0-2][0-9]:[0-5][0-9]'),
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),
    fire_at INTEGER NOT NULL,
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    time_block_id TEXT REFERENCES time_blocks (id) ON DELETE SET NULL,
    calendar_event_id TEXT CHECK (calendar_event_id IS NULL OR length(calendar_event_id) = 36),
    state TEXT NOT NULL DEFAULT 'scheduled'
        CHECK (state IN ('scheduled', 'snoozed', 'delivered', 'missed', 'dismissed')),
    due_at INTEGER,
    snoozed_until INTEGER,
    delivered_at INTEGER,
    dismissed_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((task_id IS NOT NULL) + (time_block_id IS NOT NULL) + (calendar_event_id IS NOT NULL) <= 1),
    CHECK ((state IN ('scheduled', 'snoozed')) = (due_at IS NOT NULL)),
    CHECK ((state = 'snoozed') = (snoozed_until IS NOT NULL)),
    CHECK (state <> 'scheduled' OR due_at = fire_at),
    CHECK (state <> 'snoozed' OR due_at = snoozed_until),
    CHECK ((state = 'dismissed') = (dismissed_at IS NOT NULL))
) STRICT;

CREATE INDEX reminders_by_due ON reminders (due_at) WHERE due_at IS NOT NULL;
CREATE INDEX reminders_by_state ON reminders (state, fire_at);
CREATE INDEX reminders_by_task ON reminders (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX reminders_by_block ON reminders (time_block_id) WHERE time_block_id IS NOT NULL;

-- One row per (reminder, due instant): a retried or concurrent delivery of
-- the same due instant records nothing new, so a reminder fires at most once
-- per time it is due.
CREATE TABLE reminder_deliveries (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    reminder_id TEXT NOT NULL REFERENCES reminders (id) ON DELETE CASCADE,
    due_at INTEGER NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('delivered', 'missed', 'suppressed', 'failed')),
    recorded_at INTEGER NOT NULL,
    UNIQUE (reminder_id, due_at)
) STRICT;

CREATE INDEX reminder_deliveries_by_reminder ON reminder_deliveries (reminder_id, recorded_at);

-- Single-row preference: whether due reminders show a native notification.
-- When off, reminders still move to delivered and appear in Homebase.
CREATE TABLE reminder_preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    notifications_enabled INTEGER NOT NULL DEFAULT 1 CHECK (notifications_enabled IN (0, 1)),
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

INSERT INTO reminder_preferences (id) VALUES (1);

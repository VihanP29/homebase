-- M2 shared contract (lead-owned): time blocks. One record is drawn by the
-- Planner, the Calendar and Home itinerary widgets. Categories are the
-- user's areas (ADR-033), so blocks, events and tasks share one palette.
-- Instants are UTC epoch milliseconds; `time_zone` and `local_date` record
-- the wall-clock intent so a block keeps its local time across DST.

CREATE TABLE time_blocks (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('task', 'focus', 'personal', 'routine', 'break')),
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),
    local_date TEXT NOT NULL CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    start_time TEXT NOT NULL CHECK (length(start_time) = 5),
    duration_minutes INTEGER NOT NULL CHECK (duration_minutes BETWEEN 5 AND 1440),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 10000),
    status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'done', 'skipped')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    -- A task block keeps its title when the task is permanently deleted.
    CHECK (end_ms > start_ms)
) STRICT;

CREATE INDEX time_blocks_by_start ON time_blocks (start_ms, end_ms);
CREATE INDEX time_blocks_by_date ON time_blocks (local_date);
CREATE INDEX time_blocks_by_task ON time_blocks (task_id) WHERE task_id IS NOT NULL;

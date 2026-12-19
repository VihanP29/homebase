-- M5 Agent P (timeline). Adds only; never alters 001–022.
--
-- Recording policy: one optional row per activity event type. A missing row
-- means "record" (on by default), always subject to the global Record activity
-- setting in `settings`. Turning a kind off affects future events only.
CREATE TABLE timeline_policy (
    id INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    -- Guards concurrent edits of the whole per-kind policy.
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    updated_at INTEGER
) STRICT;
INSERT INTO timeline_policy (id, revision, updated_at) VALUES (1, 0, NULL);

CREATE TABLE timeline_kind_policy (
    event_type TEXT PRIMARY KEY NOT NULL CHECK (length(event_type) BETWEEN 1 AND 80),
    recording INTEGER NOT NULL CHECK (recording IN (0, 1)),
    updated_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- Manual timeline entries written by the user. They are explicit content, so
-- the activity recording setting does not gate them. Private by default:
-- outside the Timeline workspace (widgets, exports) a private entry shows only
-- "Private entry" and never its note.
CREATE TABLE timeline_entries (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    local_date TEXT NOT NULL CHECK (length(local_date) = 10 AND date(local_date) IS local_date),
    -- Optional wall time (HH:MM) for ordering within the day.
    local_time TEXT CHECK (local_time IS NULL OR (length(local_time) = 5
        AND local_time GLOB '[0-2][0-9]:[0-5][0-9]' AND local_time <= '23:59')),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 5000),
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    privacy TEXT NOT NULL DEFAULT 'private' CHECK (privacy IN ('private', 'standard')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
) STRICT;
CREATE INDEX timeline_entries_by_date ON timeline_entries (local_date, local_time);

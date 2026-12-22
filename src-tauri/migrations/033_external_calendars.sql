-- Opt-in read-only external calendar snapshots. Provider records never
-- own or update local calendar rows, task links, reminders, or search.
CREATE TABLE external_calendar_sources (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),

    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    last_synced_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
);

CREATE TABLE external_calendar_events (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    source_id TEXT NOT NULL REFERENCES external_calendar_sources (id) ON DELETE CASCADE,
    provider_uid TEXT NOT NULL CHECK (length(provider_uid) BETWEEN 1 AND 255),
    payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'object'),
    first_date TEXT NOT NULL CHECK (length(first_date) = 10),
    last_date TEXT CHECK (last_date IS NULL OR length(last_date) = 10),
    updated_at INTEGER NOT NULL,
    UNIQUE (source_id, provider_uid)
);
CREATE INDEX external_calendar_events_date ON external_calendar_events (first_date, last_date);

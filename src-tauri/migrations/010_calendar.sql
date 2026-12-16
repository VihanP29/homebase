-- M2 calendar (owner: Agent E). Local calendar events with an optional
-- recurrence rule, per-occurrence exceptions and ICS provenance.
--
-- Time semantics follow ADR-033: a timed event stores its local intent
-- (local start/end date, `HH:MM` wall times and an IANA zone) plus the
-- resolved UTC epoch-ms instants. An all-day event stores dates only
-- (`end_date` exclusive) and no instants: it is the same days in every zone.
-- Categories are the user's areas. Events are hard-deleted on an explicit,
-- confirmed user action (like time blocks); related tasks and areas are only
-- referenced and are never deleted with an event.

CREATE TABLE calendar_events (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 10000),
    location TEXT NOT NULL DEFAULT '' CHECK (length(location) <= 500),
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    all_day INTEGER NOT NULL CHECK (all_day IN (0, 1)),
    time_zone TEXT NOT NULL CHECK (length(time_zone) BETWEEN 1 AND 64),
    start_date TEXT NOT NULL CHECK (length(start_date) = 10 AND date(start_date) IS start_date),
    start_time TEXT CHECK (start_time IS NULL OR length(start_time) = 5),
    end_date TEXT NOT NULL CHECK (length(end_date) = 10 AND date(end_date) IS end_date),
    end_time TEXT CHECK (end_time IS NULL OR length(end_time) = 5),
    start_ms INTEGER,
    end_ms INTEGER,
    -- Canonical RRULE subset (see calendar::rule), NULL for a single event.
    rrule TEXT CHECK (rrule IS NULL OR (length(rrule) <= 200 AND rrule GLOB 'FREQ=*')),
    -- Last possible occurrence start date (UNTIL or the COUNT-th occurrence);
    -- NULL when the series is unbounded or not recurring. Range-query filter.
    series_end_date TEXT CHECK (series_end_date IS NULL OR date(series_end_date) IS series_end_date),
    -- ICS provenance: the UID of the imported VEVENT, for idempotent re-import.
    ics_uid TEXT UNIQUE CHECK (ics_uid IS NULL OR length(ics_uid) BETWEEN 1 AND 255),
    imported_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK (
        (all_day = 1 AND start_time IS NULL AND end_time IS NULL AND start_ms IS NULL AND end_ms IS NULL
            AND end_date > start_date)
        OR (all_day = 0 AND start_time IS NOT NULL AND end_time IS NOT NULL AND start_ms IS NOT NULL
            AND end_ms IS NOT NULL AND end_ms > start_ms)
    ),
    CHECK (rrule IS NOT NULL OR series_end_date IS NULL),
    CHECK (ics_uid IS NULL OR imported_at IS NOT NULL)
) STRICT;

CREATE INDEX calendar_events_by_start ON calendar_events (start_ms, end_ms) WHERE rrule IS NULL AND all_day = 0;
CREATE INDEX calendar_events_by_date ON calendar_events (start_date, end_date);
CREATE INDEX calendar_events_by_task ON calendar_events (task_id) WHERE task_id IS NOT NULL;

-- One row per changed occurrence of a recurring event, keyed by the
-- occurrence's original local start date (the RECURRENCE-ID). A cancelled
-- row is an EXDATE; otherwise the row replaces that occurrence's text and
-- timing (moved, resized or retitled). The all-day flag follows the series.
CREATE TABLE calendar_event_exceptions (
    event_id TEXT NOT NULL REFERENCES calendar_events (id) ON DELETE CASCADE,
    occurrence_date TEXT NOT NULL CHECK (length(occurrence_date) = 10 AND date(occurrence_date) IS occurrence_date),
    cancelled INTEGER NOT NULL CHECK (cancelled IN (0, 1)),
    title TEXT CHECK (title IS NULL OR length(trim(title)) BETWEEN 1 AND 200),
    notes TEXT CHECK (notes IS NULL OR length(notes) <= 10000),
    location TEXT CHECK (location IS NULL OR length(location) <= 500),
    time_zone TEXT CHECK (time_zone IS NULL OR length(time_zone) BETWEEN 1 AND 64),
    start_date TEXT CHECK (start_date IS NULL OR date(start_date) IS start_date),
    start_time TEXT CHECK (start_time IS NULL OR length(start_time) = 5),
    end_date TEXT CHECK (end_date IS NULL OR date(end_date) IS end_date),
    end_time TEXT CHECK (end_time IS NULL OR length(end_time) = 5),
    start_ms INTEGER,
    end_ms INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (event_id, occurrence_date),
    CHECK (
        (cancelled = 1 AND title IS NULL AND notes IS NULL AND location IS NULL AND time_zone IS NULL
            AND start_date IS NULL AND start_time IS NULL AND end_date IS NULL AND end_time IS NULL
            AND start_ms IS NULL AND end_ms IS NULL)
        OR (cancelled = 0 AND title IS NOT NULL AND notes IS NOT NULL AND location IS NOT NULL
            AND time_zone IS NOT NULL AND start_date IS NOT NULL AND end_date IS NOT NULL
            AND ((start_time IS NULL AND end_time IS NULL AND start_ms IS NULL AND end_ms IS NULL
                    AND end_date > start_date)
                OR (start_time IS NOT NULL AND end_time IS NOT NULL AND start_ms IS NOT NULL
                    AND end_ms IS NOT NULL AND end_ms > start_ms)))
    )
) STRICT, WITHOUT ROWID;

CREATE INDEX calendar_exceptions_by_start ON calendar_event_exceptions (start_ms, end_ms) WHERE start_ms IS NOT NULL;
CREATE INDEX calendar_exceptions_by_date ON calendar_event_exceptions (start_date, end_date) WHERE start_date IS NOT NULL;

-- Search (ADR-019): events are a registered entity type. The view is
-- recreated with every existing arm unchanged plus the calendar arm.
INSERT INTO search_entity_types (entity_type) VALUES ('calendar_event');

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
    FROM calendar_events;

-- Domain triggers re-read the row through search_sources, so the mapping is
-- defined once in the view.
CREATE TRIGGER search_calendar_after_insert AFTER INSERT ON calendar_events BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'calendar_event' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_calendar_after_update AFTER UPDATE OF title, notes, location, updated_at ON calendar_events BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'calendar_event' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO UPDATE SET
        title = excluded.title, body = excluded.body,
        visibility = excluded.visibility, updated_at = excluded.updated_at
    WHERE title IS NOT excluded.title OR body IS NOT excluded.body
       OR visibility IS NOT excluded.visibility OR updated_at IS NOT excluded.updated_at;
END;

CREATE TRIGGER search_calendar_after_delete AFTER DELETE ON calendar_events BEGIN
    DELETE FROM search_documents WHERE entity_type = 'calendar_event' AND entity_id = OLD.id;
END;

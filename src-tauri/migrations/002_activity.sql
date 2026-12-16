CREATE TABLE activity_events (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    event_type TEXT NOT NULL CHECK (length(event_type) BETWEEN 1 AND 80),
    occurred_at INTEGER NOT NULL,
    entity_type TEXT NOT NULL CHECK (length(entity_type) BETWEEN 1 AND 80),
    entity_id TEXT NOT NULL CHECK (length(entity_id) = 36),
    privacy TEXT NOT NULL DEFAULT 'private' CHECK (privacy IN ('private', 'general')),
    metadata_json TEXT NOT NULL DEFAULT '{}' CHECK (
        length(metadata_json) <= 1024 AND json_valid(metadata_json) AND json_type(metadata_json) = 'object'
    ),
    hidden_at INTEGER,
    operation_id TEXT CHECK (operation_id IS NULL OR length(operation_id) = 36),
    UNIQUE (event_type, operation_id)
) STRICT;

CREATE INDEX activity_by_time ON activity_events (occurred_at DESC, id);

-- M1 shared contract (lead-owned): tags used by tasks and Inbox captures, and
-- the activity area link named in DATA_MODEL. Entity tag joins live in the
-- owning module's migration (task_tags in 005, inbox_item_tags in 006).

CREATE TABLE tags (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 60),
    -- Rust normalizes (trim, collapse whitespace, Unicode lowercase).
    normalized_name TEXT NOT NULL UNIQUE CHECK (length(normalized_name) BETWEEN 1 AND 240),
    created_at INTEGER NOT NULL
) STRICT;

ALTER TABLE activity_events ADD COLUMN area_id TEXT REFERENCES areas (id) ON DELETE SET NULL;

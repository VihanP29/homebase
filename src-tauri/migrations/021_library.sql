-- M4 Agent N: library enrichment on top of 013/016 `resources` and 017's
-- `resource_collections`, `collection_resources` and `topic_resources`.
-- Adds columns, tables and indexes only; 013–017 are never altered.
-- No network work: titles and types stay derived from the URL or file name.

-- Optional estimated duration and where the user stopped (free text such as
-- `12:30` or `page 42`). These have their own revision so editing them never
-- conflicts with an open edit of the resource's title, URL or tags.
ALTER TABLE resources ADD COLUMN estimated_minutes INTEGER
    CHECK (estimated_minutes IS NULL OR estimated_minutes BETWEEN 1 AND 100000);
ALTER TABLE resources ADD COLUMN resume_position TEXT
    CHECK (resume_position IS NULL OR length(trim(resume_position)) BETWEEN 1 AND 100);
ALTER TABLE resources ADD COLUMN resume_updated_at INTEGER;
ALTER TABLE resources ADD COLUMN details_revision INTEGER NOT NULL DEFAULT 0
    CHECK (details_revision BETWEEN 0 AND 9007199254740991);

CREATE INDEX resources_by_opened ON resources (last_opened_at DESC)
    WHERE last_opened_at IS NOT NULL AND archived_at IS NULL;
CREATE INDEX resources_by_resume ON resources (resume_updated_at DESC)
    WHERE resume_position IS NOT NULL;

-- Notes on a resource, optionally pinned to a place in it.
CREATE TABLE resource_annotations (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    body TEXT NOT NULL CHECK (length(trim(body)) BETWEEN 1 AND 5000),
    position_label TEXT CHECK (position_label IS NULL OR length(trim(position_label)) BETWEEN 1 AND 100),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE INDEX resource_annotations_by_resource ON resource_annotations (resource_id, created_at);

-- A note refers to a resource without copying it.
CREATE TABLE note_resources (
    note_id TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (note_id, resource_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX note_resources_by_resource ON note_resources (resource_id);

-- Duplicate hints the user said are different resources. The pair is
-- stored once, smaller id first.
CREATE TABLE resource_duplicate_dismissals (
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    other_resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (resource_id, other_resource_id),
    CHECK (resource_id < other_resource_id)
) STRICT, WITHOUT ROWID;

-- Collections list in their user order.
CREATE INDEX resource_collections_by_order ON resource_collections (sort_order, title)
    WHERE archived_at IS NULL;
CREATE INDEX collection_resources_by_position ON collection_resources (collection_id, position);

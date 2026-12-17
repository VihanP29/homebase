-- M3 Agent J: library resource details on top of 013's canonical `resources`
-- and `project_resources` rows. Adds columns, tables and indexes only; 013 is
-- never altered. No network work: `link_broken_at` is set only by the user.

-- What the resource is, for Library filters. Inferred on create, then the
-- user's choice.
ALTER TABLE resources ADD COLUMN content_type TEXT NOT NULL DEFAULT 'website'
    CHECK (content_type IN ('article', 'video', 'website', 'pdf', 'image', 'file', 'documentation',
                            'repository', 'podcast', 'course', 'book', 'other'));
ALTER TABLE resources ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1));
ALTER TABLE resources ADD COLUMN reading_status TEXT NOT NULL DEFAULT 'unread'
    CHECK (reading_status IN ('unread', 'in_progress', 'done'));
-- Last time the user opened the resource from Homebase.
ALTER TABLE resources ADD COLUMN last_opened_at INTEGER;
-- When the user marked a link as broken (NULL: not marked).
ALTER TABLE resources ADD COLUMN link_broken_at INTEGER;

CREATE INDEX resources_by_attachment ON resources (attachment_id) WHERE attachment_id IS NOT NULL;
CREATE INDEX resources_by_updated ON resources (updated_at DESC);

-- Shared tags (004) on resources.
CREATE TABLE resource_tags (
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (resource_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX resource_tags_by_tag ON resource_tags (tag_id);

-- Provenance for an Inbox capture converted into a resource. 006's
-- `inbox_conversions` only allows task and note targets and is never altered,
-- so resource conversions are recorded here. Single use per capture; a retry
-- with the same operation returns the same resource. `created_resource` is 0
-- when the capture matched an existing resource (duplicate URL or file).
CREATE TABLE resource_inbox_conversions (
    inbox_item_id TEXT PRIMARY KEY NOT NULL REFERENCES inbox_items (id) ON DELETE RESTRICT,
    resource_id TEXT REFERENCES resources (id) ON DELETE SET NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    created_resource INTEGER NOT NULL CHECK (created_resource IN (0, 1)),
    converted_at INTEGER NOT NULL
) STRICT;
CREATE INDEX resource_inbox_conversions_by_resource ON resource_inbox_conversions (resource_id)
    WHERE resource_id IS NOT NULL;

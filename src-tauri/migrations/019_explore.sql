-- M4 Agent L: Explore details on top of 017's canonical `explore_items`
-- (ADR-045). Adds columns, tables, indexes and triggers only; 013–017 are
-- never altered. Explore carries no deadlines, due dates or overdue state
-- (PROJECT_BRIEF §11): nothing here records an obligation.

-- Bookmarked items sort first and feed the saved-places widget. NULL: not
-- bookmarked.
ALTER TABLE explore_items ADD COLUMN bookmarked_at INTEGER;
CREATE INDEX explore_items_by_bookmark ON explore_items (bookmarked_at DESC)
    WHERE bookmarked_at IS NOT NULL AND archived_at IS NULL;
CREATE INDEX explore_items_by_resource ON explore_items (resource_id) WHERE resource_id IS NOT NULL;
CREATE INDEX explore_items_by_image ON explore_items (image_attachment_id)
    WHERE image_attachment_id IS NOT NULL;

-- Shared tags (004) on Explore items.
CREATE TABLE explore_item_tags (
    explore_item_id TEXT NOT NULL REFERENCES explore_items (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (explore_item_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX explore_item_tags_by_tag ON explore_item_tags (tag_id);

-- Every time the user marked an item experienced. Revisiting (returning an
-- experienced item to saved) keeps these rows, so history is never lost.
CREATE TABLE explore_experiences (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    explore_item_id TEXT NOT NULL REFERENCES explore_items (id) ON DELETE CASCADE,
    experienced_at INTEGER NOT NULL
) STRICT;
CREATE INDEX explore_experiences_by_item ON explore_experiences (explore_item_id, experienced_at);

-- Intentional conversions into a task or a project. The Explore item is kept;
-- each row is one explicit user action (operation id is single use). A
-- deleted target leaves the record with a NULL link.
CREATE TABLE explore_conversions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    explore_item_id TEXT NOT NULL REFERENCES explore_items (id) ON DELETE CASCADE,
    target_type TEXT NOT NULL CHECK (target_type IN ('task', 'project')),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    converted_at INTEGER NOT NULL,
    CHECK (task_id IS NULL OR target_type = 'task'),
    CHECK (project_id IS NULL OR target_type = 'project')
) STRICT;
CREATE INDEX explore_conversions_by_item ON explore_conversions (explore_item_id, converted_at);
CREATE INDEX explore_conversions_by_task ON explore_conversions (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX explore_conversions_by_project ON explore_conversions (project_id) WHERE project_id IS NOT NULL;

-- Provenance for an Inbox capture converted into an Explore item. 006's
-- `inbox_conversions` allows only tasks and notes and is never altered.
CREATE TABLE explore_inbox_conversions (
    inbox_item_id TEXT PRIMARY KEY NOT NULL REFERENCES inbox_items (id) ON DELETE RESTRICT,
    explore_item_id TEXT REFERENCES explore_items (id) ON DELETE SET NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    converted_at INTEGER NOT NULL
) STRICT;
CREATE INDEX explore_inbox_conversions_by_item ON explore_inbox_conversions (explore_item_id)
    WHERE explore_item_id IS NOT NULL;

-- An Explore image is a managed attachment. Attachment cleanup (006) must
-- never remove one that an Explore item still shows; until cleanup lists
-- `explore_items` as an owner, deleting such a row aborts the cleanup
-- transaction (before any file is removed) instead of losing the image.
CREATE TRIGGER explore_items_keep_image BEFORE DELETE ON attachments
WHEN EXISTS (SELECT 1 FROM explore_items WHERE image_attachment_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'attachment is an Explore image');
END;

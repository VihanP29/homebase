-- M4 shared contract (lead-owned, ADR-045): the core rows of learning
-- topics, Explore items and resource collections, their links to projects
-- and resources, and board placements for them. Owners extend these in
-- 018 learning (K), 019 explore (L), 020 recommendations (M), 021 library (N).
--
-- Leisure and curiosity carry no deadlines: no due dates on topics or
-- Explore items (PROJECT_BRIEF §10–12).

CREATE TABLE learning_topics (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 5000),
    motivation TEXT NOT NULL DEFAULT '' CHECK (length(motivation) <= 2000),
    category TEXT NOT NULL DEFAULT '' CHECK (length(category) <= 80),
    state TEXT NOT NULL DEFAULT 'curious'
        CHECK (state IN ('curious', 'queued', 'exploring', 'in_progress', 'completed', 'revisit_later')),
    understanding TEXT NOT NULL DEFAULT '' CHECK (length(understanding) <= 5000),
    next_step TEXT NOT NULL DEFAULT '' CHECK (length(next_step) <= 1000),
    interest_level INTEGER CHECK (interest_level IS NULL OR interest_level BETWEEN 1 AND 5),
    estimated_minutes INTEGER CHECK (estimated_minutes IS NULL OR estimated_minutes BETWEEN 1 AND 100000),
    -- A knowledge board: a custom-space root board owned by this topic.
    board_id TEXT UNIQUE REFERENCES boards (id) ON DELETE SET NULL,
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    queue_position INTEGER,
    last_session_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE INDEX learning_topics_by_state ON learning_topics (state, sort_order) WHERE archived_at IS NULL;
CREATE INDEX learning_topics_by_queue ON learning_topics (queue_position) WHERE queue_position IS NOT NULL;

CREATE TABLE project_topics (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, topic_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX project_topics_by_topic ON project_topics (topic_id);

-- A resource belongs to many topics without duplication (PROJECT_BRIEF §14).
CREATE TABLE topic_resources (
    topic_id TEXT NOT NULL REFERENCES learning_topics (id) ON DELETE CASCADE,
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (topic_id, resource_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX topic_resources_by_resource ON topic_resources (resource_id);

CREATE TABLE explore_items (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    category TEXT NOT NULL CHECK (category IN (
        'movie_tv', 'book', 'podcast', 'video', 'article', 'restaurant', 'place', 'travel', 'hobby',
        'recipe', 'interest', 'startup_idea', 'question', 'inspiration', 'try')),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 5000),
    url TEXT CHECK (url IS NULL OR length(url) BETWEEN 8 AND 2048),
    -- The same video or article as a Library resource, when there is one.
    resource_id TEXT REFERENCES resources (id) ON DELETE SET NULL,
    image_attachment_id TEXT REFERENCES attachments (id) ON DELETE SET NULL,
    estimated_minutes INTEGER CHECK (estimated_minutes IS NULL OR estimated_minutes BETWEEN 1 AND 100000),
    -- 0 free, 1 low, 2 medium, 3 high; NULL unknown.
    cost_level INTEGER CHECK (cost_level IS NULL OR cost_level BETWEEN 0 AND 3),
    location TEXT CHECK (location IS NULL OR length(location) BETWEEN 1 AND 300),
    interest_level INTEGER CHECK (interest_level IS NULL OR interest_level BETWEEN 1 AND 5),
    setting TEXT CHECK (setting IS NULL OR setting IN ('indoor', 'outdoor', 'either')),
    medium TEXT CHECK (medium IS NULL OR medium IN ('digital', 'physical', 'either')),
    energy TEXT CHECK (energy IS NULL OR energy IN ('low', 'medium', 'high')),
    state TEXT NOT NULL DEFAULT 'saved' CHECK (state IN ('saved', 'experienced')),
    experienced_at INTEGER,
    last_viewed_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((state = 'experienced') = (experienced_at IS NOT NULL))
) STRICT;
CREATE INDEX explore_items_by_category ON explore_items (category, state) WHERE archived_at IS NULL;

CREATE TABLE resource_collections (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 2000),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

CREATE TABLE collection_resources (
    collection_id TEXT NOT NULL REFERENCES resource_collections (id) ON DELETE CASCADE,
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (collection_id, resource_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX collection_resources_by_resource ON collection_resources (resource_id);

-- Board placements gain topic, Explore item and collection cards. SQLite
-- cannot widen a CHECK in place, so board_items is rebuilt. Foreign keys
-- stay on during migrations, and dropping board_items would cascade to its
-- connectors, so connectors are saved and restored around the rebuild. The
-- new table's self-reference names board_items_new until the rename, so
-- dropping the old table never touches the copied rows.
CREATE TABLE board_connectors_m4_copy AS SELECT * FROM board_connectors;
DROP TABLE board_connectors;

CREATE TABLE board_items_new (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    board_id TEXT NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN (
        'task', 'note', 'milestone', 'resource', 'attachment', 'board', 'project', 'inbox_item',
        'learning_topic', 'explore_item', 'collection',
        'code', 'table', 'shape', 'column', 'group', 'label', 'decision_log')),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    note_id TEXT REFERENCES notes (id) ON DELETE SET NULL,
    milestone_id TEXT REFERENCES milestones (id) ON DELETE SET NULL,
    resource_id TEXT REFERENCES resources (id) ON DELETE SET NULL,
    attachment_id TEXT REFERENCES attachments (id) ON DELETE SET NULL,
    child_board_id TEXT REFERENCES boards (id) ON DELETE RESTRICT,
    project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    inbox_item_id TEXT REFERENCES inbox_items (id) ON DELETE SET NULL,
    learning_topic_id TEXT REFERENCES learning_topics (id) ON DELETE SET NULL,
    explore_item_id TEXT REFERENCES explore_items (id) ON DELETE SET NULL,
    collection_id TEXT REFERENCES resource_collections (id) ON DELETE SET NULL,
    parent_item_id TEXT REFERENCES board_items_new (id) ON DELETE SET NULL CHECK (parent_item_id IS NOT id),
    content TEXT NOT NULL DEFAULT '{}' CHECK (length(content) <= 65536 AND json_valid(content)),
    x INTEGER NOT NULL CHECK (x BETWEEN -1000000 AND 1000000),
    y INTEGER NOT NULL CHECK (y BETWEEN -1000000 AND 1000000),
    width INTEGER NOT NULL CHECK (width BETWEEN 40 AND 4000),
    height INTEGER NOT NULL CHECK (height BETWEEN 24 AND 4000),
    z INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((task_id IS NOT NULL) + (note_id IS NOT NULL) + (milestone_id IS NOT NULL)
         + (resource_id IS NOT NULL) + (attachment_id IS NOT NULL) + (child_board_id IS NOT NULL)
         + (project_id IS NOT NULL) + (inbox_item_id IS NOT NULL) + (learning_topic_id IS NOT NULL)
         + (explore_item_id IS NOT NULL) + (collection_id IS NOT NULL) <= 1),
    CHECK (task_id IS NULL OR kind = 'task'),
    CHECK (note_id IS NULL OR kind = 'note'),
    CHECK (milestone_id IS NULL OR kind = 'milestone'),
    CHECK (resource_id IS NULL OR kind = 'resource'),
    CHECK (attachment_id IS NULL OR kind = 'attachment'),
    CHECK (child_board_id IS NULL OR kind = 'board'),
    CHECK (project_id IS NULL OR kind = 'project'),
    CHECK (inbox_item_id IS NULL OR kind = 'inbox_item'),
    CHECK (learning_topic_id IS NULL OR kind = 'learning_topic'),
    CHECK (explore_item_id IS NULL OR kind = 'explore_item'),
    CHECK (collection_id IS NULL OR kind = 'collection')
) STRICT;
INSERT INTO board_items_new (id, board_id, kind, task_id, note_id, milestone_id, resource_id, attachment_id,
        child_board_id, project_id, inbox_item_id, parent_item_id, content, x, y, width, height, z,
        created_at, updated_at, revision)
    SELECT id, board_id, kind, task_id, note_id, milestone_id, resource_id, attachment_id,
        child_board_id, project_id, inbox_item_id, parent_item_id, content, x, y, width, height, z,
        created_at, updated_at, revision
    FROM board_items;
DROP TABLE board_items;
ALTER TABLE board_items_new RENAME TO board_items;

CREATE INDEX board_items_by_board ON board_items (board_id, z);
CREATE INDEX board_items_by_task ON board_items (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX board_items_by_child ON board_items (child_board_id) WHERE child_board_id IS NOT NULL;
CREATE INDEX board_items_by_parent ON board_items (parent_item_id) WHERE parent_item_id IS NOT NULL;
CREATE INDEX board_items_by_note ON board_items (note_id) WHERE note_id IS NOT NULL;
CREATE INDEX board_items_by_milestone ON board_items (milestone_id) WHERE milestone_id IS NOT NULL;
CREATE INDEX board_items_by_resource ON board_items (resource_id) WHERE resource_id IS NOT NULL;
CREATE INDEX board_items_by_attachment ON board_items (attachment_id) WHERE attachment_id IS NOT NULL;
CREATE INDEX board_items_by_project ON board_items (project_id) WHERE project_id IS NOT NULL;
CREATE INDEX board_items_by_inbox ON board_items (inbox_item_id) WHERE inbox_item_id IS NOT NULL;
CREATE INDEX board_items_by_topic ON board_items (learning_topic_id) WHERE learning_topic_id IS NOT NULL;
CREATE INDEX board_items_by_explore ON board_items (explore_item_id) WHERE explore_item_id IS NOT NULL;
CREATE INDEX board_items_by_collection ON board_items (collection_id) WHERE collection_id IS NOT NULL;

-- 015's container rule, recreated with the table.
CREATE TRIGGER board_items_parent_insert BEFORE INSERT ON board_items
WHEN NEW.parent_item_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM board_items p
    WHERE p.id = NEW.parent_item_id AND p.board_id = NEW.board_id AND p.kind IN ('group', 'column'))
BEGIN
    SELECT RAISE(ABORT, 'board item parent must be a container on the same board');
END;

CREATE TRIGGER board_items_parent_update BEFORE UPDATE OF parent_item_id, board_id ON board_items
WHEN NEW.parent_item_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM board_items p
    WHERE p.id = NEW.parent_item_id AND p.board_id = NEW.board_id AND p.kind IN ('group', 'column'))
BEGIN
    SELECT RAISE(ABORT, 'board item parent must be a container on the same board');
END;

CREATE TABLE board_connectors (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    board_id TEXT NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    from_item_id TEXT NOT NULL REFERENCES board_items (id) ON DELETE CASCADE,
    to_item_id TEXT NOT NULL REFERENCES board_items (id) ON DELETE CASCADE,
    label TEXT NOT NULL DEFAULT '' CHECK (length(label) <= 200),
    style TEXT NOT NULL DEFAULT 'arrow' CHECK (style IN ('arrow', 'line', 'dashed')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK (from_item_id <> to_item_id)
) STRICT;
INSERT INTO board_connectors (id, board_id, from_item_id, to_item_id, label, style, created_at, updated_at, revision)
    SELECT id, board_id, from_item_id, to_item_id, label, style, created_at, updated_at, revision
    FROM board_connectors_m4_copy;
DROP TABLE board_connectors_m4_copy;
CREATE INDEX board_connectors_by_board ON board_connectors (board_id);
CREATE INDEX board_connectors_by_from ON board_connectors (from_item_id);
CREATE INDEX board_connectors_by_to ON board_connectors (to_item_id);

CREATE TRIGGER board_connectors_same_board BEFORE INSERT ON board_connectors
WHEN NOT EXISTS (SELECT 1 FROM board_items WHERE id = NEW.from_item_id AND board_id = NEW.board_id)
  OR NOT EXISTS (SELECT 1 FROM board_items WHERE id = NEW.to_item_id AND board_id = NEW.board_id)
BEGIN
    SELECT RAISE(ABORT, 'connector endpoints must be on the connector board');
END;

-- Search: learning topics, Explore items and collections.
INSERT INTO search_entity_types (entity_type) VALUES ('learning_topic'), ('explore_item'), ('collection');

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
    FROM calendar_events
    UNION ALL
    SELECT 'project', id, name, description, 'standard', updated_at FROM projects WHERE archived_at IS NULL
    UNION ALL
    SELECT 'board', id, title, '', 'standard', updated_at FROM boards WHERE archived_at IS NULL
    UNION ALL
    SELECT 'milestone', id, title, notes, 'standard', updated_at FROM milestones WHERE archived_at IS NULL
    UNION ALL
    SELECT 'resource', id, title, trim(coalesce(url, '') || ' ' || notes), 'standard', updated_at
    FROM resources WHERE archived_at IS NULL
    UNION ALL
    SELECT 'learning_topic', id, title, trim(description || ' ' || motivation || ' ' || category), 'standard', updated_at
    FROM learning_topics WHERE archived_at IS NULL
    UNION ALL
    SELECT 'explore_item', id, title, trim(description || ' ' || category || ' ' || coalesce(location, '')), 'standard', updated_at
    FROM explore_items WHERE archived_at IS NULL
    UNION ALL
    SELECT 'collection', id, title, description, 'standard', updated_at FROM resource_collections WHERE archived_at IS NULL;

CREATE TRIGGER search_learning_topics_after_insert AFTER INSERT ON learning_topics BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'learning_topic' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_learning_topics_after_update AFTER UPDATE OF title, description, motivation, category, archived_at, updated_at ON learning_topics BEGIN
    DELETE FROM search_documents WHERE entity_type = 'learning_topic' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'learning_topic' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_learning_topics_after_delete AFTER DELETE ON learning_topics BEGIN
    DELETE FROM search_documents WHERE entity_type = 'learning_topic' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_explore_items_after_insert AFTER INSERT ON explore_items BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'explore_item' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_explore_items_after_update AFTER UPDATE OF title, description, category, location, archived_at, updated_at ON explore_items BEGIN
    DELETE FROM search_documents WHERE entity_type = 'explore_item' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'explore_item' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_explore_items_after_delete AFTER DELETE ON explore_items BEGIN
    DELETE FROM search_documents WHERE entity_type = 'explore_item' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_resource_collections_after_insert AFTER INSERT ON resource_collections BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'collection' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_resource_collections_after_update AFTER UPDATE OF title, description, archived_at, updated_at ON resource_collections BEGIN
    DELETE FROM search_documents WHERE entity_type = 'collection' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'collection' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_resource_collections_after_delete AFTER DELETE ON resource_collections BEGIN
    DELETE FROM search_documents WHERE entity_type = 'collection' AND entity_id = OLD.id;
END;

-- M3 shared contract (lead-owned): the core rows of every entity that more
-- than one M3 agent references. Owners extend them in their own migrations:
-- 014 projects (H), 015 boards (I), 016 resources (J). ADR-041.
--
-- Boards reference entities through typed nullable foreign keys, so a missing
-- target is impossible to create and a deleted target leaves the card in
-- place as "missing" (ON DELETE SET NULL) instead of silently vanishing.

CREATE TABLE boards (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    -- The board tree used for breadcrumbs. Rust rejects cycles; this blocks
    -- the direct case. Deleting a parent is refused while children exist.
    parent_board_id TEXT REFERENCES boards (id) ON DELETE RESTRICT CHECK (parent_board_id IS NOT id),
    -- A custom space is a root board with no project.
    kind TEXT NOT NULL CHECK (kind IN ('project', 'space')),
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    sort_order INTEGER NOT NULL DEFAULT 0,
    viewport_x REAL NOT NULL DEFAULT 0,
    viewport_y REAL NOT NULL DEFAULT 0,
    zoom REAL NOT NULL DEFAULT 1 CHECK (zoom BETWEEN 0.1 AND 4),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE INDEX boards_by_parent ON boards (parent_board_id) WHERE parent_board_id IS NOT NULL;

CREATE TABLE projects (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 2000),
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'planned', 'on_hold', 'someday', 'completed')),
    area_id TEXT REFERENCES areas (id) ON DELETE SET NULL,
    -- Each project owns exactly one root board, created with it.
    board_id TEXT NOT NULL UNIQUE REFERENCES boards (id) ON DELETE RESTRICT,
    cover_attachment_id TEXT REFERENCES attachments (id) ON DELETE SET NULL,
    progress_mode TEXT NOT NULL DEFAULT 'tasks' CHECK (progress_mode IN ('tasks', 'milestones', 'manual')),
    manual_progress INTEGER CHECK (manual_progress IS NULL OR manual_progress BETWEEN 0 AND 100),
    last_worked_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

CREATE TABLE milestones (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 10000),
    due_date TEXT CHECK (due_date IS NULL OR (length(due_date) = 10 AND date(due_date) IS due_date)),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done')),
    completed_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((status = 'done') = (completed_at IS NOT NULL))
) STRICT;
CREATE INDEX milestones_by_project ON milestones (project_id, sort_order);
CREATE INDEX milestones_by_due ON milestones (due_date) WHERE due_date IS NOT NULL;

-- Tasks stay canonical: a project task is a normal task with a project link.
ALTER TABLE tasks ADD COLUMN project_id TEXT REFERENCES projects (id) ON DELETE SET NULL;
ALTER TABLE tasks ADD COLUMN milestone_id TEXT REFERENCES milestones (id) ON DELETE SET NULL;
CREATE INDEX tasks_by_project ON tasks (project_id) WHERE project_id IS NOT NULL;

-- A canonical library resource: one row per URL or file, shared by every
-- project, board and (M4) topic that refers to it.
CREATE TABLE resources (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    kind TEXT NOT NULL CHECK (kind IN ('link', 'file')),
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 300),
    url TEXT CHECK (url IS NULL OR length(url) BETWEEN 8 AND 2048),
    -- Rust normalizes (scheme and host lowercased, fragment dropped) for
    -- duplicate URL detection.
    normalized_url TEXT UNIQUE CHECK (normalized_url IS NULL OR length(normalized_url) BETWEEN 8 AND 2048),
    attachment_id TEXT REFERENCES attachments (id) ON DELETE RESTRICT,
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 20000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((kind = 'link') = (url IS NOT NULL AND normalized_url IS NOT NULL)),
    CHECK ((kind = 'file') = (attachment_id IS NOT NULL))
) STRICT;

-- A resource belongs to many projects without duplication (PROJECT_BRIEF §14).
CREATE TABLE project_resources (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    resource_id TEXT NOT NULL REFERENCES resources (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, resource_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX project_resources_by_resource ON project_resources (resource_id);

-- One placement of something on a board. Reference kinds point at a
-- canonical entity; content kinds (code, table, shape, column, group, text
-- label) keep bounded JSON in `content`. Removing a placement never touches
-- the entity it shows.
CREATE TABLE board_items (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    board_id TEXT NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN (
        'task', 'note', 'milestone', 'resource', 'attachment', 'board', 'project', 'inbox_item',
        'code', 'table', 'shape', 'column', 'group', 'label', 'decision_log')),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    note_id TEXT REFERENCES notes (id) ON DELETE SET NULL,
    milestone_id TEXT REFERENCES milestones (id) ON DELETE SET NULL,
    resource_id TEXT REFERENCES resources (id) ON DELETE SET NULL,
    attachment_id TEXT REFERENCES attachments (id) ON DELETE SET NULL,
    -- A sub-board card. Deleting the child board is refused while placed.
    child_board_id TEXT REFERENCES boards (id) ON DELETE RESTRICT,
    project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    inbox_item_id TEXT REFERENCES inbox_items (id) ON DELETE SET NULL,
    -- Groups and Kanban columns contain items.
    parent_item_id TEXT REFERENCES board_items (id) ON DELETE SET NULL CHECK (parent_item_id IS NOT id),
    content TEXT NOT NULL DEFAULT '{}' CHECK (length(content) <= 65536 AND json_valid(content)),
    x INTEGER NOT NULL CHECK (x BETWEEN -1000000 AND 1000000),
    y INTEGER NOT NULL CHECK (y BETWEEN -1000000 AND 1000000),
    width INTEGER NOT NULL CHECK (width BETWEEN 40 AND 4000),
    height INTEGER NOT NULL CHECK (height BETWEEN 24 AND 4000),
    z INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    -- At most one reference; reference kinds reference their own type.
    CHECK ((task_id IS NOT NULL) + (note_id IS NOT NULL) + (milestone_id IS NOT NULL)
         + (resource_id IS NOT NULL) + (attachment_id IS NOT NULL) + (child_board_id IS NOT NULL)
         + (project_id IS NOT NULL) + (inbox_item_id IS NOT NULL) <= 1),
    CHECK (task_id IS NULL OR kind = 'task'),
    CHECK (note_id IS NULL OR kind = 'note'),
    CHECK (milestone_id IS NULL OR kind = 'milestone'),
    CHECK (resource_id IS NULL OR kind = 'resource'),
    CHECK (attachment_id IS NULL OR kind = 'attachment'),
    CHECK (child_board_id IS NULL OR kind = 'board'),
    CHECK (project_id IS NULL OR kind = 'project'),
    CHECK (inbox_item_id IS NULL OR kind = 'inbox_item')
) STRICT;
CREATE INDEX board_items_by_board ON board_items (board_id, z);
CREATE INDEX board_items_by_task ON board_items (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX board_items_by_child ON board_items (child_board_id) WHERE child_board_id IS NOT NULL;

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
CREATE INDEX board_connectors_by_board ON board_connectors (board_id);

-- Search: projects, boards, milestones and resources.
INSERT INTO search_entity_types (entity_type) VALUES ('project'), ('board'), ('milestone'), ('resource');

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
    FROM resources WHERE archived_at IS NULL;

CREATE TRIGGER search_projects_after_insert AFTER INSERT ON projects BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'project' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

-- Delete and re-read, so archiving removes the document and restoring adds it.
CREATE TRIGGER search_projects_after_update AFTER UPDATE OF name, description, status, archived_at, updated_at ON projects BEGIN
    DELETE FROM search_documents WHERE entity_type = 'project' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'project' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_projects_after_delete AFTER DELETE ON projects BEGIN
    DELETE FROM search_documents WHERE entity_type = 'project' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_boards_after_insert AFTER INSERT ON boards BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'board' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

-- Delete and re-read, so archiving removes the document and restoring adds it.
CREATE TRIGGER search_boards_after_update AFTER UPDATE OF title, archived_at, updated_at ON boards BEGIN
    DELETE FROM search_documents WHERE entity_type = 'board' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'board' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_boards_after_delete AFTER DELETE ON boards BEGIN
    DELETE FROM search_documents WHERE entity_type = 'board' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_milestones_after_insert AFTER INSERT ON milestones BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'milestone' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

-- Delete and re-read, so archiving removes the document and restoring adds it.
CREATE TRIGGER search_milestones_after_update AFTER UPDATE OF title, notes, archived_at, updated_at ON milestones BEGIN
    DELETE FROM search_documents WHERE entity_type = 'milestone' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'milestone' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_milestones_after_delete AFTER DELETE ON milestones BEGIN
    DELETE FROM search_documents WHERE entity_type = 'milestone' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_resources_after_insert AFTER INSERT ON resources BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'resource' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

-- Delete and re-read, so archiving removes the document and restoring adds it.
CREATE TRIGGER search_resources_after_update AFTER UPDATE OF title, url, notes, archived_at, updated_at ON resources BEGIN
    DELETE FROM search_documents WHERE entity_type = 'resource' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'resource' AND entity_id = NEW.id;
END;

CREATE TRIGGER search_resources_after_delete AFTER DELETE ON resources BEGIN
    DELETE FROM search_documents WHERE entity_type = 'resource' AND entity_id = OLD.id;
END;

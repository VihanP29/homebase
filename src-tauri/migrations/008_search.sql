-- M1 search (ADR-019). Owner: Agent D.
-- A rebuildable projection of searchable domain rows with an external-content
-- FTS5 index. Domain tables stay authoritative: `search::rebuild` recreates
-- everything below from `search_sources`.
--
-- Layers:
--   domain tables --(domain triggers)--> search_documents --(index triggers)--> search_index
--   search_sources (view) is the single mapping used by backfill, rebuild and
--   the consistency check. Adding an entity type = one row in
--   search_entity_types + one arm in search_sources + its domain triggers.

-- Validated registry of indexable entity types (DATA_MODEL conventions). New
-- types are rows here, so extending search never rebuilds search_documents.
CREATE TABLE search_entity_types (
    entity_type TEXT PRIMARY KEY NOT NULL CHECK (entity_type GLOB '[a-z]*' AND length(entity_type) BETWEEN 1 AND 32)
) STRICT, WITHOUT ROWID;

INSERT INTO search_entity_types (entity_type) VALUES ('task'), ('note'), ('inbox_item');

CREATE TABLE search_documents (
    id INTEGER PRIMARY KEY,
    entity_type TEXT NOT NULL REFERENCES search_entity_types (entity_type) ON DELETE RESTRICT,
    entity_id TEXT NOT NULL CHECK (length(entity_id) = 36),
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    visibility TEXT NOT NULL CHECK (visibility IN ('standard', 'private')),
    updated_at INTEGER NOT NULL,
    UNIQUE (entity_type, entity_id)
) STRICT;

CREATE VIRTUAL TABLE search_index USING fts5 (
    title,
    body,
    content = 'search_documents',
    content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

-- What should be indexed, derived from domain tables. Archived rows are excluded.
-- Private notes and captures index a neutral title only: their text never
-- reaches the index, snippets or result titles (lead, integration).
-- Converted captures leave search; the task or note they became is indexed.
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
    FROM inbox_items WHERE state = 'inbox';

-- Backfill existing (v4-era) rows, then build the index in one pass.
INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
    SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources;
INSERT INTO search_index (search_index) VALUES ('rebuild');

-- Index maintenance (standard external-content pattern).
CREATE TRIGGER search_documents_after_insert AFTER INSERT ON search_documents BEGIN
    INSERT INTO search_index (rowid, title, body) VALUES (NEW.id, NEW.title, NEW.body);
END;

CREATE TRIGGER search_documents_after_delete AFTER DELETE ON search_documents BEGIN
    INSERT INTO search_index (search_index, rowid, title, body) VALUES ('delete', OLD.id, OLD.title, OLD.body);
END;

-- Only content changes touch the index; visibility and recency do not.
CREATE TRIGGER search_documents_after_update AFTER UPDATE OF id, title, body ON search_documents
WHEN OLD.id IS NOT NEW.id OR OLD.title IS NOT NEW.title OR OLD.body IS NOT NEW.body BEGIN
    INSERT INTO search_index (search_index, rowid, title, body) VALUES ('delete', OLD.id, OLD.title, OLD.body);
    INSERT INTO search_index (rowid, title, body) VALUES (NEW.id, NEW.title, NEW.body);
END;

-- Domain triggers: tasks. They run inside the domain write's transaction, so
-- the projection commits or rolls back with the task.
CREATE TRIGGER search_tasks_after_insert AFTER INSERT ON tasks WHEN NEW.archived_at IS NULL BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
    VALUES ('task', NEW.id, NEW.title, NEW.notes, 'standard', NEW.updated_at)
    ON CONFLICT (entity_type, entity_id) DO UPDATE SET
        title = excluded.title, body = excluded.body,
        visibility = excluded.visibility, updated_at = excluded.updated_at;
END;

-- Title or notes edits, recency (ordering tiebreak) and restore from archive.
CREATE TRIGGER search_tasks_after_update AFTER UPDATE OF title, notes, updated_at, archived_at ON tasks
WHEN NEW.archived_at IS NULL BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
    VALUES ('task', NEW.id, NEW.title, NEW.notes, 'standard', NEW.updated_at)
    ON CONFLICT (entity_type, entity_id) DO UPDATE SET
        title = excluded.title, body = excluded.body,
        visibility = excluded.visibility, updated_at = excluded.updated_at
    WHERE title IS NOT excluded.title OR body IS NOT excluded.body
       OR visibility IS NOT excluded.visibility OR updated_at IS NOT excluded.updated_at;
END;

CREATE TRIGGER search_tasks_after_archive AFTER UPDATE OF archived_at ON tasks
WHEN NEW.archived_at IS NOT NULL BEGIN
    DELETE FROM search_documents WHERE entity_type = 'task' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_tasks_after_delete AFTER DELETE ON tasks BEGIN
    DELETE FROM search_documents WHERE entity_type = 'task' AND entity_id = OLD.id;
END;

-- Domain triggers: notes and Inbox captures (lead, integration). Each re-reads
-- its row through search_sources, so the mapping is defined once in the view.
CREATE TRIGGER search_notes_after_write AFTER UPDATE ON notes BEGIN
    DELETE FROM search_documents WHERE entity_type = 'note' AND entity_id = NEW.id
        AND NOT EXISTS (SELECT 1 FROM search_sources WHERE entity_type = 'note' AND entity_id = NEW.id);
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'note' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO UPDATE SET
        title = excluded.title, body = excluded.body,
        visibility = excluded.visibility, updated_at = excluded.updated_at
    WHERE title IS NOT excluded.title OR body IS NOT excluded.body
       OR visibility IS NOT excluded.visibility OR updated_at IS NOT excluded.updated_at;
END;

CREATE TRIGGER search_notes_after_insert AFTER INSERT ON notes BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'note' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_notes_after_delete AFTER DELETE ON notes BEGIN
    DELETE FROM search_documents WHERE entity_type = 'note' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_inbox_after_write AFTER UPDATE ON inbox_items BEGIN
    DELETE FROM search_documents WHERE entity_type = 'inbox_item' AND entity_id = NEW.id
        AND NOT EXISTS (SELECT 1 FROM search_sources WHERE entity_type = 'inbox_item' AND entity_id = NEW.id);
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'inbox_item' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO UPDATE SET
        title = excluded.title, body = excluded.body,
        visibility = excluded.visibility, updated_at = excluded.updated_at
    WHERE title IS NOT excluded.title OR body IS NOT excluded.body
       OR visibility IS NOT excluded.visibility OR updated_at IS NOT excluded.updated_at;
END;

CREATE TRIGGER search_inbox_after_insert AFTER INSERT ON inbox_items BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'inbox_item' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;

CREATE TRIGGER search_inbox_after_delete AFTER DELETE ON inbox_items BEGIN
    DELETE FROM search_documents WHERE entity_type = 'inbox_item' AND entity_id = OLD.id;
END;

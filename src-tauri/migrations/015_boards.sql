-- M3 boards (owner: Agent I). Extends 013's board rows with what only the
-- board engine needs: pinned ordering, template runs, membership integrity
-- and lookup indexes. Never edited after release.

-- Pinned boards keep their own order, separate from the spaces list.
ALTER TABLE boards ADD COLUMN pin_order INTEGER NOT NULL DEFAULT 0;
CREATE INDEX boards_pinned ON boards (pin_order) WHERE pinned = 1;

-- One row per applied template run. The client-generated operation id makes
-- a retried "apply template" a no-op instead of a second copy.
CREATE TABLE board_template_runs (
    operation_id TEXT PRIMARY KEY NOT NULL CHECK (length(operation_id) = 36),
    board_id TEXT NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    template TEXT NOT NULL CHECK (template IN ('blank', 'software_project', 'architecture')),
    applied_at INTEGER NOT NULL
) STRICT;
CREATE INDEX board_template_runs_by_board ON board_template_runs (board_id);

-- Lookups for "where is this placed", missing cards and container members.
CREATE INDEX board_items_by_parent ON board_items (parent_item_id) WHERE parent_item_id IS NOT NULL;
CREATE INDEX board_items_by_note ON board_items (note_id) WHERE note_id IS NOT NULL;
CREATE INDEX board_items_by_milestone ON board_items (milestone_id) WHERE milestone_id IS NOT NULL;
CREATE INDEX board_items_by_resource ON board_items (resource_id) WHERE resource_id IS NOT NULL;
CREATE INDEX board_items_by_attachment ON board_items (attachment_id) WHERE attachment_id IS NOT NULL;
CREATE INDEX board_items_by_project ON board_items (project_id) WHERE project_id IS NOT NULL;
CREATE INDEX board_items_by_inbox ON board_items (inbox_item_id) WHERE inbox_item_id IS NOT NULL;
CREATE INDEX board_connectors_by_from ON board_connectors (from_item_id);
CREATE INDEX board_connectors_by_to ON board_connectors (to_item_id);

-- A container (group or Kanban column) holds items of its own board only.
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

-- Connectors join two placements on the connector's own board.
CREATE TRIGGER board_connectors_same_board BEFORE INSERT ON board_connectors
WHEN NOT EXISTS (SELECT 1 FROM board_items WHERE id = NEW.from_item_id AND board_id = NEW.board_id)
  OR NOT EXISTS (SELECT 1 FROM board_items WHERE id = NEW.to_item_id AND board_id = NEW.board_id)
BEGIN
    SELECT RAISE(ABORT, 'connector endpoints must be on the connector board');
END;

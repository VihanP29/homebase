-- M1 task details (owner: Agent A). Editable areas and lists, subtasks,
-- dependencies, tags, estimates, Someday, Kanban stage and id tombstones.
--
-- Columns are added with ALTER TABLE ... ADD COLUMN. Rebuilding `tasks` would
-- cascade-delete `task_transitions`. Rust enforces every invariant below with
-- a field-level error first; CHECKs and triggers are the last line of defense.

ALTER TABLE areas ADD COLUMN color TEXT
    CHECK (color IS NULL OR color IN ('classes', 'personal', 'career', 'projects', 'learning', 'life_admin'));
ALTER TABLE areas ADD COLUMN revision INTEGER NOT NULL DEFAULT 0
    CHECK (revision BETWEEN 0 AND 9007199254740991);
ALTER TABLE task_lists ADD COLUMN revision INTEGER NOT NULL DEFAULT 0
    CHECK (revision BETWEEN 0 AND 9007199254740991);
CREATE INDEX task_lists_by_area ON task_lists (area_id, sort_order);

-- One level of subtasks. Deleting a parent deletes its subtasks (only archived
-- tasks are ever deleted, and archiving a parent archives its subtasks).
ALTER TABLE tasks ADD COLUMN parent_task_id TEXT REFERENCES tasks (id) ON DELETE CASCADE
    CHECK (parent_task_id IS NULL OR parent_task_id <> id);
ALTER TABLE tasks ADD COLUMN estimate_minutes INTEGER
    CHECK (estimate_minutes IS NULL OR estimate_minutes BETWEEN 1 AND 10080);
-- Someday: open but deliberately deferred, so it can't also have a planned date.
ALTER TABLE tasks ADD COLUMN someday INTEGER NOT NULL DEFAULT 0
    CHECK (someday IN (0, 1) AND (someday = 0 OR planned_date IS NULL));
-- Kanban stage of an open task. Completed tasks form the Done column; the
-- stage is kept so a reopened task returns to where it was.
ALTER TABLE tasks ADD COLUMN stage TEXT NOT NULL DEFAULT 'todo'
    CHECK (stage IN ('todo', 'doing'));
CREATE INDEX tasks_by_parent ON tasks (parent_task_id) WHERE parent_task_id IS NOT NULL;

-- A subtask's parent is a top-level task in the same list.
CREATE TRIGGER tasks_subtask_insert BEFORE INSERT ON tasks
WHEN NEW.parent_task_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'invalid subtask parent')
    WHERE NOT EXISTS (
        SELECT 1 FROM tasks p
        WHERE p.id = NEW.parent_task_id AND p.parent_task_id IS NULL AND p.list_id = NEW.list_id
    );
END;

-- The same rule on update, and a task with subtasks can't become a subtask.
CREATE TRIGGER tasks_subtask_update BEFORE UPDATE OF parent_task_id, list_id ON tasks
WHEN NEW.parent_task_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'invalid subtask parent')
    WHERE NOT EXISTS (
        SELECT 1 FROM tasks p
        WHERE p.id = NEW.parent_task_id AND p.parent_task_id IS NULL AND p.list_id = NEW.list_id
    ) OR EXISTS (SELECT 1 FROM tasks c WHERE c.parent_task_id = NEW.id);
END;

-- Moving a parent moves its subtasks in the same statement.
CREATE TRIGGER tasks_subtasks_follow_parent AFTER UPDATE OF list_id ON tasks
WHEN NEW.parent_task_id IS NULL AND NEW.list_id <> OLD.list_id
BEGIN
    UPDATE tasks SET list_id = NEW.list_id, updated_at = NEW.updated_at, revision = revision + 1
    WHERE parent_task_id = NEW.id;
END;

CREATE TABLE task_tags (
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE RESTRICT,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (task_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX task_tags_by_tag ON task_tags (tag_id);

-- `task_id` depends on (is blocked by) `depends_on_task_id`. Rust rejects
-- longer cycles with a recursive query; the trigger rejects direct ones.
CREATE TABLE task_dependencies (
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    depends_on_task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (task_id, depends_on_task_id),
    CHECK (task_id <> depends_on_task_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX task_dependencies_by_target ON task_dependencies (depends_on_task_id);

CREATE TRIGGER task_dependencies_no_direct_cycle BEFORE INSERT ON task_dependencies
BEGIN
    SELECT RAISE(ABORT, 'dependency cycle')
    WHERE EXISTS (
        SELECT 1 FROM task_dependencies
        WHERE task_id = NEW.depends_on_task_id AND depends_on_task_id = NEW.task_id
    );
END;

-- Ids of permanently deleted tasks. A stale create retry must not resurrect a
-- deleted task (ADR-026: ids are never reused). Activity rows keep their ids.
CREATE TABLE task_tombstones (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    deleted_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

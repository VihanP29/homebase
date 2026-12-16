-- M1 slice 1: areas, lists, tasks and durable status transitions.
-- One default area and list give quick creation a destination. They are
-- structural containers, not illustrative data, and can be renamed later.

CREATE TABLE areas (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 120),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER
) STRICT;

CREATE TABLE task_lists (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    area_id TEXT NOT NULL REFERENCES areas (id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 120),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    UNIQUE (area_id, name)
) STRICT;

CREATE TABLE tasks (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    list_id TEXT NOT NULL REFERENCES task_lists (id) ON DELETE RESTRICT,
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 500),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 20000),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'completed')),
    priority INTEGER CHECK (priority IS NULL OR priority BETWEEN 1 AND 3),
    due_date TEXT CHECK (due_date IS NULL OR (length(due_date) = 10 AND date(due_date) IS due_date)),
    planned_date TEXT CHECK (planned_date IS NULL OR (length(planned_date) = 10 AND date(planned_date) IS planned_date)),
    completed_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK ((status = 'completed') = (completed_at IS NOT NULL))
) STRICT;

CREATE INDEX tasks_by_list ON tasks (list_id, status, sort_order);
CREATE INDEX tasks_by_planned ON tasks (planned_date) WHERE planned_date IS NOT NULL;
CREATE INDEX tasks_by_due ON tasks (due_date) WHERE due_date IS NOT NULL;

CREATE TABLE task_transitions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    from_status TEXT NOT NULL CHECK (from_status IN ('open', 'completed')),
    to_status TEXT NOT NULL CHECK (to_status IN ('open', 'completed')),
    changed_at INTEGER NOT NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    CHECK (from_status <> to_status)
) STRICT;

CREATE INDEX task_transitions_by_task ON task_transitions (task_id, changed_at);

INSERT INTO areas (id, name, sort_order, created_at, updated_at)
VALUES ('00000000-0000-4000-8000-000000000001', 'Personal', 0, 0, 0);
INSERT INTO task_lists (id, area_id, name, sort_order, created_at, updated_at)
VALUES ('00000000-0000-4000-8000-000000000002', '00000000-0000-4000-8000-000000000001', 'Tasks', 0, 0, 0);

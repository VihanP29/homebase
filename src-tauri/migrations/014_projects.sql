-- M3 Agent H: project planning details on top of 013's core rows.
--
-- A project's tasks stay canonical `tasks` rows (`tasks.project_id`), and task
-- dependencies inside a project reuse `task_dependencies` (005). This file
-- adds what only projects have: a pinned next action, objectives and success
-- criteria, roadmap phases, the decision log and project notes. Rust enforces
-- every rule with a field-level error first; CHECKs are the last line.

-- The next action is derived (highest-priority open, unblocked task) unless
-- the user pins one. A pinned task that is deleted simply unpins.
ALTER TABLE projects ADD COLUMN pinned_task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL;

-- Objectives ("what this project is for") and success criteria ("how we know
-- it worked"), each checkable once met.
CREATE TABLE project_objectives (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('objective', 'criterion')),
    text TEXT NOT NULL CHECK (length(trim(text)) BETWEEN 1 AND 500),
    met_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE INDEX project_objectives_by_project ON project_objectives (project_id, kind, sort_order);

-- Roadmap phases: an ordered sequence with optional local date ranges.
-- Milestones fall into a phase by due date (no stored link to drift).
CREATE TABLE project_phases (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 4000),
    start_date TEXT CHECK (start_date IS NULL OR (length(start_date) = 10 AND date(start_date) IS start_date)),
    end_date TEXT CHECK (end_date IS NULL OR (length(end_date) = 10 AND date(end_date) IS end_date)),
    status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'active', 'done')),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date)
) STRICT;
CREATE INDEX project_phases_by_project ON project_phases (project_id, sort_order);

-- Decision history. Decisions are never deleted: a reversed decision is
-- marked superseded so the history stays readable.
CREATE TABLE project_decisions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 200),
    context TEXT NOT NULL DEFAULT '' CHECK (length(context) <= 10000),
    decision TEXT NOT NULL DEFAULT '' CHECK (length(decision) <= 10000),
    status TEXT NOT NULL DEFAULT 'accepted' CHECK (status IN ('proposed', 'accepted', 'superseded')),
    decided_on TEXT CHECK (decided_on IS NULL OR (length(decided_on) = 10 AND date(decided_on) IS decided_on)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;
CREATE INDEX project_decisions_by_project ON project_decisions (project_id, created_at DESC);

-- Canonical notes linked to a project (project capture, project notes).
CREATE TABLE project_notes (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    note_id TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, note_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX project_notes_by_note ON project_notes (note_id);

CREATE INDEX projects_by_status ON projects (status, sort_order) WHERE archived_at IS NULL;
CREATE INDEX tasks_by_milestone ON tasks (milestone_id) WHERE milestone_id IS NOT NULL;

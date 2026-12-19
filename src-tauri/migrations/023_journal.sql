-- M5 Agent O: Journal details on top of 022's canonical `journal_entries`
-- (ADR-050). Adds tables, indexes and triggers only; 001–022 are never
-- altered. Nothing here feeds global search: journal text, template text,
-- tags and links stay inside the Journal (its own private search reads them).

-- Custom templates: a name, a default entry type and a Markdown body. Private
-- by nature; never indexed, never summarized.
CREATE TABLE journal_templates (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
    entry_type TEXT NOT NULL DEFAULT 'daily' CHECK (entry_type IN (
        'daily', 'quick', 'reflection', 'weekly', 'memory', 'project', 'learning')),
    body TEXT NOT NULL DEFAULT '' CHECK (length(body) <= 20000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

-- Shared tags (004) on journal entries.
CREATE TABLE journal_entry_tags (
    entry_id TEXT NOT NULL REFERENCES journal_entries (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (entry_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX journal_entry_tags_by_tag ON journal_entry_tags (tag_id);

-- Managed attachments (006) on journal entries, in display order. RESTRICT:
-- an attachment an entry still shows is never removed. A permanent delete of
-- the entry removes these rows; the file is then an orphan that startup
-- cleanup removes after its safety window.
CREATE TABLE journal_entry_attachments (
    entry_id TEXT NOT NULL REFERENCES journal_entries (id) ON DELETE CASCADE,
    attachment_id TEXT NOT NULL REFERENCES attachments (id) ON DELETE RESTRICT,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 1000),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (entry_id, attachment_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX journal_entry_attachments_by_attachment ON journal_entry_attachments (attachment_id);

-- Explicit typed links from an entry to a task, project, milestone, learning
-- topic, resource, calendar event or goal. Exactly one typed foreign key is
-- set, matching `target_type`, and `target_id` repeats it for uniqueness. A
-- permanently deleted target removes the link (the entry itself is kept).
CREATE TABLE journal_entry_links (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    entry_id TEXT NOT NULL REFERENCES journal_entries (id) ON DELETE CASCADE,
    target_type TEXT NOT NULL CHECK (target_type IN (
        'task', 'project', 'milestone', 'learning_topic', 'resource', 'calendar_event', 'goal')),
    target_id TEXT NOT NULL CHECK (length(target_id) = 36),
    task_id TEXT REFERENCES tasks (id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects (id) ON DELETE CASCADE,
    milestone_id TEXT REFERENCES milestones (id) ON DELETE CASCADE,
    learning_topic_id TEXT REFERENCES learning_topics (id) ON DELETE CASCADE,
    resource_id TEXT REFERENCES resources (id) ON DELETE CASCADE,
    calendar_event_id TEXT REFERENCES calendar_events (id) ON DELETE CASCADE,
    goal_id TEXT REFERENCES goals (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 1000),
    created_at INTEGER NOT NULL,
    UNIQUE (entry_id, target_type, target_id),
    CHECK ((task_id IS NOT NULL) + (project_id IS NOT NULL) + (milestone_id IS NOT NULL)
        + (learning_topic_id IS NOT NULL) + (resource_id IS NOT NULL)
        + (calendar_event_id IS NOT NULL) + (goal_id IS NOT NULL) = 1),
    CHECK (target_id = coalesce(task_id, project_id, milestone_id, learning_topic_id, resource_id,
        calendar_event_id, goal_id)),
    CHECK ((target_type = 'task') = (task_id IS NOT NULL)),
    CHECK ((target_type = 'project') = (project_id IS NOT NULL)),
    CHECK ((target_type = 'milestone') = (milestone_id IS NOT NULL)),
    CHECK ((target_type = 'learning_topic') = (learning_topic_id IS NOT NULL)),
    CHECK ((target_type = 'resource') = (resource_id IS NOT NULL)),
    CHECK ((target_type = 'calendar_event') = (calendar_event_id IS NOT NULL)),
    CHECK ((target_type = 'goal') = (goal_id IS NOT NULL))
) STRICT;
CREATE INDEX journal_entry_links_by_entry ON journal_entry_links (entry_id, position);
CREATE INDEX journal_entry_links_by_task ON journal_entry_links (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX journal_entry_links_by_project ON journal_entry_links (project_id) WHERE project_id IS NOT NULL;
CREATE INDEX journal_entry_links_by_milestone ON journal_entry_links (milestone_id) WHERE milestone_id IS NOT NULL;
CREATE INDEX journal_entry_links_by_topic ON journal_entry_links (learning_topic_id) WHERE learning_topic_id IS NOT NULL;
CREATE INDEX journal_entry_links_by_resource ON journal_entry_links (resource_id) WHERE resource_id IS NOT NULL;
CREATE INDEX journal_entry_links_by_event ON journal_entry_links (calendar_event_id) WHERE calendar_event_id IS NOT NULL;
CREATE INDEX journal_entry_links_by_goal ON journal_entry_links (goal_id) WHERE goal_id IS NOT NULL;

-- Month and archive views list every entry, archived ones included.
CREATE INDEX journal_entries_by_date_all ON journal_entries (local_date, created_at);

-- M1: capture, Inbox, standalone notes, managed attachments and the global
-- capture shortcut. Owner: Agent B. References tables from 001-004 only.

-- Managed files live under <profile>/attachments/<relative_path>. The path is
-- the opaque attachment id: never a user-supplied name or directory.
CREATE TABLE attachments (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    relative_path TEXT NOT NULL UNIQUE CHECK (relative_path = id),
    original_name TEXT NOT NULL CHECK (length(original_name) BETWEEN 1 AND 255),
    -- Sniffed from content, never taken from the caller.
    mime_type TEXT NOT NULL CHECK (mime_type IN (
        'image/png', 'image/jpeg', 'image/gif', 'image/webp', 'application/pdf',
        'text/plain', 'application/octet-stream'
    )),
    byte_size INTEGER NOT NULL CHECK (byte_size BETWEEN 1 AND 26214400),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE notes (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT CHECK (title IS NULL OR length(trim(title)) BETWEEN 1 AND 200),
    -- Plain Markdown text. Rendered as text, never as HTML.
    body TEXT NOT NULL DEFAULT '' CHECK (length(body) <= 100000),
    privacy TEXT NOT NULL DEFAULT 'standard' CHECK (privacy IN ('standard', 'private')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

CREATE INDEX notes_by_updated ON notes (updated_at DESC, id);

CREATE TABLE inbox_items (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    -- The raw capture is kept as entered; conversion never rewrites it.
    raw_text TEXT CHECK (raw_text IS NULL OR length(trim(raw_text)) BETWEEN 1 AND 20000),
    original_url TEXT CHECK (original_url IS NULL OR length(original_url) BETWEEN 8 AND 2048),
    attachment_id TEXT REFERENCES attachments (id) ON DELETE RESTRICT,
    source TEXT NOT NULL CHECK (source IN ('quick_capture', 'inbox', 'widget', 'paste', 'drop', 'file_import')),
    captured_at INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'inbox' CHECK (state IN ('inbox', 'converted', 'archived')),
    privacy TEXT NOT NULL DEFAULT 'standard' CHECK (privacy IN ('standard', 'private')),
    -- Conservative normalized text or URL, used only to suggest duplicates.
    duplicate_key TEXT CHECK (duplicate_key IS NULL OR length(duplicate_key) BETWEEN 1 AND 20100),
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    CHECK (raw_text IS NOT NULL OR original_url IS NOT NULL OR attachment_id IS NOT NULL),
    CHECK ((state = 'archived') = (archived_at IS NOT NULL))
) STRICT;

CREATE INDEX inbox_by_captured ON inbox_items (captured_at DESC, id);
CREATE INDEX inbox_open_duplicates ON inbox_items (duplicate_key) WHERE state = 'inbox';
CREATE INDEX inbox_by_attachment ON inbox_items (attachment_id) WHERE attachment_id IS NOT NULL;

CREATE TABLE inbox_item_tags (
    inbox_item_id TEXT NOT NULL REFERENCES inbox_items (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (inbox_item_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX inbox_item_tags_by_tag ON inbox_item_tags (tag_id);

-- One successful conversion per capture, independent of retries. The typed
-- target FKs are nulled if the target is later permanently deleted; the row
-- and target_type keep the provenance.
CREATE TABLE inbox_conversions (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    inbox_item_id TEXT NOT NULL UNIQUE REFERENCES inbox_items (id) ON DELETE RESTRICT,
    target_type TEXT NOT NULL CHECK (target_type IN ('task', 'note')),
    task_id TEXT REFERENCES tasks (id) ON DELETE SET NULL,
    note_id TEXT REFERENCES notes (id) ON DELETE SET NULL,
    converted_at INTEGER NOT NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    CHECK (
        (target_type = 'task' AND note_id IS NULL)
        OR (target_type = 'note' AND task_id IS NULL)
    )
) STRICT;

CREATE INDEX inbox_conversions_by_task ON inbox_conversions (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX inbox_conversions_by_note ON inbox_conversions (note_id) WHERE note_id IS NOT NULL;

CREATE TABLE task_attachments (
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    attachment_id TEXT NOT NULL REFERENCES attachments (id) ON DELETE RESTRICT,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (task_id, attachment_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX task_attachments_by_attachment ON task_attachments (attachment_id);

CREATE TABLE note_attachments (
    note_id TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    attachment_id TEXT NOT NULL REFERENCES attachments (id) ON DELETE RESTRICT,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (note_id, attachment_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX note_attachments_by_attachment ON note_attachments (attachment_id);

-- Configurable global shortcuts. Only the Quick Capture accelerator exists.
CREATE TABLE shortcuts (
    id TEXT PRIMARY KEY NOT NULL CHECK (id IN ('quick_capture')),
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    accelerator TEXT NOT NULL CHECK (length(accelerator) BETWEEN 3 AND 100),
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

INSERT INTO shortcuts (id, enabled, accelerator, updated_at, revision)
VALUES ('quick_capture', 1, 'CommandOrControl+Shift+Space', 0, 0);

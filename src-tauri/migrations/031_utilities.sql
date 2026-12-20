-- M6 Agent V: data behind the utility widgets (countdowns, birthdays,
-- personal photos and quick links). Adds tables and indexes only; 001–030
-- are never altered. Widget instances store only ids of these rows in their
-- configuration; the rows themselves are shared by every widget.

-- Countdowns: one-off events, travel and yearly birthdays. The date (and the
-- optional wall time) are local to `timezone`, an IANA zone validated by the
-- application. Birthdays always repeat yearly and carry no time; travel
-- never repeats. A Feb 29 birthday falls on Feb 28 in common years.
CREATE TABLE countdowns (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    kind TEXT NOT NULL CHECK (kind IN ('event', 'birthday', 'travel')),
    target_date TEXT NOT NULL CHECK (length(target_date) = 10 AND date(target_date) IS target_date),
    target_time TEXT CHECK (target_time IS NULL
        OR (length(target_time) = 5 AND target_time GLOB '[0-2][0-9]:[0-5][0-9]')),
    timezone TEXT NOT NULL CHECK (length(timezone) BETWEEN 1 AND 64),
    repeats_yearly INTEGER NOT NULL CHECK (repeats_yearly IN (0, 1)),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
    CHECK (kind <> 'birthday' OR (repeats_yearly = 1 AND target_time IS NULL)),
    CHECK (kind <> 'travel' OR repeats_yearly = 0)
) STRICT;
CREATE INDEX countdowns_active_by_kind ON countdowns (kind, target_date) WHERE archived_at IS NULL;

-- Personal photos for the photos widget. Each references one managed image
-- attachment; RESTRICT keeps the file while a photo row uses it (attachment
-- orphan cleanup must skip referenced rows). Removing a photo deletes only
-- this row; the attachment then becomes an orphan that cleanup removes later.
CREATE TABLE utility_photos (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    attachment_id TEXT NOT NULL UNIQUE REFERENCES attachments (id) ON DELETE RESTRICT,
    caption TEXT NOT NULL DEFAULT '' CHECK (length(caption) <= 200),
    sort_order INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1)
) STRICT;
CREATE INDEX utility_photos_by_order ON utility_photos (sort_order);

-- Quick links: absolute http(s) URLs without credentials (validated by the
-- application with the capture URL rules; the scheme is stored lowercase).
CREATE TABLE quick_links (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 60),
    url TEXT NOT NULL CHECK (length(url) BETWEEN 1 AND 2048
        AND (substr(url, 1, 7) = 'http://' OR substr(url, 1, 8) = 'https://')),
    sort_order INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1)
) STRICT;
CREATE INDEX quick_links_by_order ON quick_links (sort_order);

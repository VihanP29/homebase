-- M1: dashboard layouts, widget instances, breakpoint placements and sidebar
-- navigation order. Owner: Agent C.
--
-- A widget instance holds one bounded JSON configuration shared by every
-- width; each breakpoint has its own geometry. Unknown widget types are kept
-- verbatim. Non-overlap and per-type sizes are validated for the whole draft
-- in Rust (layout.rs) because SQLite cannot check them per row.

CREATE TABLE dashboard_layouts (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
    is_active INTEGER NOT NULL CHECK (is_active IN (0, 1)),
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision BETWEEN 0 AND 9007199254740991),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE UNIQUE INDEX dashboard_layouts_one_active ON dashboard_layouts (is_active) WHERE is_active = 1;

CREATE TABLE widget_instances (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    layout_id TEXT NOT NULL REFERENCES dashboard_layouts (id) ON DELETE CASCADE,
    type_id TEXT NOT NULL CHECK (length(type_id) BETWEEN 1 AND 64 AND type_id NOT GLOB '*[^a-z0-9-]*'),
    config_json TEXT NOT NULL CHECK (
        length(config_json) <= 16384 AND json_valid(config_json) AND json_type(config_json) = 'object'
    ),
    config_version INTEGER NOT NULL CHECK (config_version BETWEEN 0 AND 1000),
    collapsed INTEGER NOT NULL DEFAULT 0 CHECK (collapsed IN (0, 1)),
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    sort_order INTEGER NOT NULL CHECK (sort_order BETWEEN 0 AND 1000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (layout_id, sort_order)
) STRICT;

CREATE TABLE widget_placements (
    instance_id TEXT NOT NULL REFERENCES widget_instances (id) ON DELETE CASCADE,
    breakpoint TEXT NOT NULL CHECK (breakpoint IN ('wide', 'compact')),
    grid_x INTEGER NOT NULL CHECK (grid_x >= 0),
    grid_y INTEGER NOT NULL CHECK (grid_y >= 0),
    grid_w INTEGER NOT NULL CHECK (grid_w >= 1),
    grid_h INTEGER NOT NULL CHECK (grid_h BETWEEN 1 AND 24),
    CHECK (grid_x + grid_w <= CASE breakpoint WHEN 'wide' THEN 12 ELSE 6 END),
    CHECK (grid_y + grid_h <= 400),
    PRIMARY KEY (instance_id, breakpoint)
) STRICT, WITHOUT ROWID;

-- Built-in workspace routes only; the allowlist lives in layout.rs so a new
-- route needs no table rebuild. Spaces and board pins arrive with their tables.
CREATE TABLE navigation_items (
    destination_key TEXT PRIMARY KEY NOT NULL
        CHECK (length(destination_key) BETWEEN 1 AND 32 AND destination_key NOT GLOB '*[^a-z-]*'),
    position INTEGER NOT NULL UNIQUE CHECK (position BETWEEN 0 AND 1000),
    hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    updated_at INTEGER NOT NULL,
    CHECK (NOT (hidden = 1 AND destination_key IN ('home', 'settings')))
) STRICT;

-- Structural default layout (mirrors layout::default_widgets). Widgets show
-- the user's own tasks; nothing here is illustrative personal data.
INSERT INTO dashboard_layouts (id, name, is_active, revision, created_at, updated_at)
VALUES ('00000000-0000-4000-8000-000000000101', 'My dashboard', 1, 0, 0, 0);

INSERT INTO widget_instances
    (id, layout_id, type_id, config_json, config_version, collapsed, pinned, sort_order, created_at, updated_at)
VALUES
    ('00000000-0000-4000-8000-000000000111', '00000000-0000-4000-8000-000000000101', 'today-focus',
     '{"limit":8,"title":"Today focus"}', 1, 0, 0, 0, 0, 0),
    ('00000000-0000-4000-8000-000000000112', '00000000-0000-4000-8000-000000000101', 'priority-tasks',
     '{"limit":6,"title":"Priority tasks"}', 1, 0, 0, 1, 0, 0),
    ('00000000-0000-4000-8000-000000000113', '00000000-0000-4000-8000-000000000101', 'quick-links',
     '{"links":[],"title":"Quick links"}', 1, 0, 0, 2, 0, 0),
    ('00000000-0000-4000-8000-000000000114', '00000000-0000-4000-8000-000000000101', 'upcoming-deadlines',
     '{"days":14,"includeOverdue":true,"limit":8,"title":"Upcoming deadlines"}', 1, 0, 0, 3, 0, 0),
    ('00000000-0000-4000-8000-000000000115', '00000000-0000-4000-8000-000000000101', 'tasks',
     '{"filter":"open","limit":8,"scope":{"kind":"all"},"showCompleted":false,"title":"Open tasks"}', 2, 0, 0, 4, 0, 0);

INSERT INTO widget_placements (instance_id, breakpoint, grid_x, grid_y, grid_w, grid_h)
VALUES
    ('00000000-0000-4000-8000-000000000111', 'wide', 0, 0, 5, 8),
    ('00000000-0000-4000-8000-000000000112', 'wide', 5, 0, 4, 8),
    ('00000000-0000-4000-8000-000000000113', 'wide', 9, 0, 3, 8),
    ('00000000-0000-4000-8000-000000000114', 'wide', 0, 8, 6, 7),
    ('00000000-0000-4000-8000-000000000115', 'wide', 6, 8, 6, 7);

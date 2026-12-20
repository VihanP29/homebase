-- M6 core (lead-owned, ADR-055): rows that several M6 slices read.
-- Money is always an integer count of the currency's minor unit (cents for
-- USD, whole yen for JPY), never a float. Amounts never reach global search,
-- activity metadata or the timeline.

CREATE TABLE finance_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    default_currency TEXT NOT NULL DEFAULT 'USD'
        CHECK (length(default_currency) = 3 AND default_currency = upper(default_currency)),
    -- Home widgets show amounts as "•••" until the user reveals them.
    hide_amounts_on_home INTEGER NOT NULL DEFAULT 0 CHECK (hide_amounts_on_home IN (0, 1)),
    updated_at INTEGER NOT NULL DEFAULT 0,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
);
INSERT INTO finance_settings (id) VALUES (1);

CREATE TABLE finance_categories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
    kind TEXT NOT NULL CHECK (kind IN ('expense', 'income')),
    color TEXT CHECK (color IS NULL OR length(color) <= 32),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
);
CREATE UNIQUE INDEX finance_categories_unique_name
    ON finance_categories (kind, lower(trim(name))) WHERE archived_at IS NULL;

CREATE TABLE transactions (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('expense', 'income')),
    amount_minor INTEGER NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 1000000000000000),
    currency TEXT NOT NULL CHECK (length(currency) = 3 AND currency = upper(currency)),
    local_date TEXT NOT NULL CHECK (local_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    category_id TEXT REFERENCES finance_categories (id) ON DELETE SET NULL,
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 200),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    -- Where it came from. A shopping purchase or a paid bill makes at most one
    -- transaction, so a retried confirmation never double-counts.
    source TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual', 'csv', 'shopping', 'bill')),
    source_id TEXT,
    -- CSV import dedup key (Agent S decides the recipe).
    import_fingerprint TEXT CHECK (import_fingerprint IS NULL OR length(import_fingerprint) <= 128),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0),
    CHECK ((source IN ('shopping', 'bill')) = (source_id IS NOT NULL))
);
CREATE UNIQUE INDEX transactions_one_per_shopping_item
    ON transactions (source_id) WHERE source = 'shopping';
CREATE INDEX transactions_by_date ON transactions (local_date DESC, created_at DESC) WHERE archived_at IS NULL;
CREATE INDEX transactions_by_category ON transactions (category_id, local_date) WHERE archived_at IS NULL;

CREATE TABLE budgets (
    id TEXT PRIMARY KEY,
    month TEXT NOT NULL CHECK (month GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]'),
    -- NULL is the whole month's budget.
    category_id TEXT REFERENCES finance_categories (id) ON DELETE CASCADE,
    amount_minor INTEGER NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 1000000000000000),
    currency TEXT NOT NULL CHECK (length(currency) = 3 AND currency = upper(currency)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
);
CREATE UNIQUE INDEX budgets_one_per_month_category
    ON budgets (month, coalesce(category_id, ''), currency);

CREATE TABLE bills (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 120),
    kind TEXT NOT NULL CHECK (kind IN ('bill', 'subscription')),
    amount_minor INTEGER NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 1000000000000000),
    currency TEXT NOT NULL CHECK (length(currency) = 3 AND currency = upper(currency)),
    cadence TEXT NOT NULL CHECK (cadence IN ('weekly', 'monthly', 'quarterly', 'yearly')),
    next_due_date TEXT NOT NULL CHECK (next_due_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    category_id TEXT REFERENCES finance_categories (id) ON DELETE SET NULL,
    url TEXT CHECK (url IS NULL OR length(url) <= 2048),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
);
CREATE INDEX bills_by_due ON bills (next_due_date) WHERE archived_at IS NULL AND active = 1;

CREATE TABLE shopping_items (
    id TEXT PRIMARY KEY,
    collection TEXT NOT NULL CHECK (collection IN
        ('groceries', 'household', 'clothing', 'technology', 'gifts', 'wishlist', 'future')),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity BETWEEN 1 AND 9999),
    unit TEXT NOT NULL DEFAULT '' CHECK (length(unit) <= 20),
    estimated_price_minor INTEGER CHECK (estimated_price_minor IS NULL
        OR estimated_price_minor BETWEEN 0 AND 1000000000000000),
    currency TEXT CHECK (currency IS NULL OR (length(currency) = 3 AND currency = upper(currency))),
    url TEXT CHECK (url IS NULL OR length(url) <= 2048),
    category TEXT NOT NULL DEFAULT '' CHECK (length(category) <= 80),
    priority INTEGER CHECK (priority IS NULL OR priority BETWEEN 1 AND 3),
    store TEXT NOT NULL DEFAULT '' CHECK (length(store) <= 120),
    status TEXT NOT NULL DEFAULT 'needed' CHECK (status IN ('needed', 'purchased', 'skipped')),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    purchased_at INTEGER,
    purchased_date TEXT CHECK (purchased_date IS NULL
        OR purchased_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    -- Set only after the user confirms an expense (never automatically).
    expense_transaction_id TEXT REFERENCES transactions (id) ON DELETE SET NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0),
    CHECK ((estimated_price_minor IS NULL) OR (currency IS NOT NULL)),
    CHECK ((status = 'purchased') = (purchased_at IS NOT NULL AND purchased_date IS NOT NULL))
);
CREATE INDEX shopping_items_by_collection ON shopping_items (collection, status, sort_order) WHERE archived_at IS NULL;

-- Search: names and descriptions only. Amounts are never indexed.
INSERT INTO search_entity_types (entity_type) VALUES ('transaction'), ('bill'), ('shopping_item');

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
    FROM resources WHERE archived_at IS NULL
    UNION ALL
    SELECT 'learning_topic', id, title, trim(description || ' ' || motivation || ' ' || category), 'standard', updated_at
    FROM learning_topics WHERE archived_at IS NULL
    UNION ALL
    SELECT 'explore_item', id, title, trim(description || ' ' || category || ' ' || coalesce(location, '')), 'standard', updated_at
    FROM explore_items WHERE archived_at IS NULL
    UNION ALL
    SELECT 'collection', id, title, description, 'standard', updated_at FROM resource_collections WHERE archived_at IS NULL
    UNION ALL
    SELECT 'journal_entry', id,
        CASE WHEN privacy = 'private' OR title IS NULL THEN 'Journal entry · ' || local_date
             ELSE title END,
        '', 'private', updated_at
    FROM journal_entries WHERE archived_at IS NULL
    UNION ALL
    SELECT 'goal', id, title, description, 'standard', updated_at FROM goals WHERE archived_at IS NULL
    UNION ALL
    SELECT 'habit', id, name, description, 'standard', updated_at FROM habits WHERE archived_at IS NULL
    UNION ALL
    SELECT 'weekly_review', id, 'Weekly Reset · week of ' || week_start, '', 'standard', updated_at
    FROM weekly_reviews WHERE state = 'completed'
    UNION ALL
    -- M6. Transactions are found by description only (title-only, no snippet).
    SELECT 'transaction', id,
        CASE WHEN trim(description) = '' THEN 'Transaction · ' || local_date ELSE description END,
        '', 'private', updated_at
    FROM transactions WHERE archived_at IS NULL
    UNION ALL
    SELECT 'bill', id, name, notes, 'standard', updated_at FROM bills WHERE archived_at IS NULL
    UNION ALL
    SELECT 'shopping_item', id, name, trim(store || ' ' || category || ' ' || notes), 'standard', updated_at
    FROM shopping_items WHERE archived_at IS NULL;

CREATE TRIGGER search_transactions_after_insert AFTER INSERT ON transactions BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'transaction' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;
CREATE TRIGGER search_transactions_after_update AFTER UPDATE OF description, local_date, archived_at, updated_at ON transactions BEGIN
    DELETE FROM search_documents WHERE entity_type = 'transaction' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'transaction' AND entity_id = NEW.id;
END;
CREATE TRIGGER search_transactions_after_delete AFTER DELETE ON transactions BEGIN
    DELETE FROM search_documents WHERE entity_type = 'transaction' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_bills_after_insert AFTER INSERT ON bills BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'bill' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;
CREATE TRIGGER search_bills_after_update AFTER UPDATE OF name, notes, archived_at, updated_at ON bills BEGIN
    DELETE FROM search_documents WHERE entity_type = 'bill' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'bill' AND entity_id = NEW.id;
END;
CREATE TRIGGER search_bills_after_delete AFTER DELETE ON bills BEGIN
    DELETE FROM search_documents WHERE entity_type = 'bill' AND entity_id = OLD.id;
END;

CREATE TRIGGER search_shopping_items_after_insert AFTER INSERT ON shopping_items BEGIN
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'shopping_item' AND entity_id = NEW.id
    ON CONFLICT (entity_type, entity_id) DO NOTHING;
END;
CREATE TRIGGER search_shopping_items_after_update AFTER UPDATE OF name, store, category, notes, archived_at, updated_at ON shopping_items BEGIN
    DELETE FROM search_documents WHERE entity_type = 'shopping_item' AND entity_id = NEW.id;
    INSERT INTO search_documents (entity_type, entity_id, title, body, visibility, updated_at)
        SELECT entity_type, entity_id, title, body, visibility, updated_at FROM search_sources
        WHERE entity_type = 'shopping_item' AND entity_id = NEW.id;
END;
CREATE TRIGGER search_shopping_items_after_delete AFTER DELETE ON shopping_items BEGIN
    DELETE FROM search_documents WHERE entity_type = 'shopping_item' AND entity_id = OLD.id;
END;

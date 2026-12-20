-- M6 finance (Agent S, PROJECT_BRIEF §19). Adds only: the 027 core rows
-- (settings, categories, transactions, budgets, bills) are lead-owned.
-- Amounts are integers in the currency's minor unit, never floats, and never
-- reach search, activity metadata or the timeline.

-- One row: whether the default categories were seeded (once, on first use),
-- so archiving every default never brings them back.
CREATE TABLE finance_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    categories_seeded_at INTEGER
);
INSERT INTO finance_state (id) VALUES (1);

-- The day of month a monthly, quarterly or yearly bill falls on, so rolling
-- 31 Jan → 28 Feb → 31 Mar never drifts to the 28th.
CREATE TABLE bill_anchors (
    bill_id TEXT PRIMARY KEY REFERENCES bills (id) ON DELETE CASCADE,
    anchor_day INTEGER NOT NULL CHECK (anchor_day BETWEEN 1 AND 31)
);

-- One payment per bill and due date: a retried "mark paid" finds this row
-- and never creates a second transaction or rolls the due date twice.
CREATE TABLE bill_payments (
    id TEXT PRIMARY KEY,
    bill_id TEXT NOT NULL REFERENCES bills (id) ON DELETE RESTRICT,
    due_date TEXT NOT NULL CHECK (due_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    paid_on TEXT NOT NULL CHECK (paid_on GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    transaction_id TEXT REFERENCES transactions (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (bill_id, due_date)
);
CREATE INDEX bill_payments_by_bill ON bill_payments (bill_id, due_date DESC);

CREATE TABLE savings_goals (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 120),
    target_minor INTEGER NOT NULL CHECK (target_minor > 0 AND target_minor <= 1000000000000000),
    currency TEXT NOT NULL CHECK (length(currency) = 3 AND currency = upper(currency)),
    target_date TEXT CHECK (target_date IS NULL
        OR target_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    -- Set when the saved total first reaches the target; cleared if it drops.
    reached_at INTEGER,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
);

-- The saved amount is the sum of contributions (a withdrawal is negative).
CREATE TABLE savings_contributions (
    id TEXT PRIMARY KEY,
    goal_id TEXT NOT NULL REFERENCES savings_goals (id) ON DELETE RESTRICT,
    amount_minor INTEGER NOT NULL CHECK (amount_minor <> 0
        AND amount_minor BETWEEN -1000000000000000 AND 1000000000000000),
    local_date TEXT NOT NULL CHECK (local_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 200),
    created_at INTEGER NOT NULL
);
CREATE INDEX savings_contributions_by_goal ON savings_contributions (goal_id, local_date DESC, created_at DESC);

-- Planned purchases. `shopping_item_id` is a plain id (no foreign key), so
-- the shopping slice can archive its items independently.
CREATE TABLE purchase_plans (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    estimated_minor INTEGER NOT NULL CHECK (estimated_minor > 0 AND estimated_minor <= 1000000000000000),
    currency TEXT NOT NULL CHECK (length(currency) = 3 AND currency = upper(currency)),
    target_month TEXT CHECK (target_month IS NULL OR target_month GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]'),
    priority INTEGER CHECK (priority IS NULL OR priority BETWEEN 1 AND 3),
    status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'purchased', 'dropped')),
    shopping_item_id TEXT CHECK (shopping_item_id IS NULL OR length(shopping_item_id) = 36),
    notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0)
);

-- A confirmed CSV import. The batch id is client-generated, so a retried
-- import returns this row instead of importing twice.
CREATE TABLE finance_import_batches (
    id TEXT PRIMARY KEY,
    file_name TEXT NOT NULL DEFAULT '' CHECK (length(file_name) <= 255),
    row_count INTEGER NOT NULL CHECK (row_count >= 0),
    imported_count INTEGER NOT NULL CHECK (imported_count >= 0),
    duplicate_count INTEGER NOT NULL CHECK (duplicate_count >= 0),
    invalid_count INTEGER NOT NULL CHECK (invalid_count >= 0),
    created_at INTEGER NOT NULL
);

CREATE TABLE finance_import_rows (
    transaction_id TEXT PRIMARY KEY REFERENCES transactions (id) ON DELETE CASCADE,
    batch_id TEXT NOT NULL REFERENCES finance_import_batches (id) ON DELETE RESTRICT,
    line INTEGER NOT NULL CHECK (line >= 1)
);
CREATE INDEX finance_import_rows_by_batch ON finance_import_rows (batch_id);
CREATE INDEX transactions_by_fingerprint ON transactions (import_fingerprint)
    WHERE import_fingerprint IS NOT NULL;

-- M6 Agent T (shopping), PROJECT_BRIEF §20. Adds only: the core
-- `shopping_items` row lives in 027 and is never altered here.
--
-- Purchase history. Every "mark purchased" writes one row, so a grocery item
-- bought, marked needed again and bought again keeps both purchases. The
-- actual price paid is optional and is never indexed for search. Undoing a
-- mistaken purchase stamps `undone_at` (the row is kept, not deleted).
-- `expense_transaction_id` mirrors the item's confirmed expense on the
-- purchase that was confirmed; the item column (027) stays authoritative.
CREATE TABLE shopping_purchases (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    item_id TEXT NOT NULL REFERENCES shopping_items (id) ON DELETE CASCADE,
    purchased_at INTEGER NOT NULL,
    purchased_date TEXT NOT NULL
        CHECK (purchased_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    quantity INTEGER NOT NULL CHECK (quantity BETWEEN 1 AND 9999),
    actual_price_minor INTEGER CHECK (actual_price_minor IS NULL
        OR actual_price_minor BETWEEN 0 AND 1000000000000000),
    currency TEXT CHECK (currency IS NULL OR (length(currency) = 3 AND currency = upper(currency))),
    expense_transaction_id TEXT REFERENCES transactions (id) ON DELETE SET NULL,
    undone_at INTEGER,
    CHECK ((actual_price_minor IS NULL) = (currency IS NULL))
) STRICT;
CREATE INDEX shopping_purchases_by_item ON shopping_purchases (item_id, purchased_at DESC);
CREATE INDEX shopping_purchases_recent ON shopping_purchases (purchased_at DESC)
    WHERE undone_at IS NULL;

-- Wishlist and future-purchase rediscovery state, one row per item once the
-- user has acted on a resurfaced item (keep, snooze or dismiss).
CREATE TABLE shopping_rediscovery (
    item_id TEXT PRIMARY KEY NOT NULL REFERENCES shopping_items (id) ON DELETE CASCADE,
    last_surfaced_at INTEGER,
    snoozed_until INTEGER,
    dismissed_at INTEGER,
    updated_at INTEGER NOT NULL
) STRICT;

-- Provenance for an Inbox capture converted into a shopping item (like 016's
-- `resource_inbox_conversions`). Single use per capture; a retry with the
-- same operation returns the same item.
CREATE TABLE shopping_inbox_conversions (
    inbox_item_id TEXT PRIMARY KEY NOT NULL REFERENCES inbox_items (id) ON DELETE RESTRICT,
    shopping_item_id TEXT REFERENCES shopping_items (id) ON DELETE SET NULL,
    operation_id TEXT NOT NULL UNIQUE CHECK (length(operation_id) = 36),
    converted_at INTEGER NOT NULL
) STRICT;
CREATE INDEX shopping_inbox_conversions_by_item ON shopping_inbox_conversions (shopping_item_id)
    WHERE shopping_item_id IS NOT NULL;

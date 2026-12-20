-- ADR-056. The migration runner fills wholly absent checkpoint slots
-- 028–031 within this transaction. Version 032 requires all four slices.
-- Index the Weekly Reset shopping list across collections.
CREATE INDEX shopping_needed_by_priority ON shopping_items
    (priority, collection, sort_order, id) WHERE status='needed' AND archived_at IS NULL;

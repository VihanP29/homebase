-- Expand the recommendation allowlists without losing prior feedback or
-- exclusions. No journal title, body, or tags are copied.
ALTER TABLE recommendation_excluded_categories RENAME TO old_recommendation_exclusions;
CREATE TABLE recommendation_excluded_categories (
    category TEXT PRIMARY KEY NOT NULL CHECK (category IN (
        'movie_tv', 'book', 'podcast', 'video', 'article', 'restaurant', 'place', 'travel', 'hobby',
        'recipe', 'interest', 'startup_idea', 'question', 'inspiration', 'try', 'learning', 'project', 'journal')),
    created_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
INSERT INTO recommendation_excluded_categories SELECT * FROM old_recommendation_exclusions;
DROP TABLE old_recommendation_exclusions;

ALTER TABLE recommendation_feedback RENAME TO old_recommendation_feedback;
CREATE TABLE recommendation_feedback (
    id TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    entity_type TEXT NOT NULL CHECK (entity_type IN ('explore_item', 'resource', 'learning_topic', 'project', 'journal_entry')),
    entity_id TEXT NOT NULL CHECK (length(entity_id) = 36),
    kind TEXT NOT NULL CHECK (kind IN (
        'shown', 'started', 'saved_for_later', 'experienced', 'hidden', 'snoozed', 'no_longer_relevant')),
    surface TEXT NOT NULL CHECK (surface IN ('free_time', 'rediscovery', 'weekly_review')),
    snoozed_until INTEGER,
    occurred_at INTEGER NOT NULL,
    CHECK ((kind = 'snoozed') = (snoozed_until IS NOT NULL)),
    CHECK (snoozed_until IS NULL OR snoozed_until > occurred_at)
) STRICT;
INSERT INTO recommendation_feedback SELECT * FROM old_recommendation_feedback;
DROP TABLE old_recommendation_feedback;
CREATE INDEX recommendation_feedback_by_entity ON recommendation_feedback (entity_type, entity_id, occurred_at);
CREATE INDEX recommendation_feedback_by_kind ON recommendation_feedback (kind, occurred_at);

CREATE TRIGGER journal_discard_recommendations_after_delete AFTER DELETE ON journal_entries
BEGIN
    DELETE FROM recommendation_feedback WHERE entity_type='journal_entry' AND entity_id=OLD.id;
END;
CREATE TRIGGER journal_discard_recommendations_on_opt_out AFTER UPDATE OF allow_rediscovery ON journal_entries
WHEN OLD.allow_rediscovery=1 AND NEW.allow_rediscovery=0
BEGIN
    DELETE FROM recommendation_feedback WHERE entity_type='journal_entry' AND entity_id=NEW.id;
END;

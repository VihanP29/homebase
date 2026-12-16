CREATE TABLE settings (
    key TEXT PRIMARY KEY NOT NULL CHECK (key = 'preferences'),
    value_json TEXT NOT NULL CHECK (json_valid(value_json)),
    schema_version INTEGER NOT NULL CHECK (schema_version = 1),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 0 AND 9007199254740991)
) STRICT;

INSERT INTO settings (key, value_json, schema_version, revision)
VALUES ('preferences', '{"theme":"system","recordActivity":false}', 1, 0);

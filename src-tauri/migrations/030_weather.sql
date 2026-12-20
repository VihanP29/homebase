-- M6 slot 30 (weather, Agent U). Opt-in Open-Meteo forecast (ADR proposed in
-- docs/handoff/M6_U_STATUS.md). Adds only; never alters 001-027.
--
-- `weather_settings` is one row. Weather is off until the user turns it on.
-- The location is what the user typed or picked from a place search: a
-- display name and coordinates. Nothing else is ever sent to the provider.
CREATE TABLE weather_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    place_name TEXT CHECK (place_name IS NULL OR length(trim(place_name)) BETWEEN 1 AND 200),
    latitude REAL CHECK (latitude IS NULL OR latitude BETWEEN -90 AND 90),
    longitude REAL CHECK (longitude IS NULL OR longitude BETWEEN -180 AND 180),
    units TEXT NOT NULL DEFAULT 'metric' CHECK (units IN ('metric', 'imperial')),
    updated_at INTEGER NOT NULL DEFAULT 0,
    revision INTEGER NOT NULL DEFAULT 0 CHECK (revision >= 0),
    CHECK ((latitude IS NULL) = (longitude IS NULL)),
    CHECK (place_name IS NULL OR latitude IS NOT NULL)
);
INSERT INTO weather_settings (id) VALUES (1);

-- One cached forecast for the configured location, stored in metric units
-- (converted for display). `latitude`/`longitude` record which location the
-- payload describes, so a cache for another place is never shown. A failed
-- refresh keeps the payload and records only an error code and the attempt.
CREATE TABLE weather_cache (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    latitude REAL,
    longitude REAL,
    fetched_at INTEGER,
    payload TEXT CHECK (payload IS NULL OR (json_valid(payload) AND length(payload) <= 262144)),
    source TEXT CHECK (source IS NULL OR source IN ('open-meteo')),
    last_error TEXT CHECK (last_error IS NULL OR last_error IN
        ('offline', 'timeout', 'http', 'too_large', 'invalid', 'blocked')),
    last_attempt_at INTEGER,
    CHECK ((payload IS NULL) = (fetched_at IS NULL)),
    CHECK (payload IS NULL OR (latitude IS NOT NULL AND longitude IS NOT NULL AND source IS NOT NULL))
);
INSERT INTO weather_cache (id) VALUES (1);

CREATE TRIGGER weather_settings_one_row BEFORE DELETE ON weather_settings
BEGIN
    SELECT RAISE(ABORT, 'weather settings row is required');
END;
CREATE TRIGGER weather_cache_one_row BEFORE DELETE ON weather_cache
BEGIN
    SELECT RAISE(ABORT, 'weather cache row is required');
END;

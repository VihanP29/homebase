//! Weather (M6 Agent U, PROJECT_BRIEF §21). Opt-in Open-Meteo forecasts.
//!
//! Weather is off until the user turns it on. While it is on, Homebase sends
//! the provider only the coordinates the user typed or picked (and, for a
//! place search, the typed search text). Nothing else, and no identifiers.
//!
//! The database work here never touches the network. A refresh is three
//! separate steps so no transaction (and no database worker job) is held
//! across a network call:
//! 1. [`refresh_request`] reads what to fetch (or nothing, while disabled);
//! 2. a [`provider::Provider`] fetches on another thread;
//! 3. [`record_result`] stores the forecast, or on failure keeps the cached
//!    forecast and records only an error code. It discards a result whose
//!    location no longer matches the settings or that arrives after weather
//!    was turned off.
//!
//! The cache is stored in metric units and converted for display.

pub mod open_meteo;
pub mod provider;
#[cfg(test)]
mod tests;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{AppError, ErrorCode, Result};
pub use provider::{FetchError, Forecast, ForecastRequest, Place, Provider};

/// Under an hour old is fresh; older is stale.
pub const FRESH_MS: i64 = 60 * 60_000;
/// Background refresh interval while weather is on.
pub const REFRESH_EVERY_MS: i64 = 30 * 60_000;
/// Wait after a failed attempt before the background thread tries again.
pub const RETRY_AFTER_FAILURE_MS: i64 = 10 * 60_000;
/// A manual "Refresh" within this window of the last attempt does nothing.
pub const MANUAL_MIN_INTERVAL_MS: i64 = 60_000;
pub const MAX_PLACE_NAME_CHARS: usize = 200;
pub const MAX_PAYLOAD_BYTES: usize = 262_144;
pub const SOURCE: &str = "open-meteo";
pub const ATTRIBUTION_TEXT: &str = "Weather data by Open-Meteo.com";
pub const ATTRIBUTION_URL: &str = "https://open-meteo.com/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    Metric,
    Imperial,
}

impl Units {
    fn as_str(self) -> &'static str {
        match self {
            Self::Metric => "metric",
            Self::Imperial => "imperial",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "metric" => Ok(Self::Metric),
            "imperial" => Ok(Self::Imperial),
            _ => Err(rusqlite::Error::InvalidColumnType(
                0,
                "units".into(),
                rusqlite::types::Type::Text,
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSettings {
    pub enabled: bool,
    pub place_name: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub units: Units,
    pub updated_at: i64,
    pub revision: i64,
}

impl WeatherSettings {
    fn location(&self) -> Option<ForecastRequest> {
        Some(ForecastRequest {
            latitude: self.latitude?,
            longitude: self.longitude?,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsUpdate {
    pub expected_revision: i64,
    pub enabled: bool,
    pub place_name: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub units: Units,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Disabled,
    NotConfigured,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Fresh,
    Stale,
    Never,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attribution {
    pub text: &'static str,
    pub url: &'static str,
}

/// What the widget reads: the settings, the cached forecast (in the chosen
/// units) for the configured location, its freshness and the last error.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherView {
    pub status: Status,
    pub settings: WeatherSettings,
    pub freshness: Freshness,
    pub fetched_at: Option<i64>,
    pub last_attempt_at: Option<i64>,
    /// Set when the latest attempt failed; the cached forecast stays.
    pub last_error: Option<FetchError>,
    /// Only while weather is on and the cache describes the configured place.
    pub forecast: Option<Forecast>,
    pub attribution: Attribution,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceSearch {
    pub places: Vec<Place>,
    pub error: Option<FetchError>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlaceQuery {
    pub query: String,
}

struct Cache {
    latitude: Option<f64>,
    longitude: Option<f64>,
    fetched_at: Option<i64>,
    payload: Option<String>,
    last_error: Option<String>,
    last_attempt_at: Option<i64>,
}

impl Cache {
    fn describes(&self, location: &ForecastRequest) -> bool {
        self.latitude == Some(location.latitude) && self.longitude == Some(location.longitude)
    }

    fn error(&self) -> Option<FetchError> {
        self.last_error.as_deref().and_then(FetchError::parse)
    }
}

pub fn settings(connection: &Connection) -> Result<WeatherSettings> {
    connection
        .query_row(
            "SELECT enabled, place_name, latitude, longitude, units, updated_at, revision
             FROM weather_settings WHERE id = 1",
            [],
            |row| {
                Ok(WeatherSettings {
                    enabled: row.get::<_, i64>(0)? == 1,
                    place_name: row.get(1)?,
                    latitude: row.get(2)?,
                    longitude: row.get(3)?,
                    units: Units::parse(&row.get::<_, String>(4)?)?,
                    updated_at: row.get(5)?,
                    revision: row.get(6)?,
                })
            },
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::Unavailable))
}

fn cache(connection: &Connection) -> Result<Cache> {
    connection
        .query_row(
            "SELECT latitude, longitude, fetched_at, payload, last_error, last_attempt_at
             FROM weather_cache WHERE id = 1",
            [],
            |row| {
                Ok(Cache {
                    latitude: row.get(0)?,
                    longitude: row.get(1)?,
                    fetched_at: row.get(2)?,
                    payload: row.get(3)?,
                    last_error: row.get(4)?,
                    last_attempt_at: row.get(5)?,
                })
            },
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::Unavailable))
}

/// Coordinates are kept to four decimals (about 11 m), more than a forecast
/// grid resolves.
fn coordinate(value: Option<f64>, limit: f64, field: &'static str) -> Result<Option<f64>> {
    match value {
        None => Ok(None),
        Some(value) if value.is_finite() && value.abs() <= limit => {
            Ok(Some((value * 10_000.0).round() / 10_000.0 + 0.0))
        }
        Some(_) => Err(AppError::validation(field)),
    }
}

fn normalized(update: &SettingsUpdate) -> Result<(Option<String>, Option<f64>, Option<f64>)> {
    let latitude = coordinate(update.latitude, 90.0, "latitude")?;
    let longitude = coordinate(update.longitude, 180.0, "longitude")?;
    match (latitude, longitude) {
        (Some(_), None) => return Err(AppError::validation("longitude")),
        (None, Some(_)) => return Err(AppError::validation("latitude")),
        _ => {}
    }
    let place_name = match update.place_name.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(name) => {
            if name.chars().count() > MAX_PLACE_NAME_CHARS || name.chars().any(char::is_control) {
                return Err(AppError::validation("placeName"));
            }
            if latitude.is_none() {
                return Err(AppError::validation("latitude"));
            }
            Some(name.to_owned())
        }
    };
    Ok((place_name, latitude, longitude))
}

/// Revision-checked. Changing the location clears the cache (it describes
/// another place). Turning weather off keeps the cache but stops refreshes.
/// Returns the saved settings and whether anything changed.
pub fn update_settings(
    connection: &mut Connection,
    update: SettingsUpdate,
    now: i64,
) -> Result<(WeatherSettings, bool)> {
    let (place_name, latitude, longitude) = normalized(&update)?;
    let transaction = connection.transaction()?;
    let current = settings(&transaction)?;
    if current.revision != update.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let moved = current.latitude != latitude || current.longitude != longitude;
    if !moved
        && current.enabled == update.enabled
        && current.place_name == place_name
        && current.units == update.units
    {
        return Ok((current, false));
    }
    transaction.execute(
        "UPDATE weather_settings
         SET enabled = ?1, place_name = ?2, latitude = ?3, longitude = ?4, units = ?5,
             updated_at = ?6, revision = revision + 1
         WHERE id = 1",
        params![
            update.enabled,
            place_name,
            latitude,
            longitude,
            update.units.as_str(),
            now
        ],
    )?;
    if moved {
        transaction.execute(
            "UPDATE weather_cache
             SET latitude = NULL, longitude = NULL, fetched_at = NULL, payload = NULL,
                 source = NULL, last_error = NULL, last_attempt_at = NULL
             WHERE id = 1",
            [],
        )?;
    }
    let saved = settings(&transaction)?;
    transaction.commit()?;
    Ok((saved, true))
}

fn freshness(fetched_at: Option<i64>, now: i64) -> Freshness {
    match fetched_at {
        None => Freshness::Never,
        Some(at) if now - at < FRESH_MS => Freshness::Fresh,
        Some(_) => Freshness::Stale,
    }
}

pub fn view(connection: &Connection, now: i64) -> Result<WeatherView> {
    let settings = settings(connection)?;
    let cache = cache(connection)?;
    let location = settings.location();
    let status = match (settings.enabled, &location) {
        (false, _) => Status::Disabled,
        (true, None) => Status::NotConfigured,
        (true, Some(_)) => Status::Ready,
    };
    let current = location.as_ref().is_some_and(|at| cache.describes(at));
    let (fetched_at, last_attempt_at, last_error) = if current {
        (cache.fetched_at, cache.last_attempt_at, cache.error())
    } else {
        (None, None, None)
    };
    let forecast = match (&status, current, &cache.payload) {
        (Status::Ready, true, Some(payload)) => serde_json::from_str::<Forecast>(payload)
            .ok()
            .map(|forecast| forecast.in_units(settings.units)),
        _ => None,
    };
    // A payload that no longer parses counts as never fetched.
    let fetched_at = if forecast.is_some() || status != Status::Ready {
        fetched_at
    } else {
        None
    };
    Ok(WeatherView {
        status,
        freshness: if last_error.is_some() && forecast.is_some() {
            Freshness::Stale
        } else {
            freshness(fetched_at, now)
        },
        settings,
        fetched_at,
        last_attempt_at,
        last_error,
        forecast,
        attribution: Attribution {
            text: ATTRIBUTION_TEXT,
            url: ATTRIBUTION_URL,
        },
    })
}

/// What to fetch now, or `None` while weather is off or has no location.
/// `manual` skips a request within [`MANUAL_MIN_INTERVAL_MS`] of the last
/// attempt so repeated clicks never hammer the provider.
pub fn refresh_request(
    connection: &Connection,
    now: i64,
    manual: bool,
) -> Result<Option<ForecastRequest>> {
    let settings = settings(connection)?;
    let Some(location) = settings.location().filter(|_| settings.enabled) else {
        return Ok(None);
    };
    if manual {
        let cache = cache(connection)?;
        if cache.describes(&location)
            && cache
                .last_attempt_at
                .is_some_and(|at| now >= at && now - at < MANUAL_MIN_INTERVAL_MS)
        {
            return Ok(None);
        }
    }
    Ok(Some(location))
}

/// When the background thread should refresh next: `None` while weather is
/// off or has no location (the thread then sleeps until settings change).
pub fn next_refresh_at(connection: &Connection) -> Result<Option<i64>> {
    let settings = settings(connection)?;
    let Some(location) = settings.location().filter(|_| settings.enabled) else {
        return Ok(None);
    };
    let cache = cache(connection)?;
    if !cache.describes(&location) {
        return Ok(Some(0));
    }
    let after_success = cache
        .fetched_at
        .map_or(0, |at| at.saturating_add(REFRESH_EVERY_MS));
    let after_failure = match (cache.last_error.is_some(), cache.last_attempt_at) {
        (true, Some(at)) => at.saturating_add(RETRY_AFTER_FAILURE_MS),
        _ => 0,
    };
    Ok(Some(after_success.max(after_failure)))
}

/// Stores a fetch outcome for `request`. A forecast replaces the cache; a
/// failure keeps the cached forecast and records the error code. Discards
/// the outcome (returns `false`) when weather was turned off or the location
/// changed while the request was in flight.
pub fn record_result(
    connection: &mut Connection,
    request: &ForecastRequest,
    outcome: std::result::Result<Forecast, FetchError>,
    now: i64,
) -> Result<bool> {
    let transaction = connection.transaction()?;
    let settings = settings(&transaction)?;
    if !settings.enabled || settings.location().as_ref() != Some(request) {
        return Ok(false);
    }
    let payload = match outcome {
        Ok(forecast) => {
            let payload = serde_json::to_string(&forecast)?;
            if payload.len() > MAX_PAYLOAD_BYTES {
                Err(FetchError::TooLarge)
            } else {
                Ok(payload)
            }
        }
        Err(error) => Err(error),
    };
    match payload {
        Ok(payload) => transaction.execute(
            "UPDATE weather_cache
             SET latitude = ?1, longitude = ?2, fetched_at = ?3, payload = ?4, source = ?5,
                 last_error = NULL, last_attempt_at = ?3
             WHERE id = 1",
            params![request.latitude, request.longitude, now, payload, SOURCE],
        )?,
        // The cache row only ever describes the configured location (a move
        // clears it), so setting the coordinates here keeps any payload.
        Err(error) => transaction.execute(
            "UPDATE weather_cache
             SET latitude = ?1, longitude = ?2, last_error = ?3, last_attempt_at = ?4
             WHERE id = 1",
            params![request.latitude, request.longitude, error.as_str(), now],
        )?,
    };
    transaction.commit()?;
    Ok(true)
}

/// Validates a place search. Allowed only while weather is on, since the
/// typed text goes to the provider.
pub fn place_query(connection: &Connection, query: &PlaceQuery) -> Result<String> {
    if !settings(connection)?.enabled {
        return Err(AppError::validation("enabled"));
    }
    let text = query.query.trim();
    let length = text.chars().count();
    if !(2..=100).contains(&length) || text.chars().any(char::is_control) {
        return Err(AppError::validation("query"));
    }
    Ok(text.to_owned())
}

pub fn search_places(provider: &dyn Provider, text: &str) -> PlaceSearch {
    match provider.search(text) {
        Ok(places) => PlaceSearch {
            places,
            error: None,
        },
        Err(error) => PlaceSearch {
            places: Vec::new(),
            error: Some(error),
        },
    }
}

/// One full refresh on a single connection. Used by tests and tools; the app
/// splits the steps across worker calls so the network never holds the
/// database (see `commands::weather`).
pub fn refresh_once(
    connection: &mut Connection,
    provider: &dyn Provider,
    now: i64,
    manual: bool,
) -> Result<bool> {
    let Some(request) = refresh_request(connection, now, manual)? else {
        return Ok(false);
    };
    let outcome = provider.forecast(&request);
    record_result(connection, &request, outcome, now)
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    for sql in [
        "SELECT enabled, place_name, latitude, longitude, units, updated_at, revision
         FROM weather_settings LIMIT 0",
        "SELECT latitude, longitude, fetched_at, payload, source, last_error, last_attempt_at
         FROM weather_cache LIMIT 0",
    ] {
        connection.prepare(sql)?;
    }
    let rows: i64 = connection.query_row(
        "SELECT (SELECT count(*) FROM weather_settings WHERE id = 1)
              + (SELECT count(*) FROM weather_cache WHERE id = 1)
              + (SELECT count(*) FROM sqlite_schema WHERE type = 'trigger'
                 AND name IN ('weather_settings_one_row', 'weather_cache_one_row'))",
        [],
        |row| row.get(0),
    )?;
    if rows != 4 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

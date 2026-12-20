//! Open-Meteo provider (user-approved 2026-12-19; CC BY 4.0, non-commercial
//! free tier). The HTTP transport is behind [`Fetch`] so tests run the real
//! URL building, allowlist and parsing against fixture bodies with no
//! network.
//!
//! Network policy ([`Ureq`]): https only, only `api.open-meteo.com` and
//! `geocoding-api.open-meteo.com`, a 10 s overall timeout, a 1 MB body cap,
//! no redirects at all (a 3xx is an error), and the generic User-Agent
//! "Homebase" with no other identifying headers.

use std::time::Duration;

use serde::Deserialize;

use super::provider::{Current, Day, FetchError, Forecast, ForecastRequest, Hour, Place, Provider};

pub const FORECAST_HOST: &str = "api.open-meteo.com";
pub const GEOCODING_HOST: &str = "geocoding-api.open-meteo.com";
pub const ALLOWED_HOSTS: [&str; 2] = [FORECAST_HOST, GEOCODING_HOST];
pub const TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_BODY_BYTES: u64 = 1_048_576;
pub const USER_AGENT: &str = "Homebase";
pub const MAX_PLACES: usize = 10;
const MAX_DAYS: usize = 7;
const MAX_TEXT: usize = 64;

/// Raw HTTPS GET returning the body of a 200 response.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError>;
}

/// Rejects anything but `https://<allowed host>/...` with no port or
/// credentials.
pub fn check_url(url: &str) -> Result<(), FetchError> {
    let rest = url.strip_prefix("https://").ok_or(FetchError::Blocked)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if ALLOWED_HOSTS.contains(&authority) && rest[authority.len()..].starts_with('/') {
        Ok(())
    } else {
        Err(FetchError::Blocked)
    }
}

/// Percent-encodes everything except RFC 3986 unreserved characters.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Only the coordinates vary; everything else is fixed. Metric units are
/// Open-Meteo's defaults and the cache's storage units.
pub fn forecast_url(request: &ForecastRequest) -> String {
    format!(
        "https://{FORECAST_HOST}/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset\
         &timezone=auto&forecast_days={MAX_DAYS}",
        request.latitude, request.longitude
    )
}

/// Only the typed search text varies.
pub fn search_url(query: &str) -> String {
    format!(
        "https://{GEOCODING_HOST}/v1/search?name={}&count={MAX_PLACES}&language=en&format=json",
        encode(query)
    )
}

// ---- Parsing ----

#[derive(Deserialize)]
struct RawForecast {
    timezone: String,
    utc_offset_seconds: i32,
    current: RawCurrent,
    hourly: RawHourly,
    daily: RawDaily,
}

#[derive(Deserialize)]
struct RawCurrent {
    time: String,
    temperature_2m: f64,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<f64>,
    weather_code: f64,
    wind_speed_10m: Option<f64>,
    is_day: Option<f64>,
}

#[derive(Deserialize)]
struct RawHourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct RawDaily {
    time: Vec<String>,
    weather_code: Vec<Option<f64>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f64>>,
    #[serde(default)]
    sunrise: Vec<Option<String>>,
    #[serde(default)]
    sunset: Vec<Option<String>>,
}

fn temperature(value: f64) -> Result<f64, FetchError> {
    if value.is_finite() && (-100.0..=70.0).contains(&value) {
        Ok(value)
    } else {
        Err(FetchError::Invalid)
    }
}

fn optional(value: Option<f64>, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && range.contains(value))
}

fn code(value: f64) -> Result<u8, FetchError> {
    if value.is_finite() && value.fract() == 0.0 && (0.0..=99.0).contains(&value) {
        Ok(value as u8)
    } else {
        Err(FetchError::Invalid)
    }
}

fn percent(value: Option<f64>) -> Option<u8> {
    optional(value, 0.0..=100.0).map(|value| value.round() as u8)
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// `YYYY-MM-DDTHH:MM`
fn is_local_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 16
        && text.is_ascii()
        && is_date(&text[..10])
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && [11, 12, 14, 15].iter().all(|&i| bytes[i].is_ascii_digit())
}

fn clean_text(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text.chars().count() <= MAX_TEXT && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

/// Parses and validates a forecast body. Keeps today's hours (the date of
/// the current reading, local to the location) and at most seven days;
/// entries with missing values are skipped.
pub fn parse_forecast(body: &[u8]) -> Result<Forecast, FetchError> {
    let raw: RawForecast = serde_json::from_slice(body).map_err(|_| FetchError::Invalid)?;
    let timezone = clean_text(&raw.timezone).ok_or(FetchError::Invalid)?;
    if !(-18 * 3600..=18 * 3600).contains(&raw.utc_offset_seconds)
        || !is_local_time(&raw.current.time)
    {
        return Err(FetchError::Invalid);
    }
    let current = Current {
        time: raw.current.time.clone(),
        temperature: temperature(raw.current.temperature_2m)?,
        apparent_temperature: optional(raw.current.apparent_temperature, -100.0..=80.0),
        humidity: percent(raw.current.relative_humidity_2m),
        wind_speed: optional(raw.current.wind_speed_10m, 0.0..=500.0),
        code: code(raw.current.weather_code)?,
        is_day: raw.current.is_day.is_none_or(|value| value != 0.0),
    };
    let today = &current.time[..10];
    let hourly_rows = &raw.hourly;
    let mut hourly = Vec::new();
    for (index, time) in hourly_rows.time.iter().enumerate() {
        if !is_local_time(time) {
            return Err(FetchError::Invalid);
        }
        if &time[..10] != today {
            continue;
        }
        let (Some(Some(temp)), Some(Some(weather))) = (
            hourly_rows.temperature_2m.get(index),
            hourly_rows.weather_code.get(index),
        ) else {
            continue;
        };
        hourly.push(Hour {
            time: time.clone(),
            temperature: temperature(*temp)?,
            code: code(*weather)?,
            precipitation_probability: percent(
                hourly_rows
                    .precipitation_probability
                    .get(index)
                    .copied()
                    .flatten(),
            ),
        });
    }
    let rows = &raw.daily;
    let mut daily = Vec::new();
    for (index, date) in rows.time.iter().enumerate().take(MAX_DAYS) {
        if !is_date(date) {
            return Err(FetchError::Invalid);
        }
        let (Some(Some(weather)), Some(Some(max)), Some(Some(min))) = (
            rows.weather_code.get(index),
            rows.temperature_2m_max.get(index),
            rows.temperature_2m_min.get(index),
        ) else {
            continue;
        };
        let local = |values: &Vec<Option<String>>| {
            values
                .get(index)
                .cloned()
                .flatten()
                .filter(|text| is_local_time(text))
        };
        daily.push(Day {
            date: date.clone(),
            code: code(*weather)?,
            max: temperature(*max)?,
            min: temperature(*min)?,
            precipitation_probability: percent(
                rows.precipitation_probability_max
                    .get(index)
                    .copied()
                    .flatten(),
            ),
            sunrise: local(&rows.sunrise),
            sunset: local(&rows.sunset),
        });
    }
    if daily.is_empty() {
        return Err(FetchError::Invalid);
    }
    Ok(Forecast {
        timezone,
        utc_offset_seconds: raw.utc_offset_seconds,
        current,
        hourly,
        daily,
    })
}

#[derive(Deserialize)]
struct RawSearch {
    #[serde(default)]
    results: Vec<RawPlace>,
}

#[derive(Deserialize)]
struct RawPlace {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
    timezone: Option<String>,
}

/// Parses a geocoding body. No `results` key means no matches.
pub fn parse_places(body: &[u8]) -> Result<Vec<Place>, FetchError> {
    let raw: RawSearch = serde_json::from_slice(body).map_err(|_| FetchError::Invalid)?;
    Ok(raw
        .results
        .into_iter()
        .filter_map(|place| {
            let valid = place.latitude.is_finite()
                && place.latitude.abs() <= 90.0
                && place.longitude.is_finite()
                && place.longitude.abs() <= 180.0;
            Some(Place {
                name: clean_text(&place.name).filter(|_| valid)?,
                admin1: place.admin1.as_deref().and_then(clean_text),
                country: place.country.as_deref().and_then(clean_text),
                latitude: place.latitude,
                longitude: place.longitude,
                timezone: place.timezone.as_deref().and_then(clean_text),
            })
        })
        .take(MAX_PLACES)
        .collect())
}

/// The Open-Meteo provider over any transport.
pub struct OpenMeteo<F: Fetch> {
    fetch: F,
}

impl<F: Fetch> OpenMeteo<F> {
    pub fn new(fetch: F) -> Self {
        Self { fetch }
    }
}

impl<F: Fetch> Provider for OpenMeteo<F> {
    fn forecast(&self, request: &ForecastRequest) -> Result<Forecast, FetchError> {
        let url = forecast_url(request);
        check_url(&url)?;
        parse_forecast(&self.fetch.get(&url)?)
    }

    fn search(&self, query: &str) -> Result<Vec<Place>, FetchError> {
        let url = search_url(query);
        check_url(&url)?;
        parse_places(&self.fetch.get(&url)?)
    }
}

/// The real transport. Built once and reused.
pub struct Ureq {
    agent: ureq::Agent,
}

impl Default for Ureq {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .user_agent(USER_AGENT)
            .build()
            .into();
        Self { agent }
    }
}

fn transport_error(error: ureq::Error) -> FetchError {
    match error {
        ureq::Error::Timeout(_) => FetchError::Timeout,
        ureq::Error::BodyExceedsLimit(_) => FetchError::TooLarge,
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            FetchError::Offline
        }
        ureq::Error::BadUri(_) => FetchError::Blocked,
        _ => FetchError::Http,
    }
}

impl Fetch for Ureq {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        check_url(url)?;
        let mut response = self
            .agent
            .get(url)
            .header("Accept", "application/json")
            .call()
            .map_err(transport_error)?;
        if response.status().as_u16() != 200 {
            return Err(FetchError::Http);
        }
        response
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(transport_error)
    }
}

pub fn provider() -> OpenMeteo<Ureq> {
    OpenMeteo::new(Ureq::default())
}

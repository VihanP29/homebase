//! Provider contract and the normalized forecast the cache stores (metric).

use serde::{Deserialize, Serialize};

use super::Units;

/// The only data sent for a forecast: the configured coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForecastRequest {
    pub latitude: f64,
    pub longitude: f64,
}

/// Why a fetch failed. Stored as a code; raw messages are never kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FetchError {
    /// No connection, DNS failure or connection refused.
    Offline,
    Timeout,
    /// A status other than 200 (including any redirect).
    Http,
    TooLarge,
    /// The body did not parse or failed validation.
    Invalid,
    /// The URL was not https or not on the host allowlist.
    Blocked,
}

impl FetchError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Timeout => "timeout",
            Self::Http => "http",
            Self::TooLarge => "too_large",
            Self::Invalid => "invalid",
            Self::Blocked => "blocked",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Offline,
            Self::Timeout,
            Self::Http,
            Self::TooLarge,
            Self::Invalid,
            Self::Blocked,
        ]
        .into_iter()
        .find(|error| error.as_str() == value)
    }
}

pub trait Provider: Send + Sync {
    fn forecast(&self, request: &ForecastRequest) -> Result<Forecast, FetchError>;
    fn search(&self, query: &str) -> Result<Vec<Place>, FetchError>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Current {
    /// Local time at the location, `YYYY-MM-DDTHH:MM`.
    pub time: String,
    pub temperature: f64,
    pub apparent_temperature: Option<f64>,
    pub humidity: Option<u8>,
    pub wind_speed: Option<f64>,
    /// WMO weather interpretation code (0–99), labelled in the UI.
    pub code: u8,
    pub is_day: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hour {
    pub time: String,
    pub temperature: f64,
    pub code: u8,
    pub precipitation_probability: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// Local date at the location, `YYYY-MM-DD`.
    pub date: String,
    pub code: u8,
    pub max: f64,
    pub min: f64,
    pub precipitation_probability: Option<u8>,
    pub sunrise: Option<String>,
    pub sunset: Option<String>,
}

/// Current conditions, today's hours and up to seven days. Stored metric
/// (°C, km/h); [`Forecast::in_units`] converts for display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Forecast {
    pub timezone: String,
    pub utc_offset_seconds: i32,
    pub current: Current,
    pub hourly: Vec<Hour>,
    pub daily: Vec<Day>,
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0 + 0.0
}

fn fahrenheit(celsius: f64) -> f64 {
    round1(celsius * 9.0 / 5.0 + 32.0)
}

fn mph(kmh: f64) -> f64 {
    round1(kmh / 1.609_344)
}

impl Forecast {
    pub fn in_units(mut self, units: Units) -> Self {
        if units == Units::Imperial {
            let current = &mut self.current;
            current.temperature = fahrenheit(current.temperature);
            current.apparent_temperature = current.apparent_temperature.map(fahrenheit);
            current.wind_speed = current.wind_speed.map(mph);
            for hour in &mut self.hourly {
                hour.temperature = fahrenheit(hour.temperature);
            }
            for day in &mut self.daily {
                day.max = fahrenheit(day.max);
                day.min = fahrenheit(day.min);
            }
        }
        self
    }
}

/// A geocoding result. `latitude`/`longitude` are what the settings save.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    pub admin1: Option<String>,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: Option<String>,
}

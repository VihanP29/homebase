//! Weather rules. Synthetic data, isolated temporary profiles and a FAKE
//! transport: no test here touches the network.

use std::sync::Mutex;

use serde_json::{json, Value};

use super::open_meteo::{self, check_url, forecast_url, search_url, Fetch, OpenMeteo};
use super::*;
use crate::{capture::test_support::open, recovery};

const NOW: i64 = 1_797_727_500_000;
const MIN: i64 = 60_000;

fn fixtures() -> Value {
    serde_json::from_str(include_str!("../../../contracts/fixtures/weather.json")).unwrap()
}

fn body(name: &str) -> Vec<u8> {
    serde_json::to_vec(&fixtures()[name]).unwrap()
}

/// Records every URL and answers with a queued result (or the fixture
/// forecast when the queue is empty).
#[derive(Default)]
struct FakeFetch {
    urls: Mutex<Vec<String>>,
    replies: Mutex<Vec<std::result::Result<Vec<u8>, FetchError>>>,
}

impl FakeFetch {
    fn failing(error: FetchError) -> Self {
        let fake = Self::default();
        fake.replies.lock().unwrap().push(Err(error));
        fake
    }

    fn calls(&self) -> usize {
        self.urls.lock().unwrap().len()
    }
}

impl Fetch for FakeFetch {
    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        self.urls.lock().unwrap().push(url.to_owned());
        self.replies
            .lock()
            .unwrap()
            .pop()
            .unwrap_or_else(|| Ok(body("openMeteoForecast")))
    }
}

impl Fetch for &FakeFetch {
    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        (*self).get(url)
    }
}

fn provider(fake: &FakeFetch) -> OpenMeteo<&FakeFetch> {
    OpenMeteo::new(fake)
}

fn update(db: &mut Connection, changes: Value) -> std::result::Result<WeatherSettings, AppError> {
    let current = settings(db).unwrap();
    let mut base = json!({
        "expectedRevision": current.revision, "enabled": current.enabled,
        "placeName": current.place_name, "latitude": current.latitude,
        "longitude": current.longitude, "units": current.units,
    });
    if let (Value::Object(base), Value::Object(changes)) = (&mut base, changes) {
        base.extend(changes);
    }
    update_settings(db, serde_json::from_value(base).unwrap(), NOW).map(|(saved, _)| saved)
}

fn turn_on(db: &mut Connection) -> WeatherSettings {
    update(
        db,
        json!({ "enabled": true, "placeName": "Testville", "latitude": 47.3769, "longitude": 8.5417 }),
    )
    .unwrap()
}

// ---- Settings ----

#[test]
fn weather_is_off_by_default_and_validates_its_schema() {
    let (_temp, _profile, db) = open();
    validate_schema(&db).unwrap();
    let saved = settings(&db).unwrap();
    assert!(!saved.enabled);
    assert_eq!(saved.latitude, None);
    assert_eq!(saved.units, Units::Metric);
    let view = view(&db, NOW).unwrap();
    assert_eq!(view.status, Status::Disabled);
    assert_eq!(view.freshness, Freshness::Never);
    assert_eq!(view.attribution.text, "Weather data by Open-Meteo.com");
}

#[test]
fn schema_guard_rejects_missing_rows_and_triggers() {
    let (_temp, _profile, db) = open();
    assert!(db.execute("DELETE FROM weather_settings", []).is_err());
    db.execute_batch("DROP TRIGGER weather_cache_one_row; DELETE FROM weather_cache;")
        .unwrap();
    assert_eq!(
        validate_schema(&db).unwrap_err().code,
        ErrorCode::Unavailable
    );
}

#[test]
fn settings_updates_are_revision_checked_and_validated() {
    let (_temp, _profile, mut db) = open();
    let on = turn_on(&mut db);
    assert_eq!(on.revision, 1);
    assert!(on.enabled);
    assert_eq!(on.place_name.as_deref(), Some("Testville"));

    // Stale revision.
    let stale = json!({ "expectedRevision": 0, "enabled": false, "placeName": null,
        "latitude": null, "longitude": null, "units": "metric" });
    let error = update_settings(&mut db, serde_json::from_value(stale).unwrap(), NOW).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);

    // No change, no revision bump.
    let (same, changed) = update_settings(
        &mut db,
        serde_json::from_value(json!({ "expectedRevision": 1, "enabled": true,
            "placeName": "  Testville ", "latitude": 47.3769, "longitude": 8.5417, "units": "metric" }))
        .unwrap(),
        NOW,
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(same.revision, 1);

    for (changes, field) in [
        (json!({ "latitude": 91.0 }), "latitude"),
        (json!({ "longitude": -180.5 }), "longitude"),
        (
            json!({ "latitude": 10.0, "longitude": null, "placeName": null }),
            "longitude",
        ),
        (
            json!({ "latitude": null, "longitude": null, "placeName": "Nowhere" }),
            "latitude",
        ),
        (json!({ "placeName": "x".repeat(201) }), "placeName"),
        (json!({ "placeName": "Bad\u{7}name" }), "placeName"),
    ] {
        let error = update(&mut db, changes).unwrap_err();
        assert_eq!(error.field, Some(field));
    }
    // Unknown units or fields never decode.
    for bad in [
        json!({ "expectedRevision": 1, "enabled": true, "placeName": null, "latitude": null,
            "longitude": null, "units": "kelvin" }),
        json!({ "expectedRevision": 1, "enabled": true, "placeName": null, "latitude": null,
            "longitude": null, "units": "metric", "deviceId": "x" }),
    ] {
        assert!(serde_json::from_value::<SettingsUpdate>(bad).is_err());
    }

    // Coordinates are kept to four decimals; enabling without a location is
    // allowed and reads as "not configured".
    let saved = update(
        &mut db,
        json!({ "latitude": 47.376_912_3, "longitude": -8.541_66 }),
    )
    .unwrap();
    assert_eq!(
        (saved.latitude, saved.longitude),
        (Some(47.3769), Some(-8.5417))
    );
    update(
        &mut db,
        json!({ "latitude": null, "longitude": null, "placeName": null }),
    )
    .unwrap();
    assert_eq!(view(&db, NOW).unwrap().status, Status::NotConfigured);
}

// ---- Provider: URLs, allowlist, parsing ----

#[test]
fn urls_go_only_to_allowed_hosts_and_carry_only_the_location() {
    let request = ForecastRequest {
        latitude: 47.3769,
        longitude: -8.5,
    };
    let url = forecast_url(&request);
    assert!(url
        .starts_with("https://api.open-meteo.com/v1/forecast?latitude=47.3769&longitude=-8.5000&"));
    check_url(&url).unwrap();
    for part in [
        "timezone=auto",
        "forecast_days=7",
        "current=",
        "hourly=",
        "daily=",
    ] {
        assert!(url.contains(part), "{part}");
    }
    let search = search_url("São Paulo & co/?#");
    assert_eq!(
        search,
        "https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo%20%26%20co%2F%3F%23&count=10&language=en&format=json"
    );
    check_url(&search).unwrap();

    for blocked in [
        "http://api.open-meteo.com/v1/forecast",
        "https://api.open-meteo.com.evil.test/v1/forecast",
        "https://evil.test/?h=api.open-meteo.com",
        "https://user@api.open-meteo.com/v1/forecast",
        "https://api.open-meteo.com:8443/v1/forecast",
        "https://api.open-meteo.com",
        "https://127.0.0.1/v1/forecast",
        "file:///etc/hosts",
    ] {
        assert_eq!(check_url(blocked), Err(FetchError::Blocked), "{blocked}");
    }
    assert_eq!(open_meteo::USER_AGENT, "Homebase");
    assert_eq!(open_meteo::TIMEOUT.as_secs(), 10);
    assert_eq!(open_meteo::MAX_BODY_BYTES, 1_048_576);
}

#[test]
fn forecast_parsing_keeps_today_and_the_week_and_skips_gaps() {
    let forecast = open_meteo::parse_forecast(&body("openMeteoForecast")).unwrap();
    assert_eq!(forecast.timezone, "Europe/Zurich");
    assert_eq!(forecast.utc_offset_seconds, 3600);
    assert_eq!(forecast.current.temperature, 3.4);
    assert_eq!(forecast.current.code, 3);
    assert!(forecast.current.is_day);
    // Today only; the hour with a missing temperature is skipped.
    let hours: Vec<&str> = forecast.hourly.iter().map(|h| &h.time[11..]).collect();
    assert_eq!(
        hours,
        ["12:00", "13:00", "14:00", "15:00", "17:00", "18:00"]
    );
    assert_eq!(forecast.hourly[4].precipitation_probability, None);
    assert_eq!(forecast.daily.len(), 7);
    assert_eq!(forecast.daily[4].min, -4.8);
    assert_eq!(
        forecast.daily[0].sunset.as_deref(),
        Some("2026-12-19T16:34")
    );

    // Matches the wire fixture exactly.
    let expected = fixtures()["view"]["forecast"].clone();
    assert_eq!(serde_json::to_value(&forecast).unwrap(), expected);

    let mut broken = fixtures()["openMeteoForecast"].clone();
    broken["current"]["weather_code"] = json!(3.5);
    assert_eq!(
        open_meteo::parse_forecast(&serde_json::to_vec(&broken).unwrap()),
        Err(FetchError::Invalid)
    );
    let mut hot = fixtures()["openMeteoForecast"].clone();
    hot["daily"]["temperature_2m_max"][0] = json!(1e9);
    assert_eq!(
        open_meteo::parse_forecast(&serde_json::to_vec(&hot).unwrap()),
        Err(FetchError::Invalid)
    );
    for junk in [&b"<html>"[..], b"{}", b"null"] {
        assert_eq!(open_meteo::parse_forecast(junk), Err(FetchError::Invalid));
    }
}

#[test]
fn imperial_units_convert_for_display_only() {
    let forecast = open_meteo::parse_forecast(&body("openMeteoForecast")).unwrap();
    let imperial = forecast.clone().in_units(Units::Imperial);
    assert_eq!(imperial.current.temperature, 38.1);
    assert_eq!(imperial.current.wind_speed, Some(7.0));
    assert_eq!(imperial.daily[0].min, 30.9);
    assert_eq!(forecast.clone().in_units(Units::Metric), forecast);
}

#[test]
fn place_search_parses_results_and_empty_answers() {
    let fake = FakeFetch::default();
    fake.replies
        .lock()
        .unwrap()
        .push(Ok(body("openMeteoSearch")));
    let result = search_places(&provider(&fake), "Testville");
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        fixtures()["placeSearch"]
    );
    assert!(fake.urls.lock().unwrap()[0].contains("name=Testville&"));

    fake.replies
        .lock()
        .unwrap()
        .push(Ok(body("openMeteoSearchEmpty")));
    assert!(search_places(&provider(&fake), "Nowhere").places.is_empty());

    let offline = FakeFetch::failing(FetchError::Offline);
    let result = search_places(&provider(&offline), "Testville");
    assert_eq!(result.error, Some(FetchError::Offline));
}

#[test]
fn place_search_needs_weather_on_and_a_sensible_query() {
    let (_temp, _profile, mut db) = open();
    let query = |text: &str| PlaceQuery { query: text.into() };
    assert_eq!(
        place_query(&db, &query("Testville")).unwrap_err().field,
        Some("enabled")
    );
    update(&mut db, json!({ "enabled": true })).unwrap();
    assert_eq!(
        place_query(&db, &query("  Testville ")).unwrap(),
        "Testville"
    );
    for bad in ["", " x ", &"y".repeat(101), "a\nb"] {
        assert_eq!(
            place_query(&db, &query(bad)).unwrap_err().field,
            Some("query")
        );
    }
}

// ---- Refresh and cache ----

#[test]
fn disabled_or_unconfigured_weather_never_fetches() {
    let (_temp, _profile, mut db) = open();
    let fake = FakeFetch::default();
    assert!(!refresh_once(&mut db, &provider(&fake), NOW, true).unwrap());
    assert_eq!(next_refresh_at(&db).unwrap(), None);
    update(&mut db, json!({ "enabled": true })).unwrap();
    assert!(!refresh_once(&mut db, &provider(&fake), NOW, false).unwrap());
    assert_eq!(next_refresh_at(&db).unwrap(), None);
    // A location without turning weather on also sends nothing.
    update(
        &mut db,
        json!({ "enabled": false, "latitude": 1.0, "longitude": 2.0 }),
    )
    .unwrap();
    assert!(!refresh_once(&mut db, &provider(&fake), NOW, true).unwrap());
    assert_eq!(fake.calls(), 0);
}

#[test]
fn refresh_caches_the_forecast_with_freshness() {
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    assert_eq!(next_refresh_at(&db).unwrap(), Some(0));
    let fake = FakeFetch::default();
    assert!(refresh_once(&mut db, &provider(&fake), NOW, false).unwrap());
    assert_eq!(fake.calls(), 1);
    assert!(fake.urls.lock().unwrap()[0].contains("latitude=47.3769&longitude=8.5417"));

    let fresh = view(&db, NOW + 59 * MIN).unwrap();
    assert_eq!(fresh.status, Status::Ready);
    assert_eq!(fresh.freshness, Freshness::Fresh);
    assert_eq!(fresh.fetched_at, Some(NOW));
    assert_eq!(fresh.last_error, None);
    assert_eq!(fresh.forecast.as_ref().unwrap().daily.len(), 7);
    assert_eq!(
        view(&db, NOW + 60 * MIN).unwrap().freshness,
        Freshness::Stale
    );
    assert_eq!(next_refresh_at(&db).unwrap(), Some(NOW + 30 * MIN));

    // A manual refresh right after an attempt does nothing.
    assert!(!refresh_once(&mut db, &provider(&fake), NOW + 30_000, true).unwrap());
    assert_eq!(fake.calls(), 1);
    assert!(refresh_once(&mut db, &provider(&fake), NOW + 2 * MIN, true).unwrap());
    assert_eq!(fake.calls(), 2);

    // Units convert the cached metric forecast without refetching.
    update(&mut db, json!({ "units": "imperial" })).unwrap();
    let imperial = view(&db, NOW + 2 * MIN).unwrap();
    assert_eq!(imperial.forecast.unwrap().current.temperature, 38.1);
    assert_eq!(imperial.fetched_at, Some(NOW + 2 * MIN));
}

#[test]
fn a_failed_refresh_keeps_the_cache_and_records_the_error() {
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    let fake = FakeFetch::default();
    refresh_once(&mut db, &provider(&fake), NOW, false).unwrap();
    let before = view(&db, NOW).unwrap().forecast;

    let later = NOW + 90 * MIN;
    for error in [
        FetchError::Offline,
        FetchError::Timeout,
        FetchError::Http,
        FetchError::TooLarge,
    ] {
        let failing = FakeFetch::failing(error);
        assert!(refresh_once(&mut db, &provider(&failing), later, false).unwrap());
        let stale = view(&db, later).unwrap();
        assert_eq!(stale.freshness, Freshness::Stale);
        assert_eq!(stale.forecast, before);
        assert_eq!(stale.fetched_at, Some(NOW));
        assert_eq!(stale.last_attempt_at, Some(later));
        assert_eq!(stale.last_error, Some(error));
    }
    // Retries back off after a failure.
    assert_eq!(next_refresh_at(&db).unwrap(), Some(later + 10 * MIN));

    // An invalid body is a failure too.
    let junk = FakeFetch::default();
    junk.replies
        .lock()
        .unwrap()
        .push(Ok(b"{\"oops\":1}".to_vec()));
    refresh_once(&mut db, &provider(&junk), later + 20 * MIN, false).unwrap();
    assert_eq!(
        view(&db, later).unwrap().last_error,
        Some(FetchError::Invalid)
    );

    // Success clears the error.
    refresh_once(&mut db, &provider(&fake), later + 30 * MIN, false).unwrap();
    let recovered = view(&db, later + 30 * MIN).unwrap();
    assert_eq!(recovered.last_error, None);
    assert_eq!(recovered.freshness, Freshness::Fresh);

    // A failure with no cache yet still shows "never" with the error.
    let (_t, _p, mut empty) = open();
    turn_on(&mut empty);
    let failing = FakeFetch::failing(FetchError::Offline);
    refresh_once(&mut empty, &provider(&failing), NOW, false).unwrap();
    let never = view(&empty, NOW).unwrap();
    assert_eq!(never.freshness, Freshness::Never);
    assert_eq!(never.last_error, Some(FetchError::Offline));
    assert_eq!(never.forecast, None);
}

#[test]
fn turning_off_or_moving_discards_in_flight_results() {
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    let fake = FakeFetch::default();
    let forecast = |fake: &FakeFetch| {
        provider(fake).forecast(&ForecastRequest {
            latitude: 47.3769,
            longitude: 8.5417,
        })
    };
    let request = refresh_request(&db, NOW, false).unwrap().unwrap();
    let outcome = forecast(&fake);
    // Weather turned off while the request was in flight.
    update(&mut db, json!({ "enabled": false })).unwrap();
    assert!(!record_result(&mut db, &request, outcome, NOW).unwrap());
    assert_eq!(view(&db, NOW).unwrap().fetched_at, None);
    assert_eq!(next_refresh_at(&db).unwrap(), None);

    // The location changed while the request was in flight.
    update(&mut db, json!({ "enabled": true })).unwrap();
    let request = refresh_request(&db, NOW, false).unwrap().unwrap();
    let outcome = forecast(&fake);
    update(
        &mut db,
        json!({ "latitude": 40.1, "longitude": -105.2, "placeName": "Elsewhere" }),
    )
    .unwrap();
    assert!(!record_result(&mut db, &request, outcome, NOW).unwrap());
    assert_eq!(view(&db, NOW).unwrap().freshness, Freshness::Never);
}

#[test]
fn changing_location_clears_the_cache_and_turning_off_hides_it() {
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    let fake = FakeFetch::default();
    refresh_once(&mut db, &provider(&fake), NOW, false).unwrap();

    // Off: nothing shown, nothing fetched, cache kept for when it's back on.
    update(&mut db, json!({ "enabled": false })).unwrap();
    let off = view(&db, NOW).unwrap();
    assert_eq!(off.status, Status::Disabled);
    assert_eq!(off.forecast, None);
    update(&mut db, json!({ "enabled": true })).unwrap();
    assert!(view(&db, NOW).unwrap().forecast.is_some());

    // Renaming the place keeps the cache; moving clears it.
    update(&mut db, json!({ "placeName": "Home" })).unwrap();
    assert!(view(&db, NOW).unwrap().forecast.is_some());
    update(&mut db, json!({ "latitude": 40.1, "longitude": -105.2 })).unwrap();
    let moved = view(&db, NOW).unwrap();
    assert_eq!(moved.freshness, Freshness::Never);
    assert_eq!(moved.forecast, None);
    let payload: Option<String> = db
        .query_row("SELECT payload FROM weather_cache", [], |row| row.get(0))
        .unwrap();
    assert_eq!(payload, None);
    assert_eq!(next_refresh_at(&db).unwrap(), Some(0));
}

#[test]
fn an_unreadable_cached_payload_counts_as_never_fetched() {
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    refresh_once(&mut db, &provider(&FakeFetch::default()), NOW, false).unwrap();
    db.execute("UPDATE weather_cache SET payload = '{\"other\":1}'", [])
        .unwrap();
    let view = view(&db, NOW).unwrap();
    assert_eq!(view.freshness, Freshness::Never);
    assert_eq!(view.forecast, None);
}

// ---- Backup and wire contract ----

#[test]
fn backups_cover_weather_settings_and_cache() {
    let (_temp, profile, mut db) = open();
    turn_on(&mut db);
    refresh_once(&mut db, &provider(&FakeFetch::default()), NOW, false).unwrap();
    let before = view(&db, NOW).unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    update(
        &mut db,
        json!({ "enabled": false, "latitude": null, "longitude": null, "placeName": null }),
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    validate_schema(&db).unwrap();
    assert_eq!(view(&db, NOW).unwrap(), before);
}

fn key_paths(value: &Value, prefix: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let path = format!("{prefix}.{key}");
                out.push(path.clone());
                key_paths(inner, &path, out);
            }
        }
        Value::Array(items) => {
            if let Some(first) = items.first() {
                key_paths(first, &format!("{prefix}[]"), out);
            }
        }
        _ => {}
    }
}

fn same_keys(actual: &Value, fixture: &Value) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    key_paths(actual, "", &mut a);
    key_paths(fixture, "", &mut b);
    a.sort();
    b.sort();
    assert_eq!(a, b);
}

#[test]
fn serialized_records_match_the_shared_fixture() {
    let fixtures = fixtures();
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    refresh_once(&mut db, &provider(&FakeFetch::default()), NOW, false).unwrap();
    let view = view(&db, NOW).unwrap();
    same_keys(&serde_json::to_value(&view).unwrap(), &fixtures["view"]);
    same_keys(
        &serde_json::to_value(&view.settings).unwrap(),
        &fixtures["settings"],
    );
    assert_eq!(
        serde_json::to_value(&view).unwrap()["forecast"],
        fixtures["view"]["forecast"]
    );
}

#[test]
fn a_recent_cache_is_stale_immediately_after_offline_failure() {
    let (_temp, _profile, mut db) = open();
    turn_on(&mut db);
    refresh_once(&mut db, &provider(&FakeFetch::default()), NOW, false).unwrap();
    refresh_once(
        &mut db,
        &provider(&FakeFetch::failing(FetchError::Offline)),
        NOW + MIN,
        true,
    )
    .unwrap();
    assert_eq!(view(&db, NOW + MIN).unwrap().freshness, Freshness::Stale);
}

#[test]
fn malformed_unicode_timestamp_is_rejected() {
    let mut raw = fixtures()["openMeteoForecast"].clone();
    raw["current"]["time"] = json!("2026-12-1é12:00");
    assert_eq!(
        open_meteo::parse_forecast(&serde_json::to_vec(&raw).unwrap()),
        Err(FetchError::Invalid)
    );
}

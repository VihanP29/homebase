//! M6 end-to-end domain gate. Every test owns a temporary synthetic profile.
use homebase::{
    capture::inbox,
    db::Profile,
    finance, layout, reviews, search,
    settings::{self, SettingsUpdate, Theme},
    shopping, timeline, weather,
};
use serde_json::{json, Value};
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;
const DAY: &str = "2027-01-15";
const MONDAY: &str = "2027-01-11";

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn decode<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

#[test]
fn purchase_flows_once_to_budget_review_and_search_but_never_exposes_amounts_in_activity() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::System,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();

    finance::create_budget(
        &mut db,
        decode(json!({"id":id(),"month":"2027-01","amountMinor":20000,"currency":"USD"})),
        NOW,
    )
    .unwrap();
    for (currency, amount) in [("USD", 10), ("USD", 20), ("JPY", 1500)] {
        finance::create_transaction(
            &mut db,
            decode(json!({"id":id(),"kind":"expense","amountMinor":amount,
            "localDate":DAY,"currency":currency,"description":"Synthetic travel"})),
            NOW,
        )
        .unwrap();
    }
    finance::create_bill(
        &mut db,
        decode(
            json!({"id":id(),"name":"Studio rent","kind":"bill","amountMinor":9800,
        "currency":"USD","cadence":"monthly","nextDueDate":"2027-01-18"}),
        ),
        NOW,
    )
    .unwrap();
    let summary = finance::summary(&db, MONDAY, DAY).unwrap();
    assert_eq!(summary.totals.len(), 2);
    assert_eq!(summary.budgets[0].spent_minor, 30);
    assert_eq!(summary.budgets[0].remaining_minor, 19970);

    let capture = inbox::capture(
        &mut db,
        decode(
            json!({"id":id(),"source":"inbox","text":"Secret shopping memo","privacy":"private"}),
        ),
        NOW,
    )
    .unwrap()
    .item;
    let item = shopping::convert_inbox_item(
        &mut db,
        decode(
            json!({"itemId":capture.id,"expectedRevision":capture.revision,
        "operationId":id(),"shoppingItemId":id(),"collection":"groceries","name":"Testpears"}),
        ),
        NOW,
    )
    .unwrap()
    .item
    .unwrap();
    for archived in [true, false] {
        let current = inbox::get(&db, &capture.id).unwrap().unwrap();
        inbox::set_archived(&mut db,decode(json!({"items":[{"id":capture.id,"expectedRevision":current.revision}],"archived":archived})),NOW).unwrap();
    }
    assert_eq!(
        inbox::get(&db, &capture.id).unwrap().unwrap().state,
        inbox::State::Converted
    );
    let zone = jiff::tz::TimeZone::UTC;
    let before = reviews::week::compute(&db, MONDAY, &zone, &[], NOW).unwrap();
    assert_eq!(
        before.personal.unwrap().shopping.unwrap().items[0].id,
        item.id
    );
    assert_eq!(
        before.finances.unwrap().bills.unwrap().items[0].name,
        "Studio rent"
    );
    let purchased = shopping::mark_purchased(
        &mut db,
        decode(json!({"id":item.id,"expectedRevision":item.revision,
        "purchaseId":id(),"purchasedDate":DAY,"actualPriceMinor":12345,"currency":"USD"})),
        NOW,
    )
    .unwrap()
    .0;
    assert_eq!(
        finance::summary(&db, MONDAY, DAY).unwrap().budgets[0].spent_minor,
        30
    );
    let confirm = || {
        decode(
            json!({"itemId":item.id,"expectedRevision":purchased.revision,
        "transactionId":id(),"amountMinor":12345,"currency":"USD"}),
        )
    };
    let first = shopping::confirm_expense(&mut db, confirm(), NOW).unwrap();
    let retry = shopping::confirm_expense(&mut db, confirm(), NOW + 1).unwrap();
    assert!(first.created && !retry.created);
    assert_eq!(first.transaction_id, retry.transaction_id);
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM transactions WHERE source='shopping' AND source_id=?1",
            [&item.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
    let after = reviews::week::compute(&db, MONDAY, &zone, &[], NOW).unwrap();
    assert_eq!(after.personal.unwrap().shopping.unwrap().total, 0);
    let finance = after.finances.unwrap();
    assert_eq!(finance.budgets[0].remaining_minor, "7625");
    assert!(finance
        .spending
        .iter()
        .any(|s| s.currency == "USD" && s.amount_minor == "12375"));
    assert!(finance
        .spending
        .iter()
        .any(|s| s.currency == "JPY" && s.amount_minor == "1500"));

    let goal = finance::save_goal(
        &mut db,
        decode(json!({"id":id(),"name":"Secret travel fund",
        "targetMinor":12345,"currency":"USD"})),
        NOW,
    )
    .unwrap()
    .goal;
    finance::save_contribution(
        &mut db,
        decode(
            json!({"id":id(),"goalId":goal.id,"expectedRevision":goal.revision,
        "amountMinor":12345,"localDate":DAY}),
        ),
        false,
        NOW,
    )
    .unwrap();

    let results = search::search(&db, &decode(json!({"query":"Testpears"}))).unwrap();
    assert!(results.iter().any(|r| r.entity_type == "transaction"
        && r.entity_id == first.transaction_id
        && r.snippet.is_none()));
    assert!(results
        .iter()
        .any(|r| r.entity_type == "shopping_item" && r.entity_id == item.id));
    let timeline =
        timeline::timeline(&db, &decode(json!({"from":DAY,"to":DAY,"timeZone":"UTC"}))).unwrap();
    let text = serde_json::to_string(&timeline).unwrap();
    for event in ["shopping.purchased", "finance.savings_reached"] {
        assert!(text.contains(event));
    }
    assert!(
        !text.contains("Secret travel fund")
            && !text.contains("Testpears")
            && !text.contains("Secret shopping memo")
    );
    assert!(!text.contains("amountMinor") && !text.contains("123.45"));
}

struct FakeWeather(bool);
impl weather::Provider for FakeWeather {
    fn forecast(
        &self,
        _: &weather::ForecastRequest,
    ) -> Result<weather::Forecast, weather::FetchError> {
        if !self.0 {
            return Err(weather::FetchError::Offline);
        }
        let fixture: Value =
            serde_json::from_str(include_str!("../../contracts/fixtures/weather.json")).unwrap();
        weather::open_meteo::parse_forecast(
            &serde_json::to_vec(&fixture["openMeteoForecast"]).unwrap(),
        )
    }
    fn search(&self, _: &str) -> Result<Vec<weather::Place>, weather::FetchError> {
        panic!("unexpected geocoding")
    }
}

#[test]
fn offline_forecast_survives_restart_and_layout_round_trips() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let active = layout::active(&db).unwrap();
    let widgets = vec![
        ("weather",json!({"title":"Weather","hourly":true})),
        ("world-clocks",json!({"title":"Time","clocks":[{"zone":"Asia/Tokyo","label":"Tokyo"}],"hour12":false})),
    ].into_iter().enumerate().map(|(i,(kind,config))| decode(json!({"id":id(),"typeId":kind,"configVersion":1,
        "config":config,"collapsed":false,"pinned":false,"placements":{"wide":{"x":i*4,"y":0,"w":4,"h":10},
        "compact":{"x":0,"y":i*10,"w":6,"h":10}}}))).collect::<Vec<layout::Widget>>();
    layout::save(
        &mut db,
        layout::LayoutDraft {
            layout_id: active.id,
            expected_revision: active.revision,
            widgets: widgets.clone(),
        },
        NOW,
    )
    .unwrap();
    weather::update_settings(
        &mut db,
        decode(json!({"enabled":true,"expectedRevision":0,"units":"metric",
        "latitude":47.3769,"longitude":8.5417,"placeName":"Testville"})),
        NOW,
    )
    .unwrap();
    weather::refresh_once(&mut db, &FakeWeather(true), NOW, false).unwrap();
    let original = weather::view(&db, NOW).unwrap().forecast.unwrap();
    drop(db);
    let mut db = profile.open().unwrap();
    assert_eq!(layout::active(&db).unwrap().widgets, widgets);
    let later = NOW + weather::REFRESH_EVERY_MS;
    weather::refresh_once(&mut db, &FakeWeather(false), later, false).unwrap();
    let cached = weather::view(&db, later).unwrap();
    assert_eq!(cached.last_error, Some(weather::FetchError::Offline));
    assert_eq!(cached.freshness, weather::Freshness::Stale);
    assert_eq!(cached.forecast, Some(original));
    assert_eq!(cached.fetched_at, Some(NOW));
}

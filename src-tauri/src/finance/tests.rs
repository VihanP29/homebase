use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::{db::Profile, recovery, search, settings};

const NOW: i64 = 1_800_000_000_000;
const DAY: &str = "2027-01-15";

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../contracts/fixtures/finance.json")).unwrap()
}

fn decode<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn add(
    db: &mut Connection,
    amount: i64,
    currency: &str,
    kind: &str,
    description: &str,
) -> Transaction {
    create_transaction(
        db,
        decode(json!({
            "id": new_id(), "kind": kind, "amountMinor": amount, "currency": currency,
            "localDate": DAY, "description": description, "notes": "private-notes-739812"
        })),
        NOW,
    )
    .unwrap()
    .transaction
}

#[test]
fn summaries_are_exact_and_keep_usd_and_jpy_separate() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    assert!(ensure_default_categories(&mut db, NOW).unwrap());
    assert!(!ensure_default_categories(&mut db, NOW + 1).unwrap());
    let mut entry = fixture()["expense"].clone();
    for response_only in ["source", "archivedAt", "revision"] {
        entry.as_object_mut().unwrap().remove(response_only);
    }
    create_transaction(&mut db, decode(entry), NOW).unwrap();
    add(&mut db, 20, "USD", "expense", "Second expense");
    add(&mut db, 20_000, "USD", "income", "Dividends");
    add(&mut db, 1500, "JPY", "expense", "Metro");
    let archived = add(&mut db, 999, "USD", "expense", "Archived entry");
    archive_transaction(
        &mut db,
        ArchiveChange {
            id: archived.id,
            archived: true,
            expected_revision: 0,
        },
        NOW,
    )
    .unwrap();
    create_budget(
        &mut db,
        decode(json!({
            "id": fixture()["monthSummary"]["budgets"][0]["budgetId"], "month": "2027-01",
            "amountMinor": 25000, "currency": "USD"
        })),
        NOW,
    )
    .unwrap();
    let view = overview(
        &db,
        &OverviewRequest {
            month: "2027-01".into(),
            today: DAY.into(),
        },
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&view.month_summary).unwrap(),
        fixture()["monthSummary"]
    );
    assert_eq!(view.week_summary.totals, view.month_summary.totals);
    assert_eq!(view.week_summary.budgets, view.month_summary.budgets);
    for _ in 0..10 {
        add(
            &mut db,
            money::MAX_MINOR,
            "CAD",
            "expense",
            "Large synthetic entry",
        );
    }
    let totals = summary(&db, DAY, DAY).unwrap().totals;
    assert_eq!(totals[0].spending_minor, 10_000_000_000_000_000);
    assert_eq!(
        serde_json::to_value(&totals[0]).unwrap()["spendingMinor"],
        "10000000000000000"
    );
}

#[test]
fn bill_payment_retries_same_due_date_and_retains_its_day_of_month() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let (bill, _) = create_bill(&mut db, decode(json!({
        "id": new_id(), "name": "Synthetic Internet", "kind": "subscription", "amountMinor": 1450,
        "currency": "USD", "cadence": "monthly", "nextDueDate": "2027-01-31"
    })), NOW).unwrap();
    let id = new_id();
    let payment = mark_bill_paid(
        &mut db,
        decode(json!({
            "billId": bill.id, "dueDate": bill.next_due_date, "paidOn": DAY,
            "transactionId": id, "expectedRevision": bill.revision
        })),
        NOW,
    )
    .unwrap();
    assert!(payment.created);
    assert_eq!(payment.bill.next_due_date, "2027-02-28");
    let retry = mark_bill_paid(
        &mut db,
        decode(json!({
            "billId": bill.id, "dueDate": bill.next_due_date, "paidOn": DAY,
            "transactionId": new_id(), "expectedRevision": bill.revision
        })),
        NOW + 1,
    )
    .unwrap();
    assert!(!retry.created);
    assert_eq!(retry.payment.transaction_id.as_deref(), Some(id.as_str()));
    assert_eq!(
        summary(&db, DAY, DAY).unwrap().totals[0].spending_minor,
        1450
    );
    let stale = mark_bill_paid(
        &mut db,
        decode(json!({
            "billId": bill.id, "dueDate": "2027-02-28", "paidOn": DAY,
            "transactionId": new_id(), "expectedRevision": bill.revision
        })),
        NOW + 2,
    )
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict);
    let second = mark_bill_paid(
        &mut db,
        decode(json!({
            "billId": bill.id, "dueDate": "2027-02-28", "paidOn": "2027-02-28",
            "transactionId": new_id(), "expectedRevision": retry.bill.revision
        })),
        NOW + 3,
    )
    .unwrap();
    assert_eq!(second.bill.next_due_date, "2027-03-31");
    assert_eq!(second.bill.payments.len(), 2);
    let overdue = bills::upcoming(
        &[second.bill],
        time::date("2027-08-01", "today").unwrap(),
        30,
    )
    .unwrap();
    assert_eq!(overdue.items.len(), 2);
    assert_eq!(overdue.items[0].due_date, "2027-03-31");
    assert!(overdue.items[0].payable);
    assert_eq!(overdue.items[1].due_date, "2027-08-31");
    assert!(!overdue.items[1].payable);
}

#[test]
fn csv_preview_deduplicates_and_export_quotes_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let fixture = fixture();
    let input = decode(json!({
        "text": fixture["csv"]["text"], "mapping": fixture["csv"]["mapping"], "defaultCurrency": "USD"
    }));
    let preview = preview_import(&db, &input).unwrap();
    assert!(preview.mapped);
    assert_eq!(
        preview.rows.iter().map(|row| row.line).collect::<Vec<_>>(),
        [2, 4, 5, 6]
    );
    assert_eq!(
        serde_json::to_value(preview.counts).unwrap(),
        fixture["csv"]["counts"]
    );
    assert!(summary(&db, DAY, DAY).unwrap().totals.is_empty());
    let batch = csv::ImportRequest {
        id: new_id(),
        file_name: "sample.csv".into(),
        input,
    };
    let imported = import_csv(&mut db, batch.clone(), NOW).unwrap();
    assert!(imported.changed);
    let again = import_csv(&mut db, batch.clone(), NOW).unwrap();
    assert!(!again.changed);
    assert_eq!(again.imported_count, 2);
    let dedup = import_csv(
        &mut db,
        csv::ImportRequest {
            id: new_id(),
            ..batch
        },
        NOW,
    )
    .unwrap();
    assert_eq!(dedup.imported_count, 0);
    assert_eq!(dedup.duplicate_count, 3);
    let exported = export_csv(
        &db,
        &csv::ExportRequest {
            from: DAY.into(),
            to: DAY.into(),
        },
    )
    .unwrap();
    assert_eq!(exported.row_count, 2);
    assert!(exported
        .text
        .contains("\"Tea, hot\",\"A \"\"quote\"\"\nsecond line\""));
    assert!(exported.text.contains(",1500,JPY,expense,Metro,\r\n"));
    let roundtrip = preview_import(
        &db,
        &csv::CsvInput {
            text: exported.text,
            mapping: None,
            default_currency: "USD".into(),
            direction: csv::Direction::Expense,
        },
    )
    .unwrap();
    assert_eq!(roundtrip.counts.duplicate_count, 2);
    assert_eq!(roundtrip.counts.invalid_count, 0);

    add(&mut db, 600, "USD", "expense", "+Deposit");
    let safe = export_csv(
        &db,
        &csv::ExportRequest {
            from: DAY.into(),
            to: DAY.into(),
        },
    )
    .unwrap();
    assert!(safe.text.contains("\"'+Deposit\""));
}

#[test]
fn savings_events_and_search_are_private_and_finance_rows_survive_restore() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    settings::update(
        &mut db,
        settings::SettingsUpdate {
            theme: settings::Theme::System,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();
    add(&mut db, 739_812, "USD", "expense", "Spanish market");
    let matches = |query: &str| {
        search::search(
            &db,
            &search::SearchRequest {
                query: query.into(),
                limit: None,
            },
        )
        .unwrap()
    };
    assert!(matches("739812").is_empty());
    assert!(matches("private-notes").is_empty());
    let matches = matches("Spanish market");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].entity_type, "transaction");
    assert!(matches[0].snippet.is_none());

    let goal = save_goal(&mut db, decode(json!({
        "id": new_id(), "name": "Private savings destination", "currency": "USD", "targetMinor": 739812
    })), NOW).unwrap().goal;
    let request: savings::ContributionInput = decode(json!({
        "id": new_id(), "goalId": goal.id, "expectedRevision": goal.revision, "amountMinor": 739812,
        "localDate": DAY, "note": "Private contribution"
    }));
    let contribution = save_contribution(&mut db, request.clone(), false, NOW + 1).unwrap();
    assert!(contribution.activity_recorded);
    let repeat = save_contribution(&mut db, request, false, NOW + 1).unwrap();
    assert!(!repeat.changed);
    let events: (i64, String, String) = db.query_row(
        "SELECT count(*), metadata_json, entity_type FROM activity_events WHERE event_type = 'finance.savings_reached'",
        [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap();
    assert_eq!(events, (1, "{}".to_owned(), "savings_goal".to_owned()));

    let plan = save_plan(
        &mut db,
        decode(json!({
            "id": new_id(), "name": "Synthetic bicycle", "estimatedMinor": 1499, "currency": "USD",
            "targetMonth": "2027-02", "status": "planned"
        })),
        NOW,
    )
    .unwrap()
    .0;
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    archive_plan(
        &mut db,
        ArchiveChange {
            id: plan.id,
            expected_revision: 0,
            archived: true,
        },
        NOW + 2,
    )
    .unwrap();
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    let restored = overview(
        &db,
        &OverviewRequest {
            month: "2027-01".into(),
            today: DAY.into(),
        },
    )
    .unwrap();
    assert_eq!(restored.savings[0].saved_minor, 739812);
    assert_eq!(restored.savings[0].contributions.len(), 1);
    assert_eq!(restored.plans[0].archived_at, None);
    assert_eq!(restored.month_summary.totals[0].spending_minor, 739812);
}

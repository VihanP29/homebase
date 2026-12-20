//! Shopping workflows against isolated profiles and synthetic captures.

use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::{
    capture::{
        inbox::{self as captures, NewCapture, Source},
        test_support::{count, id, open, record_activity, NOW},
        Privacy,
    },
    recovery,
};

const DAY: i64 = 86_400_000;
const DATE: &str = "2027-01-15";

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn add(db: &mut Connection, name: &str, collection: Collection, now: i64) -> Item {
    create_item(
        db,
        req(json!({ "id": id(), "name": name, "collection": collection })),
        now,
    )
    .unwrap()
    .item
}

#[test]
fn creates_edits_moves_reorders_and_archives_with_validation() {
    let (_temp, _profile, mut db) = open();
    let request: NewItem = req(json!({
        "id": id(), "collection": "groceries", "name": " Paper filters ", "quantity": 2,
        "unit": "packs", "estimatedPriceMinor": 410, "currency": "JPY",
        "url": "https://products.example/filters", "category": "Kitchen", "priority": 3,
        "store": "Market", "notes": "Compatible with cone holder"
    }));
    let result = create_item(&mut db, request.clone(), NOW).unwrap();
    assert!(result.created);
    let item = result.item;
    assert_eq!(item.name, "Paper filters");
    assert_eq!(item.estimated_price_minor, Some(410));
    assert_eq!(item.currency.as_deref(), Some("JPY"));
    let retry = create_item(&mut db, request.clone(), NOW + 1).unwrap();
    assert!(!retry.created);
    assert_eq!(retry.item, item);
    assert_eq!(count(&db, "SELECT count(*) FROM shopping_items"), 1);

    let invalid = [
        (
            NewItem {
                name: " ".into(),
                ..request.clone()
            },
            "name",
        ),
        (
            NewItem {
                quantity: 0,
                ..request.clone()
            },
            "quantity",
        ),
        (
            NewItem {
                priority: Some(4),
                ..request.clone()
            },
            "priority",
        ),
        (
            NewItem {
                estimated_price_minor: Some(-10),
                ..request.clone()
            },
            "estimatedPriceMinor",
        ),
        (
            NewItem {
                currency: None,
                ..request.clone()
            },
            "currency",
        ),
        (
            NewItem {
                url: Some("file:///private.txt".into()),
                ..request.clone()
            },
            "url",
        ),
        (
            NewItem {
                url: Some("https://user:password@products.example/".into()),
                ..request
            },
            "url",
        ),
    ];
    for (request, field) in invalid {
        let error = create_item(&mut db, request, NOW).unwrap_err();
        assert_eq!(error.field, Some(field));
    }

    let edit: ItemEdit = req(
        json!({ "id": item.id, "expectedRevision": item.revision, "name": "Basket filters", "quantity": 4 }),
    );
    let (item, changed) = edit_item(&mut db, edit.clone(), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!((item.name.as_str(), item.quantity), ("Basket filters", 4));
    assert_eq!(
        edit_item(&mut db, edit, NOW + 2).unwrap_err().code,
        ErrorCode::Conflict
    );

    let first = add(&mut db, "Towels", Collection::Household, NOW);
    let item = move_item(
        &mut db,
        MoveChange {
            id: item.id,
            expected_revision: item.revision,
            collection: Collection::Household,
        },
        NOW + 2,
    )
    .unwrap()
    .0;
    assert_eq!(item.collection, Collection::Household);
    assert!(item.sort_order > first.sort_order);
    let reorder: ReorderRequest = req(json!({
        "collection": "household", "ids": [item.id, first.id],
        "expectedRevisions": { (&item.id): item.revision, (&first.id): first.revision }
    }));
    let (items, changed) = reorder_items(&mut db, reorder.clone(), NOW + 3).unwrap();
    assert!(changed);
    assert_eq!(items[0].id, item.id);
    assert_eq!(
        reorder_items(&mut db, reorder, NOW + 4).unwrap_err().code,
        ErrorCode::Conflict
    );

    let archived = archive_item(
        &mut db,
        ArchiveChange {
            id: item.id,
            expected_revision: items[0].revision,
            archived: true,
        },
        NOW + 4,
    )
    .unwrap()
    .0;
    assert_eq!(archived.archived_at, Some(NOW + 4));
    let view = overview(&db, NOW + 4).unwrap();
    assert_eq!(
        view.counts
            .iter()
            .find(|row| row.collection == Collection::Household)
            .unwrap()
            .needed,
        1
    );
    let restored = archive_item(
        &mut db,
        ArchiveChange {
            id: archived.id,
            expected_revision: archived.revision,
            archived: false,
        },
        NOW + 5,
    )
    .unwrap()
    .0;
    assert_eq!(restored.archived_at, None);
    assert_eq!(restored.name, "Basket filters");

    let middle = require_item(&db, &first.id).unwrap();
    let last = add(&mut db, "Brush", Collection::Household, NOW + 6);
    let request = req(json!({
        "collection": "household", "ids": [last.id, restored.id],
        "expectedRevisions": { (&restored.id): restored.revision, (&last.id): last.revision },
        "preserveUnlistedPositions": true
    }));
    let (reordered, _) = reorder_items(&mut db, request, NOW + 7).unwrap();
    assert_eq!(
        reordered
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        [last.id.as_str(), middle.id.as_str(), restored.id.as_str()]
    );
    assert_eq!(reordered[1].revision, middle.revision);
}

#[test]
fn purchase_and_confirm_once_keeps_history_and_omits_amounts_from_activity_and_search() {
    let (_temp, _profile, mut db) = open();
    record_activity(&mut db);
    let item = add(&mut db, "Desk plant", Collection::Groceries, NOW);
    let purchase_id = id();
    let request: PurchaseRequest = req(json!({
        "id": item.id, "expectedRevision": item.revision, "purchaseId": purchase_id,
        "purchasedDate": DATE, "actualPriceMinor": 1635, "currency": "JPY"
    }));
    let confirmation: ExpenseConfirmation = req(json!({
        "itemId": item.id, "expectedRevision": item.revision, "transactionId": id(),
        "amountMinor": 1635, "currency": "JPY"
    }));
    assert_eq!(
        confirm_expense(&mut db, confirmation.clone(), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let (purchased, changed) = mark_purchased(&mut db, request.clone(), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!(purchased.status, Status::Purchased);
    assert_eq!(
        purchased.purchase.as_ref().unwrap().actual_price_minor,
        Some(1635)
    );
    assert_eq!(purchased.expense_transaction_id, None);
    assert_eq!(count(&db, "SELECT count(*) FROM transactions"), 0);
    assert_eq!(
        mark_purchased(&mut db, request, NOW + 2).unwrap(),
        (purchased.clone(), false)
    );

    let confirmation = ExpenseConfirmation {
        expected_revision: purchased.revision,
        ..confirmation
    };
    let saved = confirm_expense(&mut db, confirmation.clone(), NOW + 3).unwrap();
    assert!(saved.created);
    assert_eq!(
        saved.item.expense_transaction_id.as_deref(),
        Some(saved.transaction_id.as_str())
    );
    let retry = confirm_expense(
        &mut db,
        ExpenseConfirmation {
            transaction_id: id(),
            ..confirmation
        },
        NOW + 4,
    )
    .unwrap();
    assert!(!retry.created);
    assert_eq!(retry.transaction_id, saved.transaction_id);
    let persisted: (i64, String, String, String) = db.query_row(
        "SELECT amount_minor, currency, local_date, source_id FROM transactions WHERE id = ?1 AND source = 'shopping'",
        [&saved.transaction_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).unwrap();
    assert_eq!(
        persisted,
        (1635, "JPY".into(), DATE.into(), item.id.clone())
    );
    assert_eq!(count(&db, "SELECT count(*) FROM transactions"), 1);

    let restock = set_status(
        &mut db,
        StatusChange {
            id: item.id.clone(),
            expected_revision: saved.item.revision,
            status: OpenStatus::Needed,
            undo_purchase: false,
        },
        NOW + 5,
    )
    .unwrap()
    .0;
    let next = mark_purchased(
        &mut db,
        PurchaseRequest {
            id: item.id.clone(),
            expected_revision: restock.revision,
            purchase_id: id(),
            purchased_date: "2027-01-16".into(),
            actual_price_minor: None,
            currency: None,
        },
        NOW - 10,
    )
    .unwrap()
    .0;
    assert_eq!(history(&db, 20).unwrap().len(), 2);
    let undone = set_status(
        &mut db,
        StatusChange {
            id: item.id.clone(),
            expected_revision: next.revision,
            status: OpenStatus::Needed,
            undo_purchase: true,
        },
        NOW + 7,
    )
    .unwrap()
    .0;
    let history = history(&db, 20).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, purchase_id);
    assert_eq!(
        history[0].expense_transaction_id,
        undone.expense_transaction_id
    );
    assert_eq!(count(&db, "SELECT count(*) FROM transactions"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM activity_events WHERE event_type = 'shopping.purchased' AND metadata_json = '{}'"), 2);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE metadata_json <> '{}'"
        ),
        0
    );
    assert_eq!(count(&db, "SELECT count(*) FROM search_documents WHERE entity_type IN ('transaction', 'shopping_item') AND (title LIKE '%1635%' OR body LIKE '%1635%')"), 0);
}

fn capture(db: &mut Connection, privacy: Privacy) -> captures::InboxItem {
    captures::capture(
        db,
        NewCapture {
            id: id(),
            text: Some("Coffee filters\nSize 02".into()),
            url: Some("https://products.example/filters".into()),
            attachment_id: None,
            source: Source::Inbox,
            privacy,
            tags: vec![],
            convert: None,
        },
        NOW,
    )
    .unwrap()
    .item
}

#[test]
fn inbox_conversion_is_revision_checked_private_and_idempotent() {
    let (_temp, _profile, mut db) = open();
    let standard = capture(&mut db, Privacy::Standard);
    let request = InboxToShopping {
        item_id: standard.id.clone(),
        expected_revision: standard.revision,
        operation_id: id(),
        shopping_item_id: id(),
        collection: Collection::Groceries,
        name: None,
    };
    let stale = InboxToShopping {
        expected_revision: standard.revision + 1,
        ..request.clone()
    };
    assert_eq!(
        convert_inbox_item(&mut db, stale, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    let result = convert_inbox_item(&mut db, request.clone(), NOW).unwrap();
    assert!(result.created);
    let item = result.item.unwrap();
    assert_eq!(
        (item.name.as_str(), item.notes.as_str()),
        ("Coffee filters", "Size 02")
    );
    assert_eq!(item.inbox_item_id.as_deref(), Some(standard.id.as_str()));
    assert_eq!(
        captures::require(&db, &standard.id).unwrap().state,
        captures::State::Converted
    );
    assert_eq!(
        for_inbox_item(&db, &standard.id).unwrap().as_deref(),
        Some(item.id.as_str())
    );
    let retry = convert_inbox_item(&mut db, request.clone(), NOW + 1).unwrap();
    assert!(!retry.created);
    assert_eq!(retry.item, Some(item));
    let duplicate = InboxToShopping {
        operation_id: id(),
        shopping_item_id: id(),
        ..request
    };
    assert_eq!(
        convert_inbox_item(&mut db, duplicate, NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );

    let private = capture(&mut db, Privacy::Private);
    let request = InboxToShopping {
        item_id: private.id,
        expected_revision: private.revision,
        operation_id: id(),
        shopping_item_id: id(),
        collection: Collection::Wishlist,
        name: None,
    };
    assert_eq!(
        convert_inbox_item(&mut db, request.clone(), NOW)
            .unwrap_err()
            .field,
        Some("name")
    );
    let item = convert_inbox_item(
        &mut db,
        InboxToShopping {
            name: Some("Paper set".into()),
            ..request
        },
        NOW,
    )
    .unwrap()
    .item
    .unwrap();
    assert_eq!(item.name, "Paper set");
    assert!(item.notes.is_empty());
    assert!(item.url.is_none());
    assert_eq!(
        count(&db, "SELECT count(*) FROM shopping_inbox_conversions"),
        2
    );
}

#[test]
fn wishlist_rediscovery_obeys_age_snooze_keep_dismiss_and_reset() {
    let (_temp, _profile, mut db) = open();
    let item = add(&mut db, "Desk lamp", Collection::Wishlist, NOW - 40 * DAY);
    let future = add(&mut db, "Trail bag", Collection::Future, NOW - 35 * DAY);
    add(&mut db, "New idea", Collection::Wishlist, NOW - DAY);
    add(&mut db, "Oats", Collection::Groceries, NOW - 50 * DAY);
    let view = rediscovery(&db, NOW).unwrap();
    assert_eq!(
        view.iter()
            .map(|row| row.item_id.as_str())
            .collect::<Vec<_>>(),
        [item.id.as_str(), future.id.as_str()]
    );
    assert_eq!(view[0].saved_days_ago, 40);
    let change = |item: &Item, action, days| RediscoveryChange {
        item_id: item.id.clone(),
        expected_revision: item.revision,
        action,
        days,
    };
    assert_eq!(
        set_rediscovery(
            &mut db,
            change(&item, RediscoveryAction::Snooze, Some(0)),
            NOW
        )
        .unwrap_err()
        .field,
        Some("days")
    );
    let snoozed = set_rediscovery(
        &mut db,
        change(&item, RediscoveryAction::Snooze, Some(7)),
        NOW,
    )
    .unwrap()
    .0;
    assert_eq!(
        set_rediscovery(
            &mut db,
            change(&item, RediscoveryAction::Dismiss, None),
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let kept = set_rediscovery(&mut db, change(&future, RediscoveryAction::Keep, None), NOW)
        .unwrap()
        .0;
    assert!(rediscovery(&db, NOW + 6 * DAY).unwrap().is_empty());
    let seven = rediscovery(&db, NOW + 7 * DAY).unwrap();
    assert_eq!(seven.len(), 1);
    assert_eq!(seven[0].item_id, snoozed.id);
    let dismissed = set_rediscovery(
        &mut db,
        change(&snoozed, RediscoveryAction::Dismiss, None),
        NOW + 7 * DAY,
    )
    .unwrap()
    .0;
    let later = rediscovery(&db, NOW + 30 * DAY).unwrap();
    assert!(later.iter().any(|row| row.item_id == kept.id));
    assert!(!later.iter().any(|row| row.item_id == dismissed.id));
    set_rediscovery(
        &mut db,
        change(&dismissed, RediscoveryAction::Reset, None),
        NOW + 31 * DAY,
    )
    .unwrap();
    assert!(rediscovery(&db, NOW + 31 * DAY)
        .unwrap()
        .iter()
        .any(|row| row.item_id == dismissed.id));
}

#[test]
fn backup_restore_preserves_purchase_expense_conversion_and_rediscovery_state() {
    let (_temp, profile, mut db) = open();
    let capture = capture(&mut db, Privacy::Standard);
    let item = convert_inbox_item(
        &mut db,
        InboxToShopping {
            item_id: capture.id,
            expected_revision: capture.revision,
            operation_id: id(),
            shopping_item_id: id(),
            collection: Collection::Groceries,
            name: None,
        },
        NOW,
    )
    .unwrap()
    .item
    .unwrap();
    let purchase = mark_purchased(&mut db, req(json!({
        "id": item.id, "expectedRevision": item.revision, "purchaseId": id(), "purchasedDate": DATE
    })), NOW + 1).unwrap().0;
    confirm_expense(
        &mut db,
        req(json!({
            "itemId": purchase.id, "expectedRevision": purchase.revision, "transactionId": id(),
            "amountMinor": 499, "currency": "USD"
        })),
        NOW + 2,
    )
    .unwrap();
    let item = add(&mut db, "Novel", Collection::Wishlist, NOW - 45 * DAY);
    set_rediscovery(
        &mut db,
        RediscoveryChange {
            item_id: item.id.clone(),
            expected_revision: item.revision,
            action: RediscoveryAction::Dismiss,
            days: None,
        },
        NOW + 3,
    )
    .unwrap();
    let before = overview(&db, NOW + 4).unwrap();
    let backup = recovery::create_backup(&db, profile.root()).unwrap();
    db.execute_batch("DELETE FROM shopping_inbox_conversions; DELETE FROM shopping_items; DELETE FROM transactions;").unwrap();
    assert!(overview(&db, NOW + 4).unwrap().items.is_empty());
    recovery::restore_backup(&profile, db, &backup.id).unwrap();
    let db = profile.open().unwrap();
    validate_schema(&db).unwrap();
    assert_eq!(overview(&db, NOW + 4).unwrap(), before);
    assert_eq!(
        count(&db, "SELECT count(*) FROM shopping_inbox_conversions"),
        1
    );
    assert_eq!(count(&db, "SELECT count(*) FROM shopping_rediscovery"), 1);
    assert_eq!(count(&db, "SELECT count(*) FROM transactions"), 1);
}

#[test]
fn shared_overview_fixture_matches_native_serialization() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/shopping.json")).unwrap();
    let (_temp, _profile, mut db) = open();
    let ids = &fixture["ids"];
    let item = create_item(&mut db, req(json!({
        "id": ids["item"], "collection": "groceries", "name": "Coffee filters", "quantity": 2,
        "unit": "packs", "estimatedPriceMinor": 450, "currency": "JPY", "store": "Market",
        "url": "https://products.example/filters", "category": "Pantry", "priority": 2, "notes": "Size 02"
    })), NOW).unwrap().item;
    let purchase = mark_purchased(
        &mut db,
        req(json!({
            "id": item.id, "expectedRevision": item.revision, "purchaseId": ids["purchase"],
            "purchasedDate": DATE, "actualPriceMinor": 405, "currency": "JPY"
        })),
        NOW + 1,
    )
    .unwrap()
    .0;
    confirm_expense(&mut db, req(json!({
        "itemId": item.id, "expectedRevision": purchase.revision, "transactionId": ids["expense"],
        "amountMinor": 405, "currency": "JPY"
    })), NOW + 2).unwrap();
    create_item(
        &mut db,
        req(json!({
            "id": ids["wishlist"], "collection": "wishlist", "name": "Desk lamp"
        })),
        NOW - 40 * DAY,
    )
    .unwrap();
    db.execute("INSERT INTO finance_categories (id, kind, name, created_at, updated_at) VALUES (?1, 'expense', 'Groceries', ?2, ?2)",
        params![ids["category"].as_str().unwrap(), NOW]).unwrap();
    let actual = serde_json::to_value(overview(&db, NOW + 3).unwrap()).unwrap();
    assert_eq!(actual, fixture["overview"]);
}

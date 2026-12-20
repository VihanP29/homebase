//! Main-window Finance commands. Mutations emit invalidations after commit.

use homebase::{
    finance::{
        self, bills, csv, savings, write, ArchiveChange, Bill, Budget, Category,
        ContributionResult, FinanceSettings, ItemId, Overview, OverviewRequest, PurchasePlan,
        RevisionedId, SavingsGoal, Transaction,
    },
    AppError, ErrorCode, Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};

pub fn setup(_app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

fn changed(window: &WebviewWindow, search: bool) {
    emit_changed(window, "finance");
    if search {
        emit_changed(window, "search");
    }
}

#[tauri::command]
pub async fn finance_overview(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Overview> {
    authorize(window.label(), MAIN)?;
    let request: OverviewRequest = decode(request)?;
    let (overview, seeded) = db
        .call(move |connection| {
            let seeded = finance::ensure_default_categories(connection, now_ms())?;
            Ok((finance::overview(connection, &request)?, seeded))
        })
        .await?;
    if seeded {
        changed(&window, false);
    }
    Ok(overview)
}

#[tauri::command]
pub async fn finance_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<FinanceSettings> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| finance::read_settings(connection))
        .await
}

#[tauri::command]
pub async fn finance_get_transaction(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Transaction> {
    authorize(window.label(), MAIN)?;
    let request: ItemId = decode(request)?;
    db.call(move |connection| {
        finance::get_transaction(connection, &request.id)?.ok_or(AppError::new(ErrorCode::NotFound))
    })
    .await
}

macro_rules! mutation {
    ($name:ident, $input:ty, $output:ty, $handler:expr, $search:literal) => {
        #[tauri::command]
        pub async fn $name(
            window: WebviewWindow,
            db: tauri::State<'_, DatabaseWorker>,
            request: serde_json::Value,
        ) -> Result<$output> {
            authorize(window.label(), MAIN)?;
            let request: $input = decode(request)?;
            let (value, updated) = db
                .call(move |connection| ($handler)(connection, request, now_ms()))
                .await?;
            if updated {
                changed(&window, $search);
            }
            Ok(value)
        }
    };
}

mutation!(
    finance_update_settings,
    write::SettingsUpdate,
    FinanceSettings,
    finance::update_settings,
    false
);
mutation!(
    finance_create_category,
    write::NewCategory,
    Category,
    finance::create_category,
    false
);
mutation!(
    finance_edit_category,
    write::CategoryEdit,
    Category,
    finance::edit_category,
    false
);
mutation!(
    finance_archive_category,
    ArchiveChange,
    Category,
    finance::archive_category,
    false
);
mutation!(
    finance_edit_transaction,
    write::TransactionEdit,
    Transaction,
    finance::edit_transaction,
    true
);
mutation!(
    finance_archive_transaction,
    ArchiveChange,
    Transaction,
    finance::archive_transaction,
    true
);
mutation!(
    finance_create_budget,
    write::NewBudget,
    Budget,
    finance::create_budget,
    false
);
mutation!(
    finance_edit_budget,
    write::BudgetEdit,
    Budget,
    finance::edit_budget,
    false
);
mutation!(
    finance_delete_budget,
    RevisionedId,
    (),
    |conn, request, _| finance::delete_budget(conn, request),
    false
);
mutation!(
    finance_copy_budgets,
    write::BudgetCopy,
    finance::CopyResult,
    finance::copy_budgets,
    false
);
mutation!(
    finance_create_bill,
    bills::NewBill,
    Bill,
    finance::create_bill,
    true
);
mutation!(
    finance_edit_bill,
    bills::BillEdit,
    Bill,
    finance::edit_bill,
    true
);
mutation!(
    finance_archive_bill,
    ArchiveChange,
    Bill,
    finance::archive_bill,
    true
);
mutation!(
    finance_archive_goal,
    ArchiveChange,
    SavingsGoal,
    finance::archive_savings_goal,
    false
);
mutation!(
    finance_save_plan,
    savings::PlanInput,
    PurchasePlan,
    finance::save_plan,
    false
);
mutation!(
    finance_archive_plan,
    ArchiveChange,
    PurchasePlan,
    finance::archive_plan,
    false
);

#[tauri::command]
pub async fn finance_create_transaction(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<finance::CreateTransactionResult> {
    authorize(window.label(), MAIN)?;
    let request = decode(request)?;
    let result = db
        .call(move |connection| finance::create_transaction(connection, request, now_ms()))
        .await?;
    if result.created {
        changed(&window, true);
    }
    Ok(result)
}

#[tauri::command]
pub async fn finance_mark_paid(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<finance::PaidResult> {
    authorize(window.label(), MAIN)?;
    let request = decode(request)?;
    let result = db
        .call(move |connection| finance::mark_bill_paid(connection, request, now_ms()))
        .await?;
    if result.created {
        changed(&window, true);
    }
    Ok(result)
}

macro_rules! savings_mutation {
    ($name:ident, $input:ty, $handler:expr) => {
        #[tauri::command]
        pub async fn $name(
            window: WebviewWindow,
            db: tauri::State<'_, DatabaseWorker>,
            request: serde_json::Value,
        ) -> Result<ContributionResult> {
            authorize(window.label(), MAIN)?;
            let request: $input = decode(request)?;
            let result = db
                .call(move |connection| ($handler)(connection, request, now_ms()))
                .await?;
            if result.changed {
                changed(&window, false);
            }
            if result.activity_recorded {
                emit_changed(&window, "timeline");
            }
            Ok(result)
        }
    };
}

savings_mutation!(finance_save_goal, savings::GoalInput, finance::save_goal);
savings_mutation!(
    finance_add_contribution,
    savings::ContributionInput,
    |conn, request, now| finance::save_contribution(conn, request, false, now)
);
savings_mutation!(
    finance_edit_contribution,
    savings::ContributionInput,
    |conn, request, now| finance::save_contribution(conn, request, true, now)
);
savings_mutation!(
    finance_delete_contribution,
    savings::RemoveContribution,
    finance::delete_contribution
);

#[tauri::command]
pub async fn finance_preview_import(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<csv::ImportPreview> {
    authorize(window.label(), MAIN)?;
    let request = decode(request)?;
    db.call(move |connection| finance::preview_import(connection, &request))
        .await
}

#[tauri::command]
pub async fn finance_import_csv(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<csv::ImportResult> {
    authorize(window.label(), MAIN)?;
    let request = decode(request)?;
    let result = db
        .call(move |connection| finance::import_csv(connection, request, now_ms()))
        .await?;
    if result.changed {
        changed(&window, true);
    }
    Ok(result)
}

#[tauri::command]
pub async fn finance_export_csv(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<csv::ExportResult> {
    authorize(window.label(), MAIN)?;
    let request = decode(request)?;
    db.call(move |connection| finance::export_csv(connection, &request))
        .await
}

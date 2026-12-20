use std::collections::BTreeMap;

use rusqlite::{params, Connection};
use serde::{Serialize, Serializer};

use super::{month_range, read, Bill, BillKind, Kind};
use crate::{time, AppError, Result};

/// JSON numbers lose precision above JavaScript's safe integer limit.
pub(super) fn minor_string<S: Serializer>(
    value: &i128,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrencySummary {
    pub currency: String,
    #[serde(serialize_with = "minor_string")]
    pub spending_minor: i128,
    #[serde(serialize_with = "minor_string")]
    pub income_minor: i128,
    #[serde(serialize_with = "minor_string")]
    pub net_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySpending {
    pub currency: String,
    pub category_id: Option<String>,
    #[serde(serialize_with = "minor_string")]
    pub amount_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetBalance {
    pub budget_id: String,
    pub month: String,
    pub currency: String,
    pub category_id: Option<String>,
    pub amount_minor: i64,
    #[serde(serialize_with = "minor_string")]
    pub spent_minor: i128,
    #[serde(serialize_with = "minor_string")]
    pub remaining_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailySpending {
    pub date: String,
    pub currency: String,
    #[serde(serialize_with = "minor_string")]
    pub amount_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub from: String,
    pub to: String,
    pub totals: Vec<CurrencySummary>,
    pub categories: Vec<CategorySpending>,
    pub daily_spending: Vec<DailySpending>,
    /// Monthly budget balances for each month intersecting the date range.
    pub budgets: Vec<BudgetBalance>,
}

struct Totals {
    currencies: Vec<CurrencySummary>,
    categories: Vec<CategorySpending>,
    daily_spending: Vec<DailySpending>,
}

fn totals(connection: &Connection, from: &str, to: &str) -> Result<Totals> {
    let mut statement = connection.prepare(
        "SELECT currency, kind, category_id, amount_minor, local_date FROM transactions
         WHERE archived_at IS NULL AND local_date BETWEEN ?1 AND ?2",
    )?;
    let mut rows = statement.query(params![from, to])?;
    let mut totals = BTreeMap::new();
    let mut spending = BTreeMap::new();
    let mut days = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let currency: String = row.get(0)?;
        let kind = Kind::parse(&row.get::<_, String>(1)?)?;
        let category: Option<String> = row.get(2)?;
        let minor = i128::from(row.get::<_, i64>(3)?);
        let total = totals
            .entry(currency.clone())
            .or_insert_with(|| CurrencySummary {
                currency: currency.clone(),
                ..Default::default()
            });
        match kind {
            Kind::Expense => {
                total.spending_minor += minor;
                total.net_minor -= minor;
                let date: String = row.get(4)?;
                *days.entry((date, currency.clone())).or_default() += minor;
                *spending.entry((currency, category)).or_default() += minor;
            }
            Kind::Income => {
                total.income_minor += minor;
                total.net_minor += minor;
            }
        }
    }
    Ok(Totals {
        currencies: totals.into_values().collect(),
        categories: spending
            .into_iter()
            .map(|((currency, category_id), amount_minor)| CategorySpending {
                currency,
                category_id,
                amount_minor,
            })
            .collect(),
        daily_spending: days
            .into_iter()
            .map(|((date, currency), amount_minor)| DailySpending {
                date,
                currency,
                amount_minor,
            })
            .collect(),
    })
}

pub fn summary(connection: &Connection, from: &str, to: &str) -> Result<Summary> {
    time::date(from, "from")?;
    time::date(to, "to")?;
    if to < from {
        return Err(AppError::validation("to"));
    }
    let amounts = totals(connection, from, to)?;
    let mut statement = connection.prepare(
        "SELECT DISTINCT month FROM budgets WHERE month BETWEEN ?1 AND ?2 ORDER BY month",
    )?;
    let months =
        statement.query_map(params![&from[..7], &to[..7]], |row| row.get::<_, String>(0))?;
    let mut budgets = Vec::new();
    for month in months {
        let month = month?;
        let (start, end) = month_range(&month, "month")?;
        let other;
        let monthly = if start == from && end == to {
            &amounts
        } else {
            other = totals(connection, &start, &end)?;
            &other
        };
        for budget in read::budgets(connection, &month)? {
            let spent_minor = match &budget.category_id {
                Some(id) => monthly
                    .categories
                    .iter()
                    .find(|row| {
                        row.currency == budget.currency && row.category_id.as_ref() == Some(id)
                    })
                    .map_or(0, |row| row.amount_minor),
                None => monthly
                    .currencies
                    .iter()
                    .find(|row| row.currency == budget.currency)
                    .map_or(0, |row| row.spending_minor),
            };
            budgets.push(BudgetBalance {
                budget_id: budget.id,
                month: month.clone(),
                currency: budget.currency,
                category_id: budget.category_id,
                amount_minor: budget.amount_minor,
                spent_minor,
                remaining_minor: i128::from(budget.amount_minor) - spent_minor,
            });
        }
    }
    Ok(Summary {
        from: from.into(),
        to: to.into(),
        totals: amounts.currencies,
        categories: amounts.categories,
        daily_spending: amounts.daily_spending,
        budgets,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionTotal {
    pub currency: String,
    pub count: usize,
    #[serde(serialize_with = "minor_string")]
    pub monthly_minor: i128,
    #[serde(serialize_with = "minor_string")]
    pub yearly_minor: i128,
}

pub(super) fn subscriptions(bills: &[Bill]) -> Vec<SubscriptionTotal> {
    let mut totals = BTreeMap::new();
    for bill in bills.iter().filter(|item| {
        item.active && item.archived_at.is_none() && item.kind == BillKind::Subscription
    }) {
        let yearly_multiplier = match bill.cadence {
            super::Cadence::Weekly => 52,
            super::Cadence::Monthly => 12,
            super::Cadence::Quarterly => 4,
            super::Cadence::Yearly => 1,
        };
        let row = totals
            .entry(bill.currency.clone())
            .or_insert_with(|| SubscriptionTotal {
                currency: bill.currency.clone(),
                ..Default::default()
            });
        row.count += 1;
        row.yearly_minor += i128::from(bill.amount_minor) * yearly_multiplier;
    }
    totals
        .into_values()
        .map(|mut total| {
            total.monthly_minor = (total.yearly_minor + 6) / 12;
            total
        })
        .collect()
}

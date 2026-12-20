//! Shared money rules for M6 (lead-owned, ADR-055).
//!
//! Amounts are integers in the currency's minor unit: cents for USD, whole
//! yen for JPY. Nothing here uses floating point. Finance (Agent S) and
//! shopping (Agent T) both create transactions through [`insert_transaction`],
//! so a shopping purchase or a paid bill makes at most one transaction even
//! when the confirmation is retried.

use rusqlite::{params, OptionalExtension, Transaction};

use crate::{AppError, Result};

/// The largest amount stored (matches the 027 CHECK constraints).
pub const MAX_MINOR: i64 = 1_000_000_000_000_000;

/// Currencies whose minor unit is not 1/100. Every other valid ISO code uses 2.
const EXPONENTS: &[(&str, u32)] = &[
    ("BHD", 3),
    ("CLP", 0),
    ("ISK", 0),
    ("JOD", 3),
    ("JPY", 0),
    ("KRW", 0),
    ("KWD", 3),
    ("OMR", 3),
    ("TND", 3),
    ("UGX", 0),
    ("VND", 0),
];

/// Checks a three-letter upper-case code (the field name is reported on error).
pub fn currency(code: &str, field: &'static str) -> Result<String> {
    if code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase()) {
        Ok(code.to_owned())
    } else {
        Err(AppError::validation(field))
    }
}

/// Digits after the decimal point for this currency.
pub fn exponent(code: &str) -> u32 {
    EXPONENTS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(2, |(_, e)| *e)
}

/// Parses a typed amount such as "12", "12.5", "1,234.56" or "-3.10" into
/// minor units. Refuses more decimals than the currency has, and anything
/// that is not a plain number.
pub fn parse(text: &str, code: &str, field: &'static str) -> Result<i64> {
    let exp = exponent(code);
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|c| *c != ',' && *c != '_')
        .collect();
    let (negative, digits) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, cleaned.as_str()),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() && fraction.is_empty()
        || !plain(whole)
        || !plain(fraction)
        || fraction.len() > exp as usize
        || whole.len() > 16
    {
        return Err(AppError::validation(field));
    }
    let scale = 10_i64.pow(exp);
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| AppError::validation(field))?
    };
    let padded = format!("{fraction:0<width$}", width = exp as usize);
    let fraction: i64 = if padded.is_empty() {
        0
    } else {
        padded.parse().map_err(|_| AppError::validation(field))?
    };
    let minor = whole
        .checked_mul(scale)
        .and_then(|w| w.checked_add(fraction))
        .filter(|m| *m <= MAX_MINOR)
        .ok_or_else(|| AppError::validation(field))?;
    Ok(if negative { -minor } else { minor })
}

/// Plain decimal text for an amount, e.g. 123456 USD → "1234.56". Display
/// formatting (symbols, grouping) is the UI's job.
pub fn to_decimal(minor: i64, code: &str) -> String {
    let exp = exponent(code);
    if exp == 0 {
        return minor.to_string();
    }
    let scale = 10_i64.pow(exp) as u64;
    let sign = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    format!(
        "{sign}{}.{:0width$}",
        abs / scale,
        abs % scale,
        width = exp as usize
    )
}

/// Where a transaction came from (the 027 `source` column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Manual,
    Csv,
    /// A confirmed shopping purchase: `source_id` is the shopping item.
    Shopping,
    /// A paid bill or subscription: `source_id` is a per-payment key.
    Bill,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Manual => "manual",
            Source::Csv => "csv",
            Source::Shopping => "shopping",
            Source::Bill => "bill",
        }
    }
}

/// One expense or income row, already validated by the caller's module.
#[derive(Debug, Clone)]
pub struct NewTransaction<'a> {
    pub id: &'a str,
    pub income: bool,
    pub amount_minor: i64,
    pub currency: &'a str,
    pub local_date: &'a str,
    pub category_id: Option<&'a str>,
    pub description: &'a str,
    pub notes: &'a str,
    pub source: Source,
    pub source_id: Option<&'a str>,
    pub import_fingerprint: Option<&'a str>,
}

/// Inserts a transaction inside the caller's transaction and returns its id
/// and whether it was created. Retries are safe: the same `id`, or for a
/// shopping purchase the same item, returns the existing row unchanged.
pub fn insert_transaction(
    transaction: &Transaction,
    new: &NewTransaction,
    now_ms: i64,
) -> Result<(String, bool)> {
    if new.amount_minor <= 0 || new.amount_minor > MAX_MINOR {
        return Err(AppError::validation("amount"));
    }
    currency(new.currency, "currency")?;
    let existing: Option<String> = transaction
        .query_row(
            "SELECT id FROM transactions WHERE id = ?1",
            [new.id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok((id, false));
    }
    if new.source == Source::Shopping {
        let earlier: Option<String> = transaction
            .query_row(
                "SELECT id FROM transactions WHERE source = 'shopping' AND source_id = ?1",
                [new.source_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = earlier {
            return Ok((id, false));
        }
    }
    transaction.execute(
        "INSERT INTO transactions (id, kind, amount_minor, currency, local_date, category_id,
             description, notes, source, source_id, import_fingerprint, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        params![
            new.id,
            if new.income { "income" } else { "expense" },
            new.amount_minor,
            new.currency,
            new.local_date,
            new.category_id,
            new.description,
            new.notes,
            new.source.as_str(),
            new.source_id,
            new.import_fingerprint,
            now_ms
        ],
    )?;
    Ok((new.id.to_owned(), true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_in_minor_units() {
        assert_eq!(parse("12", "USD", "a").unwrap(), 1200);
        assert_eq!(parse("12.5", "USD", "a").unwrap(), 1250);
        assert_eq!(parse("1,234.56", "USD", "a").unwrap(), 123_456);
        assert_eq!(parse(".99", "EUR", "a").unwrap(), 99);
        assert_eq!(parse("-3.10", "USD", "a").unwrap(), -310);
        assert_eq!(parse("1500", "JPY", "a").unwrap(), 1500);
        assert_eq!(parse("1.234", "KWD", "a").unwrap(), 1234);
        // 0.1 + 0.2 never drifts: it is 10 + 20 cents.
        assert_eq!(
            parse("0.1", "USD", "a").unwrap() + parse("0.2", "USD", "a").unwrap(),
            30
        );
        for bad in ["", ".", "1.234", "12a", "1e3", "--1", "1.5.0"] {
            assert_eq!(
                parse(bad, "USD", "amount").unwrap_err().field,
                Some("amount"),
                "{bad}"
            );
        }
        assert!(parse("1.5", "JPY", "a").is_err());
        assert!(parse("99999999999999999", "USD", "a").is_err());
        assert_eq!(to_decimal(123_456, "USD"), "1234.56");
        assert_eq!(to_decimal(5, "USD"), "0.05");
        assert_eq!(to_decimal(-310, "USD"), "-3.10");
        assert_eq!(to_decimal(1500, "JPY"), "1500");
        assert!(currency("usd", "c").is_err() && currency("US", "c").is_err());
        assert_eq!(currency("GBP", "c").unwrap(), "GBP");
    }

    fn purchase<'a>(id: &'a str, item: &'a str) -> NewTransaction<'a> {
        NewTransaction {
            id,
            income: false,
            amount_minor: 1299,
            currency: "USD",
            local_date: "2027-01-15",
            category_id: None,
            description: "Oat milk",
            notes: "",
            source: Source::Shopping,
            source_id: Some(item),
            import_fingerprint: None,
        }
    }

    #[test]
    fn a_shopping_purchase_makes_one_transaction_even_when_retried() {
        let temp = tempfile::tempdir().unwrap();
        let profile = crate::db::Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        let item = uuid::Uuid::new_v4().to_string();
        let first = uuid::Uuid::new_v4().to_string();
        let retry = uuid::Uuid::new_v4().to_string();
        let tx = db.transaction().unwrap();
        assert_eq!(
            insert_transaction(&tx, &purchase(&first, &item), 1).unwrap(),
            (first.clone(), true)
        );
        assert_eq!(
            insert_transaction(&tx, &purchase(&first, &item), 2).unwrap(),
            (first.clone(), false)
        );
        // A second confirmation with a new id still finds the first expense.
        assert_eq!(
            insert_transaction(&tx, &purchase(&retry, &item), 3).unwrap(),
            (first.clone(), false)
        );
        let total: i64 = tx
            .query_row("SELECT count(*) FROM transactions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 1);
        let mut zero = purchase(&retry, &item);
        zero.amount_minor = 0;
        assert_eq!(
            insert_transaction(&tx, &zero, 4).unwrap_err().field,
            Some("amount")
        );
    }
}

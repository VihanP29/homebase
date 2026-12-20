use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{line, local_date, long_text, new_id, Kind, MAX_DESCRIPTION_CHARS, MAX_NOTES_CHARS};
use crate::{
    money::{self, NewTransaction, Source},
    tasks::uuid,
    AppError, Result,
};

const MAX_BYTES: usize = 5_000_000;
const MAX_ROWS: usize = 20_000;
const MAX_COLUMNS: usize = 100;
const SAMPLE_ROWS: usize = 25;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mapping {
    pub date: Option<usize>,
    pub amount: Option<usize>,
    pub description: Option<usize>,
    pub currency: Option<usize>,
    pub kind: Option<usize>,
    pub notes: Option<usize>,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Expense,
    Income,
    Signed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CsvInput {
    pub text: String,
    pub mapping: Option<Mapping>,
    pub default_currency: String,
    #[serde(default)]
    pub direction: Direction,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportRequest {
    pub id: String,
    #[serde(default)]
    pub file_name: String,
    pub input: CsvInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub row_count: i64,
    pub imported_count: i64,
    pub duplicate_count: i64,
    pub invalid_count: i64,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    pub line: usize,
    pub values: Vec<String>,
    pub status: &'static str,
    pub field: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub headers: Vec<String>,
    pub mapping: Mapping,
    pub mapped: bool,
    pub rows: Vec<PreviewRow>,
    pub counts: ImportResult,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportRequest {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub text: String,
    pub row_count: i64,
}

#[derive(Debug)]
struct Record {
    values: Vec<String>,
    line: usize,
}

#[derive(PartialEq, Eq)]
enum FieldState {
    Start,
    Plain,
    Quoted,
    Closed,
}

/// Comma-delimited CSV with quotes, escaped quotes, embedded newlines,
/// CRLF/LF and an optional UTF-8 BOM. Report the first line of a record.
fn records(text: &str) -> Result<Vec<Record>> {
    let error = || AppError::validation("text");
    if text.len() > MAX_BYTES || text.contains('\0') {
        return Err(error());
    }
    let mut records = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut state = FieldState::Start;
    let mut line = 1;
    let mut start_line = 1;
    while let Some(ch) = chars.next() {
        match (ch, &state) {
            ('"', FieldState::Start) => state = FieldState::Quoted,
            ('"', FieldState::Quoted) => state = FieldState::Closed,
            ('"', FieldState::Closed) => {
                field.push('"');
                state = FieldState::Quoted;
            }
            (_, FieldState::Quoted) => {
                if ch == '\n' {
                    line += 1;
                }
                field.push(ch);
            }
            (',' | '\n' | '\r', _) => {
                row.push(std::mem::take(&mut field));
                if row.len() > MAX_COLUMNS {
                    return Err(error());
                }
                state = FieldState::Start;
                if ch != ',' {
                    if ch == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    if row.iter().any(|value| !value.trim().is_empty()) {
                        records.push(Record {
                            values: std::mem::take(&mut row),
                            line: start_line,
                        });
                        if records.len() > MAX_ROWS + 1 {
                            return Err(error());
                        }
                    }
                    row.clear();
                    line += 1;
                    start_line = line;
                }
            }
            ('"', _) | (_, FieldState::Closed) => return Err(error()),
            _ => {
                field.push(ch);
                state = FieldState::Plain;
            }
        }
    }
    if state == FieldState::Quoted {
        return Err(error());
    }
    if !row.is_empty() || !field.trim().is_empty() {
        row.push(field);
        if row.len() > MAX_COLUMNS || records.len() > MAX_ROWS {
            return Err(error());
        }
        records.push(Record {
            values: row,
            line: start_line,
        });
    }
    Ok(records)
}

fn guess(headers: &[String]) -> Mapping {
    let lower: Vec<_> = headers
        .iter()
        .map(|label| label.trim().to_ascii_lowercase())
        .collect();
    let column = |choices: &[&str]| {
        choices
            .iter()
            .find_map(|label| lower.iter().position(|header| header == label))
    };
    Mapping {
        date: column(&["date", "local_date", "transaction date"]),
        amount: column(&["amount", "value"]),
        description: column(&["description", "name", "memo", "payee"]),
        currency: column(&["currency", "currency code"]),
        kind: column(&["kind", "type", "direction"]),
        notes: column(&["notes", "note"]),
    }
}

fn checked_mapping(mapping: &Mapping, columns: usize) -> Result<bool> {
    let mut claimed = HashSet::new();
    for (field, column) in [
        ("date", mapping.date),
        ("amount", mapping.amount),
        ("description", mapping.description),
        ("currency", mapping.currency),
        ("kind", mapping.kind),
        ("notes", mapping.notes),
    ] {
        if let Some(index) = column {
            if index >= columns || !claimed.insert(index) {
                return Err(AppError::validation(field));
            }
        }
    }
    Ok(mapping.date.is_some() && mapping.amount.is_some())
}

#[derive(Debug)]
struct Entry {
    date: String,
    description: String,
    notes: String,
    currency: String,
    kind: Kind,
    minor: i64,
}

fn entry(row: &[String], mapping: &Mapping, input: &CsvInput) -> Result<Entry> {
    let get = |column: Option<usize>| {
        column
            .and_then(|index| row.get(index))
            .map_or("", String::as_str)
    };
    let date = local_date(get(mapping.date).trim(), "date")?;
    let description = line(
        get(mapping.description),
        MAX_DESCRIPTION_CHARS,
        "description",
    )?;
    let notes = long_text(get(mapping.notes), MAX_NOTES_CHARS, "notes")?;
    let code = get(mapping.currency).trim().to_ascii_uppercase();
    let currency = money::currency(
        if code.is_empty() {
            &input.default_currency
        } else {
            &code
        },
        "currency",
    )?;
    let signed = money::parse(get(mapping.amount), &currency, "amount")?;
    if signed == 0 {
        return Err(AppError::validation("amount"));
    }
    let kind = match get(mapping.kind).trim().to_ascii_lowercase().as_str() {
        "expense" | "debit" => Kind::Expense,
        "income" | "credit" => Kind::Income,
        "" => match input.direction {
            Direction::Expense => Kind::Expense,
            Direction::Income => Kind::Income,
            Direction::Signed if signed < 0 => Kind::Expense,
            Direction::Signed => Kind::Income,
        },
        _ => return Err(AppError::validation("kind")),
    };
    Ok(Entry {
        date,
        description,
        notes,
        currency,
        kind,
        minor: signed.abs(),
    })
}

fn fingerprint(date: &str, minor: i64, currency: &str, kind: &str, description: &str) -> String {
    let normalized = description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let value = format!("{date}\n{minor}\n{currency}\n{kind}\n{normalized}");
    format!("{:x}", Sha256::digest(value))
}

struct Prepared {
    preview: ImportPreview,
    entries: Vec<(usize, Entry, String)>,
}

fn prepare(connection: &Connection, input: &CsvInput) -> Result<Prepared> {
    money::currency(&input.default_currency, "defaultCurrency")?;
    let mut records = records(&input.text)?.into_iter();
    let headers = records
        .next()
        .ok_or_else(|| AppError::validation("text"))?
        .values;
    let mapping = input.mapping.clone().unwrap_or_else(|| guess(&headers));
    let mapped = checked_mapping(&mapping, headers.len())?;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut existing = connection
        .prepare("SELECT EXISTS (SELECT 1 FROM transactions WHERE import_fingerprint = ?1)")?;
    let mut matching = connection.prepare(
        "SELECT description FROM transactions WHERE local_date = ?1 AND amount_minor = ?2
         AND currency = ?3 AND kind = ?4 AND archived_at IS NULL AND import_fingerprint IS NULL",
    )?;
    let mut rows = Vec::new();
    let mut counts = ImportResult {
        changed: false,
        row_count: 0,
        imported_count: 0,
        duplicate_count: 0,
        invalid_count: 0,
    };
    for record in records {
        counts.row_count += 1;
        let (status, field) = if mapped {
            match entry(&record.values, &mapping, input) {
                Ok(candidate) => {
                    let kind = candidate.kind.as_str();
                    let hash = fingerprint(
                        &candidate.date,
                        candidate.minor,
                        &candidate.currency,
                        kind,
                        &candidate.description,
                    );
                    let duplicate = !seen.insert(hash.clone())
                        || existing.query_row([&hash], |row| row.get::<_, bool>(0))?;
                    let mut found = duplicate;
                    if !found {
                        let mut matches = matching.query(params![
                            candidate.date,
                            candidate.minor,
                            candidate.currency,
                            kind
                        ])?;
                        while let Some(row) = matches.next()? {
                            let description: String = row.get(0)?;
                            if fingerprint(
                                &candidate.date,
                                candidate.minor,
                                &candidate.currency,
                                kind,
                                &description,
                            ) == hash
                            {
                                found = true;
                                break;
                            }
                        }
                    }
                    if found {
                        counts.duplicate_count += 1;
                        ("duplicate", None)
                    } else {
                        counts.imported_count += 1;
                        entries.push((record.line, candidate, hash));
                        ("ready", None)
                    }
                }
                Err(error) => {
                    counts.invalid_count += 1;
                    ("invalid", error.field)
                }
            }
        } else {
            ("unmapped", None)
        };
        if rows.len() < SAMPLE_ROWS {
            rows.push(PreviewRow {
                line: record.line,
                values: record.values,
                status,
                field,
            });
        }
    }
    Ok(Prepared {
        preview: ImportPreview {
            headers,
            mapping,
            mapped,
            rows,
            counts,
        },
        entries,
    })
}

pub fn preview_import(connection: &Connection, input: &CsvInput) -> Result<ImportPreview> {
    Ok(prepare(connection, input)?.preview)
}

pub fn import_csv(
    connection: &mut Connection,
    request: ImportRequest,
    now: i64,
) -> Result<ImportResult> {
    uuid(&request.id, "id")?;
    let file_name = line(&request.file_name, 255, "fileName")?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let earlier = tx.query_row(
        "SELECT row_count, imported_count, duplicate_count, invalid_count FROM finance_import_batches WHERE id = ?1",
        [&request.id], |row| Ok(ImportResult {
            row_count: row.get(0)?, imported_count: row.get(1)?, duplicate_count: row.get(2)?,
            invalid_count: row.get(3)?, changed: false,
        }),
    ).optional()?;
    if let Some(result) = earlier {
        return Ok(result);
    }
    let prepared = prepare(&tx, &request.input)?;
    if !prepared.preview.mapped || request.input.mapping.is_none() {
        return Err(AppError::validation("mapping"));
    }
    let mut result = prepared.preview.counts;
    tx.execute(
        "INSERT INTO finance_import_batches (id, file_name, row_count, imported_count, duplicate_count, invalid_count, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![request.id, file_name, result.row_count, result.imported_count, result.duplicate_count, result.invalid_count, now],
    )?;
    for (line, entry, hash) in prepared.entries {
        let id = new_id();
        money::insert_transaction(
            &tx,
            &NewTransaction {
                id: &id,
                income: entry.kind == Kind::Income,
                amount_minor: entry.minor,
                currency: &entry.currency,
                local_date: &entry.date,
                category_id: None,
                description: &entry.description,
                notes: &entry.notes,
                source: Source::Csv,
                source_id: None,
                import_fingerprint: Some(&hash),
            },
            now,
        )?;
        tx.execute(
            "INSERT INTO finance_import_rows (transaction_id, batch_id, line) VALUES (?1, ?2, ?3)",
            params![id, request.id, line as i64],
        )?;
    }
    tx.commit()?;
    result.changed = result.imported_count > 0;
    Ok(result)
}

fn write_cell(output: &mut String, value: &str, prose: bool) {
    // Escape user-controlled text that a spreadsheet might evaluate.
    let neutralize = prose
        && (value.starts_with(['\t', '\r', '\n'])
            || value.trim_start().starts_with(['=', '+', '-', '@']));
    let quoted = neutralize || value.contains([',', '"', '\r', '\n']);
    if quoted {
        output.push('"');
        if neutralize {
            output.push('\'');
        }
        for ch in value.chars() {
            if ch == '"' {
                output.push('"');
            }
            output.push(ch);
        }
        output.push('"');
    } else {
        output.push_str(value);
    }
}

pub fn export_csv(connection: &Connection, request: &ExportRequest) -> Result<ExportResult> {
    local_date(&request.from, "from")?;
    local_date(&request.to, "to")?;
    if request.to < request.from {
        return Err(AppError::validation("to"));
    }
    let mut text = String::from("date,amount,currency,kind,description,notes\r\n");
    let mut statement = connection.prepare(
        "SELECT local_date, amount_minor, currency, kind, description, notes FROM transactions
         WHERE archived_at IS NULL AND local_date BETWEEN ?1 AND ?2 ORDER BY local_date, created_at, id",
    )?;
    let mut rows = statement.query(params![request.from, request.to])?;
    let mut row_count = 0;
    while let Some(row) = rows.next()? {
        let currency: String = row.get(2)?;
        let decimal = money::to_decimal(row.get(1)?, &currency);
        let values = [
            row.get(0)?,
            decimal,
            currency,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
        ];
        for (index, cell) in values.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            write_cell(&mut text, cell, index >= 4);
        }
        text.push_str("\r\n");
        row_count += 1;
    }
    Ok(ExportResult { text, row_count })
}

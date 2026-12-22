//! ICS (RFC 5545) import and export for calendar events. Handwritten for the
//! subset Homebase supports; no parser dependency.
//!
//! Import reads VEVENTs (DTSTART/DTEND with TZID, UTC, floating or
//! `VALUE=DATE`; DURATION; SUMMARY; DESCRIPTION; LOCATION; CATEGORIES; UID;
//! RRULE; EXDATE; RECURRENCE-ID overrides; STATUS:CANCELLED). Lines are
//! unfolded and text unescaped. Input is bounded. An unsupported RRULE
//! imports the first occurrence as a single event and is reported. Re-import
//! is idempotent: events are matched by UID (and Homebase's own exported
//! UIDs map back to their event ids).
//!
//! Export writes every event (with RRULE, EXDATE and RECURRENCE-ID
//! overrides), a VTIMEZONE per zone used, and optionally open task deadlines
//! as all-day VEVENTs or VTODOs. Lines are CRLF-terminated, folded at 75
//! octets, and text is escaped.

use std::collections::{BTreeSet, HashMap};

use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    clear_exceptions, generated, get_stored, insert, load_exceptions, put_exception,
    rule::{self, DayNumber, Frequency, Recurrence, Rule},
    timed_span, update, Fields, Span, Stored, StoredException,
};
use crate::{time, AppError, Result};

pub const MAX_ICS_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_COMPONENTS: usize = 5000;
const MAX_LINE_BYTES: usize = 64 * 1024;
const DAY_MS: i64 = 86_400_000;
const LOCAL_UID_SUFFIX: &str = "@homebase.local";
const TASK_UID_PREFIX: &str = "task-";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IcsImport {
    pub content: String,
    /// Zone for UTC and floating times, normally the system zone.
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportNote {
    pub uid: Option<String>,
    pub title: Option<String>,
    /// `unsupported_rule` (imported as a single event), `unknown_time_zone`
    /// (the import zone was used), `cancelled`, `task_deadline`, `todo`,
    /// `invalid_event`, `duplicate_uid`, `orphan_override`.
    pub code: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub created: u32,
    pub updated: u32,
    pub unchanged: u32,
    pub skipped: u32,
    pub notes: Vec<ImportNote>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskExport {
    #[default]
    None,
    /// Open task deadlines as all-day VEVENTs.
    Events,
    /// Open task deadlines as VTODOs with `DUE`.
    Todos,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IcsExport {
    #[serde(default)]
    pub tasks: TaskExport,
}

// ---- Content lines ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Property {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Property {
    fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Unfolds RFC 5545 lines (CRLF or LF; continuation lines start with a space
/// or tab). Returns `None` when a line is unreasonably long.
pub(crate) fn unfold(text: &str) -> Option<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = raw.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                if last.len() > MAX_LINE_BYTES {
                    return None;
                }
                continue;
            }
        }
        if raw.len() > MAX_LINE_BYTES {
            return None;
        }
        if !raw.is_empty() {
            lines.push(raw.to_owned());
        }
    }
    Some(lines)
}

/// `NAME;PARAM=VALUE;PARAM="quoted:value":content`.
pub(crate) fn parse_line(line: &str) -> Option<Property> {
    let mut quoted = false;
    let mut split = None;
    for (index, character) in line.char_indices() {
        match character {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                split = Some(index);
                break;
            }
            _ => {}
        }
    }
    let split = split?;
    let (head, value) = (&line[..split], &line[split + 1..]);
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in head.chars() {
        match character {
            '"' => quoted = !quoted,
            ';' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(character),
        }
    }
    parts.push(current);
    let mut parts = parts.into_iter();
    let name = parts.next()?.trim().to_ascii_uppercase();
    if name.is_empty() {
        return None;
    }
    let params = parts
        .filter_map(|part| {
            let (key, value) = part.split_once('=')?;
            Some((key.trim().to_ascii_uppercase(), value.to_owned()))
        })
        .collect();
    Some(Property {
        name,
        params,
        value: value.to_owned(),
    })
}

/// RFC 5545 TEXT unescaping.
pub(crate) fn unescape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => output.push('\n'),
            Some(other) => output.push(other),
            None => {}
        }
    }
    output
}

/// RFC 5545 TEXT escaping.
pub(crate) fn escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            ';' => output.push_str("\\;"),
            ',' => output.push_str("\\,"),
            '\n' => output.push_str("\\n"),
            '\r' => {}
            other => output.push(other),
        }
    }
    output
}

/// Splits a TEXT list on unescaped commas.
fn text_list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for character in value.chars() {
        if escaped {
            current.push('\\');
            current.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == ',' {
            items.push(unescape(&std::mem::take(&mut current)));
        } else {
            current.push(character);
        }
    }
    items.push(unescape(&current));
    items
        .into_iter()
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

/// Folds one content line at 75 octets without splitting a character.
pub(crate) fn fold(line: &str, output: &mut String) {
    let mut width = 0;
    let mut limit = 75;
    for character in line.chars() {
        let size = character.len_utf8();
        if width + size > limit {
            output.push_str("\r\n ");
            width = 0;
            limit = 74;
        }
        output.push(character);
        width += size;
    }
    output.push_str("\r\n");
}

// ---- Date-time values ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moment {
    Date(DayNumber),
    /// Local wall time (in a TZID zone, or floating).
    Local(DayNumber, i8, i8),
    Utc(i64),
}

fn digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn ics_date(text: &str) -> Option<DayNumber> {
    if text.len() != 8 {
        return None;
    }
    rule::parse_date(&format!("{}-{}-{}", &text[0..4], &text[4..6], &text[6..8]))
}

pub(crate) fn parse_moment(text: &str, date_only: bool) -> Option<Moment> {
    let text = text.trim();
    if date_only || text.len() == 8 {
        return ics_date(text).map(Moment::Date);
    }
    let (date, rest) = text.split_once('T')?;
    let day = ics_date(date)?;
    let (clock, utc) = match rest.strip_suffix('Z') {
        Some(clock) => (clock, true),
        None => (rest, false),
    };
    if clock.len() != 6 {
        return None;
    }
    let hour = digits(&clock[0..2])?;
    let minute = digits(&clock[2..4])?;
    let second = digits(&clock[4..6])?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    if utc {
        Some(Moment::Utc(
            day * DAY_MS + hour * 3_600_000 + minute * 60_000 + second.min(59) * 1000,
        ))
    } else {
        Some(Moment::Local(day, hour as i8, minute as i8))
    }
}

fn date_only(property: &Property) -> bool {
    property
        .param("VALUE")
        .is_some_and(|value| value.eq_ignore_ascii_case("DATE"))
}

/// Resolves a TZID to an IANA zone name Homebase knows, if any.
fn known_zone(tzid: &str) -> Option<String> {
    let trimmed = tzid.trim().trim_matches('"');
    let candidates = [
        trimmed,
        trimmed.trim_start_matches('/'),
        trimmed
            .strip_prefix("/mozilla.org/20050126_1/")
            .unwrap_or(trimmed),
    ];
    candidates
        .into_iter()
        .find(|name| time::zone(name, "tz").is_ok())
        .map(str::to_owned)
}

/// Converts a moment to an instant (timed) in its zone.
fn instant(moment: Moment, zone: &str) -> Option<i64> {
    match moment {
        Moment::Utc(ms) => Some(ms),
        Moment::Local(day, hour, minute) => {
            let tz = time::zone(zone, "tz").ok()?;
            let date = time::date(&rule::format_date(day), "d").ok()?;
            let wall = jiff::civil::Time::new(hour, minute, 0, 0).ok()?;
            time::to_instant(date, wall, &tz).ok()
        }
        Moment::Date(_) => None,
    }
}

/// Local date and minutes-of-day of a moment in `zone`.
fn local_day(moment: Moment, zone: &str) -> Option<(DayNumber, i64)> {
    match moment {
        Moment::Date(day) => Some((day, 0)),
        Moment::Local(day, hour, minute) => Some((day, i64::from(hour) * 60 + i64::from(minute))),
        Moment::Utc(ms) => {
            let tz = time::zone(zone, "tz").ok()?;
            let (date, wall) = time::to_local(ms, &tz).ok()?;
            let day = rule::parse_date(&time::format_date(date))?;
            Some((day, i64::from(wall.hour()) * 60 + i64::from(wall.minute())))
        }
    }
}

/// `P1D`, `PT1H30M`, `P2W`, `-PT15M` (negative durations are rejected).
pub(crate) fn parse_duration(text: &str) -> Option<i64> {
    let text = text.trim().strip_prefix('+').unwrap_or(text.trim());
    let body = text.strip_prefix('P')?;
    let mut total: i64 = 0;
    let mut number = String::new();
    let mut in_time = false;
    let mut any = false;
    for character in body.chars() {
        match character {
            '0'..='9' => number.push(character),
            'T' => in_time = true,
            unit => {
                let value: i64 = number.parse().ok()?;
                number.clear();
                any = true;
                total += value
                    * match (unit, in_time) {
                        ('W', false) => 7 * DAY_MS,
                        ('D', false) => DAY_MS,
                        ('H', true) => 3_600_000,
                        ('M', true) => 60_000,
                        ('S', true) => 1000,
                        _ => return None,
                    };
            }
        }
    }
    (any && number.is_empty()).then_some(total)
}

// ---- Components ----

#[derive(Debug, Clone, Default)]
pub(crate) struct RawEvent {
    pub props: Vec<Property>,
}

impl RawEvent {
    fn first(&self, name: &str) -> Option<&Property> {
        self.props.iter().find(|property| property.name == name)
    }

    fn text(&self, name: &str) -> Option<String> {
        self.first(name)
            .map(|property| unescape(&property.value).trim().to_owned())
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Property> + 'a {
        self.props
            .iter()
            .filter(move |property| property.name == name)
    }
}

pub(crate) struct Calendar {
    calendar_count: usize,
    snapshot_methods_only: bool,
    pub events: Vec<RawEvent>,
    pub todos: usize,
}

/// Parses VCALENDAR structure. Properties of nested components (VALARM) are
/// ignored; only VEVENT properties are kept.
pub(crate) fn parse_calendar(content: &str) -> Result<Calendar> {
    if content.len() > MAX_ICS_BYTES {
        return Err(AppError::validation("content"));
    }
    let lines = unfold(content).ok_or(AppError::validation("content"))?;
    let mut stack: Vec<String> = Vec::new();
    let mut events = Vec::new();
    let mut todos = 0;
    let mut current: Option<RawEvent> = None;
    let mut calendar_count = 0;
    let mut snapshot_methods_only = true;
    for line in &lines {
        let Some(property) = parse_line(line) else {
            continue;
        };
        match property.name.as_str() {
            "BEGIN" => {
                let name = property.value.trim().to_ascii_uppercase();
                if stack.is_empty() && name != "VCALENDAR" {
                    return Err(AppError::validation("content"));
                }
                if stack.is_empty() {
                    calendar_count += 1;
                }
                if stack.len() == 1 && name == "VEVENT" {
                    current = Some(RawEvent::default());
                }
                if stack.len() == 1 && name == "VTODO" {
                    todos += 1;
                }
                stack.push(name);
                if stack.len() > 8 || events.len() + todos > MAX_COMPONENTS {
                    return Err(AppError::validation("content"));
                }
            }
            "END" => {
                let name = property.value.trim().to_ascii_uppercase();
                if stack.last() != Some(&name) {
                    return Err(AppError::validation("content"));
                }
                stack.pop();
                if stack.len() == 1 && name == "VEVENT" {
                    if let Some(event) = current.take() {
                        events.push(event);
                    }
                }
            }
            _ => {
                if stack.len() == 1
                    && property.name == "METHOD"
                    && !property.value.trim().eq_ignore_ascii_case("PUBLISH")
                {
                    snapshot_methods_only = false;
                }
                if stack.len() == 2 && stack[1] == "VEVENT" {
                    if let Some(event) = current.as_mut() {
                        if event.props.len() < 500 {
                            event.props.push(property);
                        }
                    }
                }
            }
        }
    }
    if calendar_count == 0 || !stack.is_empty() || events.len() + todos > MAX_COMPONENTS {
        return Err(AppError::validation("content"));
    }
    Ok(Calendar {
        events,
        todos,
        calendar_count,
        snapshot_methods_only,
    })
}

// ---- Import conversion ----

struct Converted {
    uid: String,
    title: String,
    notes: String,
    location: String,
    categories: Vec<String>,
    span: Span,
    rule: Option<Rule>,
    exdates: Vec<DayNumber>,
    recurrence_id: Option<DayNumber>,
    cancelled: bool,
    notes_out: Vec<&'static str>,
}

/// Zone of a property (its TZID when known, else the import zone).
fn zone_of(property: &Property, fallback: &str, unknown: &mut bool) -> String {
    match property.param("TZID") {
        Some(tzid) => known_zone(tzid).unwrap_or_else(|| {
            *unknown = true;
            fallback.to_owned()
        }),
        None => fallback.to_owned(),
    }
}

fn day_of_property(property: &Property, zone: &str, fallback: &str) -> Vec<DayNumber> {
    let mut unknown = false;
    let own = match property.param("TZID") {
        Some(_) => zone_of(property, fallback, &mut unknown),
        None => zone.to_owned(),
    };
    property
        .value
        .split(',')
        .filter_map(|item| parse_moment(item, date_only(property)))
        .filter_map(|moment| local_day(moment, &own).map(|(day, _)| day))
        .collect()
}

/// Our RRULE subset from an ICS rule. `Err(())` = unsupported.
fn import_rule(text: &str, span: &Span, zone: &str) -> std::result::Result<Rule, ()> {
    let start = span.start_day();
    let start_minutes = span
        .start_time
        .as_deref()
        .map(|t| {
            let (h, m) = t.split_once(':').unwrap_or(("0", "0"));
            h.parse::<i64>().unwrap_or(0) * 60 + m.parse::<i64>().unwrap_or(0)
        })
        .unwrap_or(0);
    let mut frequency = None;
    let mut interval = 1;
    let mut by_day: Vec<String> = Vec::new();
    let mut count = None;
    let mut until = None;
    let mut week_start_monday = true;
    let (_, start_month, start_dom) = rule::civil(start);
    for part in text.trim().split(';').filter(|part| !part.is_empty()) {
        let (key, value) = part.split_once('=').ok_or(())?;
        let value = value.trim();
        match key.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                frequency = Some(match value.to_ascii_uppercase().as_str() {
                    "DAILY" => Frequency::Daily,
                    "WEEKLY" => Frequency::Weekly,
                    "MONTHLY" => Frequency::Monthly,
                    "YEARLY" => Frequency::Yearly,
                    _ => return Err(()),
                })
            }
            "INTERVAL" => interval = u32::try_from(digits(value).ok_or(())?).map_err(|_| ())?,
            "COUNT" => count = Some(u32::try_from(digits(value).ok_or(())?).map_err(|_| ())?),
            "UNTIL" => {
                let moment = parse_moment(value, false).ok_or(())?;
                let (mut day, minutes) = local_day(moment, zone).ok_or(())?;
                if !span.all_day && !matches!(moment, Moment::Date(_)) && minutes < start_minutes {
                    day -= 1;
                }
                until = Some(day);
            }
            "BYDAY" => {
                for code in value.split(',') {
                    let code = code.trim().to_ascii_uppercase();
                    if !rule::WEEKDAYS.contains(&code.as_str()) {
                        return Err(());
                    }
                    by_day.push(code);
                }
            }
            "BYMONTHDAY" => {
                if digits(value) != Some(start_dom) {
                    return Err(());
                }
            }
            "BYMONTH" => {
                if digits(value) != Some(start_month) {
                    return Err(());
                }
            }
            "WKST" => week_start_monday = value.eq_ignore_ascii_case("MO"),
            _ => return Err(()),
        }
    }
    let frequency = frequency.ok_or(())?;
    if frequency != Frequency::Weekly && !by_day.is_empty() {
        // BYDAY on DAILY/MONTHLY/YEARLY filters or uses ordinals: unsupported.
        return Err(());
    }
    if !week_start_monday && frequency == Frequency::Weekly && interval > 1 && by_day.len() > 1 {
        return Err(());
    }
    if until.is_some_and(|day| day < start) {
        return Err(());
    }
    let input = Recurrence {
        frequency,
        interval,
        by_day,
        count,
        until: until.map(rule::format_date),
    };
    Rule::from_recurrence(&input, start).map_err(|_| ())
}

fn synthesized_uid(raw: &RawEvent) -> String {
    let mut hasher = Sha256::new();
    for name in ["SUMMARY", "DTSTART", "DTEND"] {
        if let Some(property) = raw.first(name) {
            hasher.update(property.value.as_bytes());
        }
        hasher.update([0]);
    }
    let digest = hasher.finalize();
    let hex: String = digest[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("sha256-{hex}")
}

fn convert(raw: &RawEvent, import_zone: &str) -> std::result::Result<Converted, &'static str> {
    let mut notes_out = Vec::new();
    let uid = raw
        .text("UID")
        .filter(|uid| !uid.is_empty() && uid.len() <= 255)
        .unwrap_or_else(|| synthesized_uid(raw));
    let title = raw
        .text("SUMMARY")
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| "Untitled event".to_owned());
    let title: String = title.chars().take(200).collect();
    let notes: String = raw
        .text("DESCRIPTION")
        .unwrap_or_default()
        .chars()
        .take(10_000)
        .collect();
    let location: String = raw
        .text("LOCATION")
        .unwrap_or_default()
        .chars()
        .take(500)
        .collect();
    let categories = raw
        .all("CATEGORIES")
        .flat_map(|property| text_list(&property.value))
        .collect();
    let start_property = raw.first("DTSTART").ok_or("invalid_event")?;
    let mut unknown = false;
    let zone = zone_of(start_property, import_zone, &mut unknown);
    if unknown {
        notes_out.push("unknown_time_zone");
    }
    let start =
        parse_moment(&start_property.value, date_only(start_property)).ok_or("invalid_event")?;
    let end = match raw.first("DTEND") {
        Some(property) => {
            let mut ignored = false;
            let end_zone = zone_of(property, &zone, &mut ignored);
            Some((
                parse_moment(&property.value, date_only(property)).ok_or("invalid_event")?,
                end_zone,
            ))
        }
        None => None,
    };
    let duration = raw.first("DURATION").and_then(|p| parse_duration(&p.value));
    let span = match start {
        Moment::Date(day) => {
            let end_day = match (end, duration) {
                (Some((Moment::Date(end_day), _)), _) => end_day,
                (Some(_), _) => return Err("invalid_event"),
                (None, Some(ms)) => day + (ms / DAY_MS).max(1),
                (None, None) => day + 1,
            };
            let end_day = if end_day <= day { day + 1 } else { end_day };
            if end_day - day > 366 {
                return Err("invalid_event");
            }
            Span {
                all_day: true,
                time_zone: zone.clone(),
                start_date: rule::format_date(day),
                start_time: None,
                end_date: rule::format_date(end_day),
                end_time: None,
                start_ms: None,
                end_ms: None,
            }
        }
        moment => {
            let start_ms = instant(moment, &zone).ok_or("invalid_event")?;
            let end_ms = match (end, duration) {
                (Some((Moment::Date(_), _)), _) => return Err("invalid_event"),
                (Some((end_moment, end_zone)), _) => {
                    instant(end_moment, &end_zone).ok_or("invalid_event")?
                }
                (None, Some(ms)) => start_ms + ms,
                (None, None) => start_ms + 3_600_000,
            };
            // Minute precision; zero-length events get one minute.
            let start_ms = start_ms - start_ms.rem_euclid(60_000);
            let end_ms = (end_ms - end_ms.rem_euclid(60_000)).max(start_ms + 60_000);
            if end_ms - start_ms > 31 * DAY_MS {
                return Err("invalid_event");
            }
            timed_span(start_ms, end_ms, &zone).map_err(|_| "invalid_event")?
        }
    };
    let rule = match raw.first("RRULE") {
        Some(property) => match import_rule(&property.value, &span, &zone) {
            Ok(rule) => Some(rule),
            Err(()) => {
                notes_out.push("unsupported_rule");
                None
            }
        },
        None => None,
    };
    if (raw.all("RRULE").count() > 1 || raw.first("RDATE").is_some())
        && !notes_out.contains(&"unsupported_rule")
    {
        notes_out.push("unsupported_rule");
    }
    let rule = if raw.all("RRULE").count() > 1 {
        None
    } else {
        rule
    };
    let exdates = raw
        .all("EXDATE")
        .flat_map(|property| day_of_property(property, &zone, import_zone))
        .collect();
    let recurrence_id = raw
        .first("RECURRENCE-ID")
        .map(|property| {
            day_of_property(property, &zone, import_zone)
                .first()
                .copied()
                .ok_or("invalid_event")
        })
        .transpose()?;
    let cancelled = raw
        .text("STATUS")
        .is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED"));
    Ok(Converted {
        uid,
        title,
        notes,
        location,
        categories,
        span,
        rule,
        exdates,
        recurrence_id,
        cancelled,
        notes_out,
    })
}

fn local_id(uid: &str) -> Option<String> {
    let id = uid.strip_suffix(LOCAL_UID_SUFFIX)?;
    let parsed = Uuid::parse_str(id).ok()?;
    (parsed.hyphenated().to_string() == id).then(|| id.to_owned())
}

fn area_by_name(connection: &Connection, names: &[String]) -> Result<Option<String>> {
    let mut statement = connection.prepare_cached(
        "SELECT id FROM areas WHERE archived_at IS NULL AND lower(name) = lower(?1)
         ORDER BY sort_order, id LIMIT 1",
    )?;
    for name in names {
        let mut rows = statement.query([name])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(row.get(0)?));
        }
    }
    Ok(None)
}

fn note(report: &mut ImportReport, converted: Option<&Converted>, raw: &RawEvent, code: &str) {
    report.notes.push(ImportNote {
        uid: converted.map(|c| c.uid.clone()).or_else(|| raw.text("UID")),
        title: converted
            .map(|c| c.title.clone())
            .or_else(|| raw.text("SUMMARY")),
        code: code.to_owned(),
    });
}

/// Imports an ICS document in one transaction.
pub fn import(
    connection: &mut Connection,
    request: IcsImport,
    now_ms: i64,
) -> Result<ImportReport> {
    time::zone(&request.time_zone, "timeZone")?;
    let calendar = parse_calendar(&request.content)?;
    let mut report = ImportReport::default();
    if calendar.todos > 0 {
        report.skipped += u32::try_from(calendar.todos).unwrap_or(u32::MAX);
        report.notes.push(ImportNote {
            uid: None,
            title: None,
            code: "todo".to_owned(),
        });
    }
    let mut masters: Vec<(Converted, &RawEvent)> = Vec::new();
    let mut overrides: HashMap<String, Vec<(Converted, &RawEvent)>> = HashMap::new();
    for raw in &calendar.events {
        match convert(raw, &request.time_zone) {
            Ok(converted) => {
                if converted.uid.starts_with(TASK_UID_PREFIX)
                    && converted.uid.ends_with(LOCAL_UID_SUFFIX)
                {
                    report.skipped += 1;
                    note(&mut report, Some(&converted), raw, "task_deadline");
                } else if converted.recurrence_id.is_some() {
                    overrides
                        .entry(converted.uid.clone())
                        .or_default()
                        .push((converted, raw));
                } else {
                    masters.push((converted, raw));
                }
            }
            Err(code) => {
                report.skipped += 1;
                note(&mut report, None, raw, code);
            }
        }
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut seen = BTreeSet::new();
    for (converted, raw) in masters {
        if !seen.insert(converted.uid.clone()) {
            report.skipped += 1;
            note(&mut report, Some(&converted), raw, "duplicate_uid");
            continue;
        }
        for code in &converted.notes_out {
            note(&mut report, Some(&converted), raw, code);
        }
        if converted.cancelled {
            report.skipped += 1;
            note(&mut report, Some(&converted), raw, "cancelled");
            overrides.remove(&converted.uid);
            continue;
        }
        let own = overrides.remove(&converted.uid).unwrap_or_default();
        apply(&transaction, converted, own, now_ms, &mut report)?;
    }
    for (_, orphans) in overrides {
        for (converted, raw) in orphans {
            report.skipped += 1;
            note(&mut report, Some(&converted), raw, "orphan_override");
        }
    }
    transaction.commit()?;
    Ok(report)
}

fn apply(
    transaction: &Transaction<'_>,
    converted: Converted,
    overrides: Vec<(Converted, &RawEvent)>,
    now_ms: i64,
    report: &mut ImportReport,
) -> Result<()> {
    let local = local_id(&converted.uid);
    let existing_id: Option<String> = match &local {
        Some(id) => get_stored(transaction, id)?.map(|stored| stored.id),
        None => transaction
            .query_row(
                "SELECT id FROM calendar_events WHERE ics_uid = ?1",
                [&converted.uid],
                |row| row.get(0),
            )
            .ok(),
    };
    let existing = match &existing_id {
        Some(id) => get_stored(transaction, id)?,
        None => None,
    };
    let area_id = match area_by_name(transaction, &converted.categories)? {
        Some(id) => Some(id),
        None => existing.as_ref().and_then(|stored| stored.area_id.clone()),
    };
    let fields = Fields {
        title: converted.title.clone(),
        notes: converted.notes.clone(),
        location: converted.location.clone(),
        area_id,
        task_id: existing.as_ref().and_then(|stored| stored.task_id.clone()),
    };
    let exceptions = converted_exceptions(&converted, overrides, report);
    let ics_uid = local.is_none().then_some(converted.uid.as_str());
    match existing {
        Some(stored) => {
            let current_exceptions = load_exceptions(transaction, &stored.id)?;
            let same = stored.title == fields.title
                && stored.notes == fields.notes
                && stored.location == fields.location
                && stored.area_id == fields.area_id
                && stored.span == converted.span
                && stored.rule == converted.rule
                && current_exceptions == exceptions;
            if same {
                report.unchanged += 1;
                return Ok(());
            }
            update(
                transaction,
                &stored.id,
                &fields,
                &converted.span,
                converted.rule.as_ref(),
                now_ms,
            )?;
            transaction.execute(
                "UPDATE calendar_events SET imported_at = ?1 WHERE id = ?2",
                params![now_ms, stored.id],
            )?;
            clear_exceptions(transaction, &stored.id)?;
            for exception in &exceptions {
                put_exception(transaction, &stored.id, exception, now_ms)?;
            }
            report.updated += 1;
        }
        None => {
            let id = local.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
            insert(
                transaction,
                &id,
                &fields,
                &converted.span,
                converted.rule.as_ref(),
                (ics_uid, Some(now_ms)),
                now_ms,
            )?;
            for exception in &exceptions {
                put_exception(transaction, &id, exception, now_ms)?;
            }
            report.created += 1;
        }
    }
    Ok(())
}

fn converted_exceptions(
    converted: &Converted,
    overrides: Vec<(Converted, &RawEvent)>,
    report: &mut ImportReport,
) -> Vec<StoredException> {
    // Exceptions: EXDATEs and RECURRENCE-ID overrides that name occurrences.
    let mut exceptions: Vec<StoredException> = Vec::new();
    if let Some(rule) = &converted.rule {
        let start = converted.span.start_day();
        for day in &converted.exdates {
            if rule.includes(start, *day) {
                exceptions.push(StoredException {
                    occurrence_date: rule::format_date(*day),
                    replacement: None,
                });
            }
        }
        for (item, raw) in overrides {
            let Some(day) = item.recurrence_id else {
                continue;
            };
            if !rule.includes(start, day) || item.span.all_day != converted.span.all_day {
                report.skipped += 1;
                note(report, Some(&item), raw, "orphan_override");
                continue;
            }
            let key = rule::format_date(day);
            exceptions.retain(|exception| exception.occurrence_date != key);
            exceptions.push(StoredException {
                occurrence_date: key,
                replacement: (!item.cancelled).then_some((
                    item.title,
                    item.notes,
                    item.location,
                    item.span,
                )),
            });
        }
        exceptions.sort_by(|a, b| a.occurrence_date.cmp(&b.occurrence_date));
    } else {
        for (item, raw) in overrides {
            report.skipped += 1;
            note(report, Some(&item), raw, "orphan_override");
        }
    }
    exceptions
}

pub(super) fn snapshot(
    content: &str,
    zone: &str,
) -> Result<Vec<(String, super::external::Payload)>> {
    time::zone(zone, "timeZone")?;
    let calendar = parse_calendar(content)?;
    if calendar.calendar_count != 1 || !calendar.snapshot_methods_only {
        return Err(AppError::validation("snapshot"));
    }
    let mut masters = Vec::new();
    let mut overrides: HashMap<String, Vec<(Converted, &RawEvent)>> = HashMap::new();
    let mut master_ids = BTreeSet::new();
    let mut override_ids = BTreeSet::new();
    for raw in &calendar.events {
        let uid = raw
            .text("UID")
            .filter(|value| !value.is_empty() && value.len() <= 255)
            .ok_or_else(|| AppError::validation("uid"))?;
        let detached = raw.first("RECURRENCE-ID");
        let cancelled = raw
            .text("STATUS")
            .is_some_and(|value| value.eq_ignore_ascii_case("CANCELLED"));
        if detached.is_none() {
            if !master_ids.insert(uid) {
                return Err(AppError::validation("uid"));
            }
            if cancelled {
                continue;
            }
        }
        // A cancelled override may supply its recurrence key without DTSTART.
        let cancellation;
        let event =
            if let Some(key) = detached.filter(|_| cancelled && raw.first("DTSTART").is_none()) {
                let mut invalidated = raw.clone();
                let mut start = key.clone();
                start.name = "DTSTART".into();
                invalidated.props.push(start);
                cancellation = invalidated;
                &cancellation
            } else {
                raw
            };
        let item = convert(event, zone).map_err(|_| AppError::validation("event"))?;
        if item.notes_out.contains(&"unknown_time_zone") {
            return Err(AppError::validation("eventTimeZone"));
        }
        if item.notes_out.contains(&"unsupported_rule")
            || detached.is_some_and(|key| key.params.iter().any(|(name, _)| name == "RANGE"))
        {
            return Err(AppError::validation("recurrence"));
        }
        if let Some(day) = item.recurrence_id {
            if !override_ids.insert((item.uid.clone(), day)) {
                return Err(AppError::validation("recurrence"));
            }
            overrides
                .entry(item.uid.clone())
                .or_default()
                .push((item, raw));
        } else {
            masters.push(item);
        }
    }
    let mut output = Vec::with_capacity(masters.len());
    let mut report = ImportReport::default();
    for master in masters {
        let own = overrides.remove(&master.uid).unwrap_or_default();
        let exceptions = converted_exceptions(&master, own, &mut report);
        if report.skipped != 0 {
            return Err(AppError::validation("recurrence"));
        }
        output.push((
            master.uid,
            super::external::Payload {
                title: master.title,
                notes: master.notes,
                location: master.location,
                span: master.span,
                rule: master.rule.as_ref().map(Rule::to_rrule),
                exceptions,
            },
        ));
    }
    if !overrides.is_empty() {
        return Err(AppError::validation("recurrence"));
    }
    Ok(output)
}

// ---- Export ----

fn utc_stamp(ms: i64) -> String {
    let day = ms.div_euclid(DAY_MS);
    let rest = ms.rem_euclid(DAY_MS) / 1000;
    let (year, month, date) = rule::civil(day);
    format!(
        "{year:04}{month:02}{date:02}T{:02}{:02}{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn compact_date(value: &str) -> String {
    value.replace('-', "")
}

fn local_stamp(date: &str, time: &str) -> String {
    format!("{}T{}00", compact_date(date), time.replace(':', ""))
}

fn timing_lines(span: &Span, lines: &mut Vec<String>) {
    match (&span.start_time, &span.end_time) {
        (Some(start), Some(end)) => {
            lines.push(format!(
                "DTSTART;TZID={}:{}",
                span.time_zone,
                local_stamp(&span.start_date, start)
            ));
            lines.push(format!(
                "DTEND;TZID={}:{}",
                span.time_zone,
                local_stamp(&span.end_date, end)
            ));
        }
        _ => {
            lines.push(format!(
                "DTSTART;VALUE=DATE:{}",
                compact_date(&span.start_date)
            ));
            lines.push(format!("DTEND;VALUE=DATE:{}", compact_date(&span.end_date)));
        }
    }
}

/// The `RECURRENCE-ID`/`EXDATE` value naming an occurrence's original start.
fn occurrence_value(name: &str, series: &Span, date: &str) -> String {
    match &series.start_time {
        Some(start) => format!(
            "{name};TZID={}:{}",
            series.time_zone,
            local_stamp(date, start)
        ),
        None => format!("{name};VALUE=DATE:{}", compact_date(date)),
    }
}

fn rrule_line(stored: &Stored, rule: &Rule) -> String {
    let mut text = format!(
        "RRULE:FREQ={}",
        match rule.frequency {
            Frequency::Daily => "DAILY",
            Frequency::Weekly => "WEEKLY",
            Frequency::Monthly => "MONTHLY",
            Frequency::Yearly => "YEARLY",
        }
    );
    if rule.interval != 1 {
        text.push_str(&format!(";INTERVAL={}", rule.interval));
    }
    if rule.frequency == Frequency::Weekly {
        let days: Vec<&str> = rule
            .by_day
            .iter()
            .map(|index| rule::WEEKDAYS[*index as usize])
            .collect();
        text.push_str(&format!(";BYDAY={}", days.join(",")));
    }
    if let Some(count) = rule.count {
        text.push_str(&format!(";COUNT={count}"));
    }
    if let Some(until) = rule.until {
        // Timed series: UNTIL is the last occurrence's start in UTC (RFC 5545).
        let value = if stored.span.all_day {
            compact_date(&rule::format_date(until))
        } else {
            generated(stored, until)
                .ok()
                .and_then(|span| span.start_ms)
                .map(utc_stamp)
                .unwrap_or_else(|| compact_date(&rule::format_date(until)))
        };
        text.push_str(&format!(";UNTIL={value}"));
    }
    text
}

fn offset_text(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let absolute = seconds.unsigned_abs();
    format!("{sign}{:02}{:02}", absolute / 3600, absolute % 3600 / 60)
}

/// VTIMEZONE with each transition from `from_year` to `to_year` as its own
/// observance (accurate for the exported range, no rule synthesis).
fn vtimezone(name: &str, from_year: i64, to_year: i64, lines: &mut Vec<String>) {
    let Ok(zone) = time::zone(name, "tz") else {
        return;
    };
    let start_ms = rule::day_number(from_year, 1, 1) * DAY_MS;
    let end_ms = rule::day_number(to_year + 1, 1, 1) * DAY_MS;
    lines.push("BEGIN:VTIMEZONE".to_owned());
    lines.push(format!("TZID:{name}"));
    let Ok(start) = jiff::Timestamp::from_millisecond(start_ms) else {
        return;
    };
    let mut count = 0;
    for transition in zone.following(start) {
        let at = transition.timestamp();
        if at.as_millisecond() >= end_ms || count >= 400 {
            break;
        }
        count += 1;
        let Ok(just_before) = jiff::Timestamp::from_millisecond(at.as_millisecond() - 1000) else {
            break;
        };
        let before = zone.to_offset(just_before).seconds();
        let after = transition.offset().seconds();
        let kind = if transition.dst().is_dst() {
            "DAYLIGHT"
        } else {
            "STANDARD"
        };
        lines.push(format!("BEGIN:{kind}"));
        let onset = at.as_millisecond() + i64::from(before) * 1000;
        let stamp = utc_stamp(onset);
        lines.push(format!("DTSTART:{}", stamp.trim_end_matches('Z')));
        lines.push(format!("TZOFFSETFROM:{}", offset_text(before)));
        lines.push(format!("TZOFFSETTO:{}", offset_text(after)));
        let abbreviation = transition.abbreviation();
        if !abbreviation.is_empty() {
            lines.push(format!("TZNAME:{}", escape(abbreviation)));
        }
        lines.push(format!("END:{kind}"));
    }
    if count == 0 {
        let offset = zone.to_offset(start).seconds();
        lines.push("BEGIN:STANDARD".to_owned());
        lines.push(format!("DTSTART:{from_year:04}0101T000000"));
        lines.push(format!("TZOFFSETFROM:{}", offset_text(offset)));
        lines.push(format!("TZOFFSETTO:{}", offset_text(offset)));
        lines.push("END:STANDARD".to_owned());
    }
    lines.push("END:VTIMEZONE".to_owned());
}

fn uid_of(stored: &Stored) -> String {
    stored
        .ics_uid
        .clone()
        .unwrap_or_else(|| format!("{}{LOCAL_UID_SUFFIX}", stored.id))
}

fn area_names(connection: &Connection) -> Result<HashMap<String, String>> {
    let mut statement = connection.prepare("SELECT id, name FROM areas")?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<String, String>>>()?;
    Ok(rows)
}

/// Writes an ICS document for every event (and optionally task deadlines).
pub fn export(connection: &Connection, request: &IcsExport, now_ms: i64) -> Result<String> {
    let events = super::all_stored(connection)?;
    let areas = area_names(connection)?;
    let stamp = utc_stamp(now_ms);
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".to_owned(),
        "PRODID:-//Homebase//Calendar//EN".to_owned(),
        "CALSCALE:GREGORIAN".to_owned(),
    ];
    // One VTIMEZONE per zone used by a timed event, covering its years.
    let mut zones: HashMap<String, (i64, i64)> = HashMap::new();
    let now_year = rule::civil(now_ms.div_euclid(DAY_MS)).0;
    for stored in events.iter().filter(|stored| !stored.span.all_day) {
        let year = rule::civil(stored.span.start_day()).0;
        let last = match &stored.rule {
            Some(rule) => rule
                .last_date(stored.span.start_day())
                .map_or(now_year + 10, |day| rule::civil(day).0 + 1),
            None => year + 1,
        };
        let entry = zones
            .entry(stored.span.time_zone.clone())
            .or_insert((year, last));
        entry.0 = entry.0.min(year);
        entry.1 = entry.1.max(last);
    }
    let mut zone_names: Vec<_> = zones.into_iter().collect();
    zone_names.sort();
    for (name, (from, to)) in zone_names {
        let to = to.min(from + 60);
        vtimezone(&name, from - 1, to, &mut lines);
    }
    for stored in &events {
        let uid = uid_of(stored);
        let common = |lines: &mut Vec<String>, title: &str, notes: &str, location: &str| {
            lines.push(format!("UID:{}", escape(&uid)));
            lines.push(format!("DTSTAMP:{stamp}"));
            lines.push(format!("LAST-MODIFIED:{}", utc_stamp(stored.updated_at)));
            lines.push(format!("SUMMARY:{}", escape(title)));
            if !notes.is_empty() {
                lines.push(format!("DESCRIPTION:{}", escape(notes)));
            }
            if !location.is_empty() {
                lines.push(format!("LOCATION:{}", escape(location)));
            }
            if let Some(name) = stored.area_id.as_ref().and_then(|id| areas.get(id)) {
                lines.push(format!("CATEGORIES:{}", escape(name)));
            }
        };
        lines.push("BEGIN:VEVENT".to_owned());
        common(&mut lines, &stored.title, &stored.notes, &stored.location);
        timing_lines(&stored.span, &mut lines);
        let exceptions = match &stored.rule {
            Some(rule) => {
                lines.push(rrule_line(stored, rule));
                load_exceptions(connection, &stored.id)?
            }
            None => Vec::new(),
        };
        for exception in exceptions.iter().filter(|e| e.replacement.is_none()) {
            lines.push(occurrence_value(
                "EXDATE",
                &stored.span,
                &exception.occurrence_date,
            ));
        }
        lines.push("END:VEVENT".to_owned());
        for exception in &exceptions {
            let Some((title, notes, location, span)) = &exception.replacement else {
                continue;
            };
            lines.push("BEGIN:VEVENT".to_owned());
            common(&mut lines, title, notes, location);
            lines.push(occurrence_value(
                "RECURRENCE-ID",
                &stored.span,
                &exception.occurrence_date,
            ));
            timing_lines(span, &mut lines);
            lines.push("END:VEVENT".to_owned());
        }
    }
    if request.tasks != TaskExport::None {
        let mut statement = connection.prepare(
            "SELECT id, title, notes, due_date FROM tasks
             WHERE status = 'open' AND archived_at IS NULL AND due_date IS NOT NULL
             ORDER BY due_date, id",
        )?;
        let tasks = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, title, notes, due) in tasks {
            let Some(day) = rule::parse_date(&due) else {
                continue;
            };
            let uid = format!("{TASK_UID_PREFIX}{id}{LOCAL_UID_SUFFIX}");
            if request.tasks == TaskExport::Events {
                lines.push("BEGIN:VEVENT".to_owned());
                lines.push(format!("UID:{uid}"));
                lines.push(format!("DTSTAMP:{stamp}"));
                lines.push(format!("SUMMARY:{}", escape(&format!("Due: {title}"))));
                lines.push(format!("DTSTART;VALUE=DATE:{}", compact_date(&due)));
                lines.push(format!(
                    "DTEND;VALUE=DATE:{}",
                    compact_date(&rule::format_date(day + 1))
                ));
                lines.push("TRANSP:TRANSPARENT".to_owned());
            } else {
                lines.push("BEGIN:VTODO".to_owned());
                lines.push(format!("UID:{uid}"));
                lines.push(format!("DTSTAMP:{stamp}"));
                lines.push(format!("SUMMARY:{}", escape(&title)));
                lines.push(format!("DUE;VALUE=DATE:{}", compact_date(&due)));
                lines.push("STATUS:NEEDS-ACTION".to_owned());
            }
            if !notes.is_empty() {
                lines.push(format!("DESCRIPTION:{}", escape(&notes)));
            }
            lines.push(if request.tasks == TaskExport::Events {
                "END:VEVENT".to_owned()
            } else {
                "END:VTODO".to_owned()
            });
        }
    }
    lines.push("END:VCALENDAR".to_owned());
    let mut output = String::new();
    for line in &lines {
        fold(line, &mut output);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfolds_parses_and_unescapes_content_lines() {
        let lines = unfold("A:one\r\n two\r\nB;X=\"a:b;c\":v:w\n\tx\r\n").unwrap();
        assert_eq!(lines, ["A:onetwo", "B;X=\"a:b;c\":v:wx"]);
        let property = parse_line(&lines[1]).unwrap();
        assert_eq!(property.name, "B");
        assert_eq!(property.param("X"), Some("a:b;c"));
        assert_eq!(property.value, "v:wx");
        assert_eq!(unescape("a\\, b\\; c\\nd\\\\e"), "a, b; c\nd\\e");
        assert_eq!(escape("a, b; c\nd\\e"), "a\\, b\\; c\\nd\\\\e");
        assert_eq!(unescape(&escape("x;y,z\\\n")), "x;y,z\\\n");
        assert_eq!(text_list("Class,Work\\, life , "), ["Class", "Work, life"]);
        assert!(parse_line("no colon").is_none());
        assert!(unfold(&"x".repeat(MAX_LINE_BYTES + 1)).is_none());
    }

    #[test]
    fn folds_at_75_octets_without_splitting_characters() {
        let line = format!("SUMMARY:{}", "é".repeat(80));
        let mut output = String::new();
        fold(&line, &mut output);
        for physical in output.split("\r\n").filter(|l| !l.is_empty()) {
            assert!(physical.len() <= 75, "{}", physical.len());
        }
        let unfolded = unfold(&output).unwrap();
        assert_eq!(unfolded, [line]);
    }

    #[test]
    fn parses_moments_and_durations() {
        let day = rule::parse_date("2027-01-13").unwrap();
        assert_eq!(parse_moment("20270113", false), Some(Moment::Date(day)));
        assert_eq!(
            parse_moment("20270113T093000", false),
            Some(Moment::Local(day, 9, 30))
        );
        assert_eq!(
            parse_moment("20270113T093000Z", false),
            Some(Moment::Utc(day * DAY_MS + 9 * 3_600_000 + 30 * 60_000))
        );
        for bad in [
            "2027011",
            "20271313",
            "20270113T2560",
            "20270113T256000",
            "x",
        ] {
            assert!(parse_moment(bad, false).is_none(), "{bad}");
        }
        assert_eq!(parse_duration("PT1H30M"), Some(90 * 60_000));
        assert_eq!(parse_duration("P1D"), Some(DAY_MS));
        assert_eq!(parse_duration("P2W"), Some(14 * DAY_MS));
        assert_eq!(parse_duration("P1H"), None);
        assert_eq!(parse_duration("-PT15M"), None);
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(offset_text(-18_000), "-0500");
        assert_eq!(offset_text(19_800), "+0530");
    }

    #[test]
    fn rejects_malformed_documents() {
        for bad in [
            "",
            "BEGIN:VEVENT\r\nEND:VEVENT\r\n",
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nEND:VCALENDAR\r\n",
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n",
        ] {
            assert!(parse_calendar(bad).is_err(), "{bad:?}");
        }
        let huge = "X".repeat(MAX_ICS_BYTES + 1);
        assert!(parse_calendar(&huge).is_err());
        let nested = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:A\r\nBEGIN:VALARM\r\nSUMMARY:Alarm\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VTODO\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
        let calendar = parse_calendar(nested).unwrap();
        assert_eq!(calendar.events.len(), 1);
        assert_eq!(calendar.todos, 1);
        assert_eq!(calendar.events[0].text("SUMMARY").as_deref(), Some("A"));
    }
}

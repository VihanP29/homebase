//! The configurable global Quick Capture accelerator. This module validates
//! and persists the preference; the desktop shell registers it with the OS
//! and only saves a change once registration succeeded.

use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::bump_guard;
use crate::{AppError, ErrorCode, Result};

pub const DEFAULT_ACCELERATOR: &str = "CommandOrControl+Shift+Space";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutSetting {
    pub enabled: bool,
    pub accelerator: String,
    pub revision: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortcutUpdate {
    pub enabled: bool,
    pub accelerator: String,
    pub expected_revision: i64,
}

const KEYS: &[&str] = &[
    "Space",
    "Enter",
    "Tab",
    "Backquote",
    "Minus",
    "Equal",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Semicolon",
    "Quote",
    "Comma",
    "Period",
    "Slash",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
];

fn key(token: &str) -> Option<String> {
    let upper = token.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() == 1 && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit()) {
        return Some(upper);
    }
    if let Some(number) = upper.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        if (1..=20).contains(&number) && !upper[1..].starts_with('0') {
            return Some(format!("F{number}"));
        }
    }
    KEYS.iter()
        .find(|name| name.eq_ignore_ascii_case(token))
        .map(|name| (*name).to_owned())
}

/// Parses an accelerator such as `CmdOrCtrl+Shift+Space` into canonical form
/// (`CommandOrControl`, `Control`, `Alt`, `Shift`, then one key). At least one
/// of Command, Control or Alt is required so typing is never intercepted.
pub fn normalize_accelerator(value: &str) -> Result<String> {
    let invalid = || AppError::validation("accelerator");
    if value.len() > 100 {
        return Err(invalid());
    }
    let tokens: Vec<&str> = value.split('+').map(str::trim).collect();
    let (last, modifiers) = tokens.split_last().ok_or_else(invalid)?;
    let key = key(last).ok_or_else(invalid)?;
    let mut flags = [false; 4];
    for token in modifiers {
        let index = match token.to_ascii_lowercase().as_str() {
            "commandorcontrol" | "cmdorctrl" | "commandorctrl" | "cmdorcontrol" | "command"
            | "cmd" | "super" | "meta" => 0,
            "control" | "ctrl" => 1,
            "alt" | "option" => 2,
            "shift" => 3,
            _ => return Err(invalid()),
        };
        if flags[index] {
            return Err(invalid());
        }
        flags[index] = true;
    }
    if !(flags[0] || flags[1] || flags[2]) {
        return Err(invalid());
    }
    let names = ["CommandOrControl", "Control", "Alt", "Shift"];
    let mut parts: Vec<String> = names
        .iter()
        .zip(flags)
        .filter(|(_, on)| *on)
        .map(|(name, _)| (*name).to_owned())
        .collect();
    parts.push(key);
    Ok(parts.join("+"))
}

pub fn read(connection: &Connection) -> Result<ShortcutSetting> {
    let (enabled, accelerator, revision): (i64, String, i64) = connection.query_row(
        "SELECT enabled, accelerator, revision FROM shortcuts WHERE id = 'quick_capture'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    // A damaged value falls back to the default rather than failing startup.
    let accelerator =
        normalize_accelerator(&accelerator).unwrap_or_else(|_| DEFAULT_ACCELERATOR.to_owned());
    Ok(ShortcutSetting {
        enabled: enabled == 1,
        accelerator,
        revision,
    })
}

/// Validates an update without saving it: the shell registers first.
pub fn validate(connection: &Connection, update: &ShortcutUpdate) -> Result<ShortcutSetting> {
    let accelerator = normalize_accelerator(&update.accelerator)?;
    let current = read(connection)?;
    if current.revision != update.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(ShortcutSetting {
        enabled: update.enabled,
        accelerator,
        revision: current.revision,
    })
}

/// Saves a validated update with a revision check. Returns `(saved, changed)`.
pub fn save(
    connection: &mut Connection,
    update: ShortcutUpdate,
    now_ms: i64,
) -> Result<(ShortcutSetting, bool)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let next = validate(&transaction, &update)?;
    let current = read(&transaction)?;
    if current.enabled == next.enabled && current.accelerator == next.accelerator {
        return Ok((current, false));
    }
    bump_guard(current.revision)?;
    transaction.execute(
        "UPDATE shortcuts SET enabled = ?1, accelerator = ?2, updated_at = ?3, revision = revision + 1
         WHERE id = 'quick_capture' AND revision = ?4",
        params![next.enabled as i64, next.accelerator, now_ms, current.revision],
    )?;
    let saved = read(&transaction)?;
    transaction.commit()?;
    Ok((saved, true))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    #[test]
    fn accelerators_are_validated_and_canonical() {
        for (input, expected) in [
            ("CmdOrCtrl+Shift+Space", "CommandOrControl+Shift+Space"),
            ("shift + cmd + k", "CommandOrControl+Shift+K"),
            ("Alt+F12", "Alt+F12"),
            ("Control+Option+1", "Control+Alt+1"),
            ("Command+Period", "CommandOrControl+Period"),
        ] {
            assert_eq!(normalize_accelerator(input).unwrap(), expected);
        }
        for bad in [
            "",
            "Space",
            "Shift+A",
            "Cmd+",
            "Cmd+Shift",
            "Cmd+Cmd+A",
            "Hyper+A",
            "Cmd+F0",
            "Cmd+F21",
            "Cmd+F01",
            "Cmd+AB",
            "Cmd+A+B",
            "Cmd+é",
        ] {
            assert_eq!(
                normalize_accelerator(bad).unwrap_err().field,
                Some("accelerator"),
                "{bad}"
            );
        }
    }

    #[test]
    fn shortcut_preference_is_revision_checked() {
        let (_temp, _profile, mut db) = open();
        let current = read(&db).unwrap();
        assert_eq!(
            current,
            ShortcutSetting {
                enabled: true,
                accelerator: DEFAULT_ACCELERATOR.into(),
                revision: 0
            }
        );
        let update = |enabled, accelerator: &str, revision| ShortcutUpdate {
            enabled,
            accelerator: accelerator.into(),
            expected_revision: revision,
        };
        let (saved, changed) = save(&mut db, update(true, "alt+shift+c", 0), NOW).unwrap();
        assert!(changed);
        assert_eq!(
            (saved.accelerator.as_str(), saved.revision),
            ("Alt+Shift+C", 1)
        );
        assert_eq!(
            save(&mut db, update(false, "Alt+Shift+C", 0), NOW)
                .unwrap_err()
                .code,
            ErrorCode::Conflict
        );
        assert!(
            !save(&mut db, update(true, "Shift+Alt+C", 1), NOW)
                .unwrap()
                .1
        );
        let (off, _) = save(&mut db, update(false, "Alt+Shift+C", 1), NOW).unwrap();
        assert!(!off.enabled);
        db.execute("UPDATE shortcuts SET accelerator = 'garbage'", [])
            .unwrap();
        assert_eq!(read(&db).unwrap().accelerator, DEFAULT_ACCELERATOR);
    }
}

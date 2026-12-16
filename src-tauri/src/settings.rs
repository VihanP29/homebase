use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::{AppError, ErrorCode, Result};

const MAX_REVISION: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub theme: Theme,
    pub record_activity: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(flatten)]
    pub preferences: Preferences,
    pub revision: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsUpdate {
    pub theme: Theme,
    pub record_activity: bool,
    pub expected_revision: u64,
}

pub fn read(connection: &Connection) -> Result<Settings> {
    let (json, schema_version, stored_revision): (String, u32, i64) = connection.query_row(
        "SELECT value_json, schema_version, revision FROM settings WHERE key = 'preferences'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let revision =
        u64::try_from(stored_revision).map_err(|_| AppError::new(ErrorCode::Unexpected))?;
    if schema_version != 1 || revision > MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unexpected));
    }
    Ok(Settings {
        preferences: serde_json::from_str(&json)?,
        revision,
    })
}

pub fn update(connection: &mut Connection, update: SettingsUpdate) -> Result<(Settings, bool)> {
    if update.expected_revision > MAX_REVISION {
        return Err(AppError::validation("expectedRevision"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut settings = read(&transaction)?;
    if settings.revision != update.expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let preferences = Preferences {
        theme: update.theme,
        record_activity: update.record_activity,
    };
    let changed = settings.preferences != preferences;
    if changed {
        if settings.revision == MAX_REVISION {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
        let updated = transaction.execute(
            "UPDATE settings SET value_json = ?1, revision = revision + 1
             WHERE key = 'preferences' AND revision = ?2",
            params![
                serde_json::to_string(&preferences)?,
                settings.revision as i64
            ],
        )?;
        if updated != 1 {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        settings.preferences = preferences;
        settings.revision += 1;
    }
    transaction.commit()?;
    Ok((settings, changed))
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredPreferences {
    theme: Theme,
    record_activity: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    keep_running_in_menu_bar: bool,
}

impl StoredPreferences {
    fn settings(self, revision: u64) -> Settings {
        Settings {
            preferences: Preferences {
                theme: self.theme,
                record_activity: self.record_activity,
            },
            revision,
        }
    }

    fn desktop(self, revision: u64) -> DesktopSettings {
        DesktopSettings {
            keep_running_in_menu_bar: self.keep_running_in_menu_bar,
            revision,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopSettings {
    pub keep_running_in_menu_bar: bool,
    pub revision: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DesktopSettingsUpdate {
    pub keep_running_in_menu_bar: bool,
    pub expected_revision: u64,
}

fn read_stored(connection: &Connection) -> Result<(StoredPreferences, u64)> {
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
    Ok((serde_json::from_str(&json)?, revision))
}

pub fn read(connection: &Connection) -> Result<Settings> {
    let (preferences, revision) = read_stored(connection)?;
    Ok(preferences.settings(revision))
}

pub fn read_desktop(connection: &Connection) -> Result<DesktopSettings> {
    let (preferences, revision) = read_stored(connection)?;
    Ok(preferences.desktop(revision))
}

fn change(
    connection: &mut Connection,
    expected_revision: u64,
    edit: impl FnOnce(&mut StoredPreferences),
) -> Result<(StoredPreferences, u64, bool)> {
    if expected_revision > MAX_REVISION {
        return Err(AppError::validation("expectedRevision"));
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (original, mut revision) = read_stored(&transaction)?;
    if revision != expected_revision {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    let mut preferences = original;
    edit(&mut preferences);
    let changed = original != preferences;
    if changed {
        if revision == MAX_REVISION {
            return Err(AppError::new(ErrorCode::Unavailable));
        }
        let updated = transaction.execute(
            "UPDATE settings SET value_json = ?1, revision = revision + 1
             WHERE key = 'preferences' AND revision = ?2",
            params![serde_json::to_string(&preferences)?, revision as i64],
        )?;
        if updated != 1 {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        revision += 1;
    }
    transaction.commit()?;
    Ok((preferences, revision, changed))
}

pub fn update(connection: &mut Connection, update: SettingsUpdate) -> Result<(Settings, bool)> {
    let (preferences, revision, changed) =
        change(connection, update.expected_revision, |stored| {
            stored.theme = update.theme;
            stored.record_activity = update.record_activity;
        })?;
    Ok((preferences.settings(revision), changed))
}

pub fn update_desktop(
    connection: &mut Connection,
    update: DesktopSettingsUpdate,
) -> Result<(DesktopSettings, bool)> {
    let (preferences, revision, changed) =
        change(connection, update.expected_revision, |stored| {
            stored.keep_running_in_menu_bar = update.keep_running_in_menu_bar;
        })?;
    Ok((preferences.desktop(revision), changed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Profile;

    #[test]
    fn desktop_opt_in_preserves_existing_settings_and_uses_shared_revision() {
        let root = tempfile::tempdir().unwrap();
        let profile = Profile::lock(root.path()).unwrap();
        let mut db = profile.open().unwrap();

        let stored_json: String = db
            .query_row("SELECT value_json FROM settings", [], |row| row.get(0))
            .unwrap();
        assert!(!stored_json.contains("keepRunningInMenuBar"));
        let initial = read_desktop(&db).unwrap();
        assert!(!initial.keep_running_in_menu_bar);

        let (enabled, changed) = update_desktop(
            &mut db,
            DesktopSettingsUpdate {
                keep_running_in_menu_bar: true,
                expected_revision: initial.revision,
            },
        )
        .unwrap();
        assert!(changed && enabled.keep_running_in_menu_bar);
        assert_eq!(
            update(
                &mut db,
                SettingsUpdate {
                    theme: Theme::Dark,
                    record_activity: true,
                    expected_revision: initial.revision,
                },
            )
            .unwrap_err()
            .code,
            ErrorCode::Conflict,
        );
        let (theme, changed) = update(
            &mut db,
            SettingsUpdate {
                theme: Theme::Dark,
                record_activity: true,
                expected_revision: enabled.revision,
            },
        )
        .unwrap();
        assert!(changed);
        assert!(read_desktop(&db).unwrap().keep_running_in_menu_bar);
        assert_eq!(
            serde_json::to_value(theme).unwrap(),
            serde_json::json!({"theme":"dark","recordActivity":true,"revision":2}),
        );
        drop(db);
        let mut db = profile.open().unwrap();
        let saved = read_desktop(&db).unwrap();
        assert!(saved.keep_running_in_menu_bar);
        let (disabled, changed) = update_desktop(
            &mut db,
            DesktopSettingsUpdate {
                keep_running_in_menu_bar: false,
                expected_revision: saved.revision,
            },
        )
        .unwrap();
        assert!(changed && !disabled.keep_running_in_menu_bar);
        assert!(read(&db).unwrap().preferences.record_activity);
    }
}

pub mod activity;
pub mod boards;
pub mod calendar;
pub mod capture;
pub mod db;
pub mod explore;
pub mod finance;
pub mod goals;
pub mod journal;
pub mod layout;
pub mod learning;
pub mod library;
pub mod money;
pub mod planner;
pub mod portable_export;
pub mod projects;
pub mod recommend;
pub mod recovery;
pub mod recurrence;
pub mod reminders;
pub mod resources;
pub mod reviews;
pub mod schedule;
pub mod search;
pub mod settings;
pub mod shopping;
pub mod tags;
pub mod tasks;
pub mod time;
pub mod timeline;
pub mod utilities;
pub mod weather;
pub mod workspace;

use serde::Serialize;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Validation,
    NotFound,
    Conflict,
    Permission,
    Unavailable,
    Unexpected,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct AppError {
    pub code: ErrorCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<&'static str>,
    pub retryable: bool,
}

impl AppError {
    pub const fn new(code: ErrorCode) -> Self {
        Self {
            code,
            field: None,
            retryable: false,
        }
    }

    pub const fn busy() -> Self {
        Self {
            retryable: true,
            ..Self::new(ErrorCode::Unavailable)
        }
    }

    pub const fn validation(field: &'static str) -> Self {
        Self {
            field: Some(field),
            ..Self::new(ErrorCode::Validation)
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}", self.code)
    }
}

impl std::error::Error for AppError {}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode as Sqlite;
        match error {
            rusqlite::Error::SqliteFailure(inner, _) => match inner.code {
                Sqlite::DatabaseBusy | Sqlite::DatabaseLocked => Self::busy(),
                Sqlite::ReadOnly
                | Sqlite::DiskFull
                | Sqlite::CannotOpen
                | Sqlite::SystemIoFailure => Self::new(ErrorCode::Unavailable),
                _ => Self::new(ErrorCode::Unexpected),
            },
            _ => Self::new(ErrorCode::Unexpected),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(_: std::io::Error) -> Self {
        Self::new(ErrorCode::Unavailable)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(_: serde_json::Error) -> Self {
        Self::new(ErrorCode::Unexpected)
    }
}

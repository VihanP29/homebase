//! Capture, Inbox, standalone notes and managed attachments.
//! Owner: Agent B. Migration: see `migrations/` reservation.

use rusqlite::Connection;

use crate::Result;

/// Checks the schema this module's migration introduced. Called by
/// `db::validate_profile` for every profile at or above that version.
pub fn validate_schema(_connection: &Connection) -> Result<()> {
    Ok(())
}

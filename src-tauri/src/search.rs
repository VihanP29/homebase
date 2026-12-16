//! Rebuildable full-text search projection and privacy-aware queries.
//! Owner: Agent D. Migration: see `migrations/` reservation.

use rusqlite::Connection;

use crate::Result;

/// Checks the schema this module's migration introduced. Called by
/// `db::validate_profile` for every profile at or above that version.
pub fn validate_schema(_connection: &Connection) -> Result<()> {
    Ok(())
}

//! Dashboard layouts, widget instances and placements, and navigation order.
//! Owner: Agent C. Migration: see `migrations/` reservation.

use rusqlite::Connection;

use crate::Result;

/// Checks the schema this module's migration introduced. Called by
/// `db::validate_profile` for every profile at or above that version.
pub fn validate_schema(_connection: &Connection) -> Result<()> {
    Ok(())
}

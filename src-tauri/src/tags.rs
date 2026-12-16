//! Shared tags (lead-owned contract). Tags are case-insensitively unique by a
//! normalized name. Entity joins (`task_tags`, `inbox_item_tags`) belong to the
//! owning modules and reference `tags(id)`.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use uuid::Uuid;

use crate::{AppError, Result};

pub const MAX_TAG_CHARS: usize = 60;
pub const MAX_TAGS_PER_ITEM: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    pub name: String,
}

/// Trims, collapses internal whitespace and checks length. Returns the display
/// name and the normalized (Unicode lowercase) key.
pub fn normalize(name: &str) -> Result<(String, String)> {
    let display = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = display.chars().count();
    if count == 0 || count > MAX_TAG_CHARS || display.contains(',') {
        return Err(AppError::validation("tags"));
    }
    let key = display.to_lowercase();
    Ok((display, key))
}

/// Validates a requested tag set: normalized, deduplicated, bounded.
pub fn normalize_set(names: &[String]) -> Result<Vec<(String, String)>> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for name in names {
        let (display, key) = normalize(name)?;
        if seen.insert(key.clone()) {
            out.push((display, key));
        }
    }
    if out.len() > MAX_TAGS_PER_ITEM {
        return Err(AppError::validation("tags"));
    }
    Ok(out)
}

/// Returns the existing tag for a name or creates it inside the caller's
/// transaction. The first spelling is kept as the display name.
pub fn ensure(transaction: &Transaction<'_>, name: &str, now_ms: i64) -> Result<Tag> {
    let (display, key) = normalize(name)?;
    if let Some(tag) = find(transaction, &key)? {
        return Ok(tag);
    }
    let id = Uuid::new_v4().to_string();
    transaction.execute(
        "INSERT INTO tags (id, name, normalized_name, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, display, key, now_ms],
    )?;
    Ok(Tag { id, name: display })
}

fn find(connection: &Connection, key: &str) -> Result<Option<Tag>> {
    Ok(connection
        .query_row(
            "SELECT id, name FROM tags WHERE normalized_name = ?1",
            [key],
            |row| {
                Ok(Tag {
                    id: row.get(0)?,
                    name: row.get(1)?,
                })
            },
        )
        .optional()?)
}

/// All tags, alphabetically by normalized name.
pub fn list(connection: &Connection) -> Result<Vec<Tag>> {
    let mut statement = connection.prepare("SELECT id, name FROM tags ORDER BY normalized_name")?;
    let tags = statement
        .query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(tags)
}

pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare("SELECT id, name, normalized_name, created_at FROM tags LIMIT 0")?;
    connection.prepare("SELECT area_id FROM activity_events LIMIT 0")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Profile;

    #[test]
    fn tags_are_normalized_and_case_insensitively_unique() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        assert_eq!(
            normalize("  Deep   Work ").unwrap(),
            ("Deep Work".into(), "deep work".into())
        );
        assert!(normalize("   ").is_err());
        assert!(normalize("a,b").is_err());
        assert!(normalize(&"x".repeat(61)).is_err());
        assert_eq!(
            normalize_set(&["Étude".into(), "ÉTUDE".into()])
                .unwrap()
                .len(),
            1
        );
        let transaction = db.transaction().unwrap();
        let first = ensure(&transaction, "Errands", 1).unwrap();
        let again = ensure(&transaction, " errands ", 2).unwrap();
        transaction.commit().unwrap();
        assert_eq!(first, again);
        assert_eq!(list(&db).unwrap(), vec![first]);
    }
}

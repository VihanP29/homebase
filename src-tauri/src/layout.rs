//! Dashboard layouts, widget instances and breakpoint placements, and
//! navigation order. Owner: Agent C. Migration: `007_layout.sql`.
//!
//! The dashboard is edited as a staged draft (ADR-020/024): the client sends
//! the whole draft on Done and this module validates bounds and non-overlap
//! for every breakpoint, checks the expected revision and replaces the
//! layout's instances and placements in one transaction. Validation is
//! type-agnostic so unknown or newly registered widget types round-trip
//! unchanged; per-type sizes and configuration schemas are enforced by the
//! frontend registry decoders.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{AppError, ErrorCode, Result};

const MAX_REVISION: i64 = 9_007_199_254_740_991;
pub const DEFAULT_LAYOUT_ID: &str = "00000000-0000-4000-8000-000000000101";
pub const WIDE_COLUMNS: u32 = 12;
pub const COMPACT_COLUMNS: u32 = 6;
pub const MAX_ROWS: u32 = 400;
pub const MAX_HEIGHT: u32 = 24;
pub const MAX_WIDGETS: usize = 40;
pub const MAX_CONFIG_BYTES: usize = 16_384;
pub const MAX_CONFIG_VERSION: u32 = 1000;

/// Built-in workspace routes that may appear in the sidebar (`routes.ts`).
pub const NAVIGATION_KEYS: &[&str] = &[
    "home",
    "inbox",
    "tasks",
    "planner",
    "calendar",
    "projects",
    "boards",
    "library",
    "learning",
    "explore",
    "free-time",
    "journal",
    "timeline",
    "weekly-reset",
    "goals",
    "finances",
    "shopping",
    "notes",
    "settings",
];
/// Routes that must stay reachable from the sidebar.
pub const ALWAYS_VISIBLE: &[&str] = &["home", "settings"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placements {
    pub wide: Placement,
    /// Absent until the user arranges the compact width; the client derives
    /// it from `wide` meanwhile. Either every widget has one or none does.
    #[serde(default)]
    pub compact: Option<Placement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Widget {
    pub id: String,
    pub type_id: String,
    pub config_version: u32,
    pub config: Value,
    pub collapsed: bool,
    pub pinned: bool,
    pub placements: Placements,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub id: String,
    pub name: String,
    pub revision: i64,
    pub widgets: Vec<Widget>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayoutDraft {
    pub layout_id: String,
    pub expected_revision: i64,
    pub widgets: Vec<Widget>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayoutReset {
    pub layout_id: String,
    pub expected_revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationItem {
    pub key: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Navigation {
    pub items: Vec<NavigationItem>,
}

fn placement(x: u32, y: u32, w: u32, h: u32) -> Placements {
    Placements {
        wide: Placement { x, y, w, h },
        compact: None,
    }
}

/// The structural default dashboard. Must match the seed in `007_layout.sql`.
pub fn default_widgets() -> Vec<Widget> {
    let widget = |n: u32, type_id: &str, version: u32, config: Value, at: Placements| Widget {
        id: format!("00000000-0000-4000-8000-{:012}", 110 + n),
        type_id: type_id.into(),
        config_version: version,
        config,
        collapsed: false,
        pinned: false,
        placements: at,
    };
    vec![
        widget(
            1,
            "today-focus",
            1,
            json!({"title": "Today focus", "limit": 8}),
            placement(0, 0, 5, 8),
        ),
        widget(
            2,
            "priority-tasks",
            1,
            json!({"title": "Priority tasks", "limit": 6}),
            placement(5, 0, 4, 8),
        ),
        widget(
            3,
            "quick-links",
            1,
            json!({"title": "Quick links", "links": []}),
            placement(9, 0, 3, 8),
        ),
        widget(
            4,
            "upcoming-deadlines",
            1,
            json!({"title": "Upcoming deadlines", "days": 14, "limit": 8, "includeOverdue": true}),
            placement(0, 8, 6, 7),
        ),
        widget(
            5,
            "tasks",
            2,
            json!({"title": "Open tasks", "scope": {"kind": "all"}, "filter": "open", "limit": 8, "showCompleted": false}),
            placement(6, 8, 6, 7),
        ),
    ]
}

fn uuid(value: &str, field: &'static str) -> Result<()> {
    match Uuid::parse_str(value) {
        Ok(id) if id.hyphenated().to_string() == value => Ok(()),
        _ => Err(AppError::validation(field)),
    }
}

fn valid_type_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

fn in_bounds(placement: &Placement, columns: u32) -> bool {
    placement.w >= 1
        && placement.h >= 1
        && placement.h <= MAX_HEIGHT
        && placement
            .x
            .checked_add(placement.w)
            .is_some_and(|end| end <= columns)
        && placement
            .y
            .checked_add(placement.h)
            .is_some_and(|end| end <= MAX_ROWS)
}

fn overlaps(a: &Placement, b: &Placement) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn no_overlap<'a>(placements: impl Iterator<Item = &'a Placement>) -> bool {
    let all: Vec<_> = placements.collect();
    all.iter()
        .enumerate()
        .all(|(index, a)| all[index + 1..].iter().all(|b| !overlaps(a, b)))
}

/// Serializes a widget configuration, enforcing that it is a bounded object.
fn config_json(config: &Value) -> Result<String> {
    if !config.is_object() {
        return Err(AppError::validation("config"));
    }
    let json = serde_json::to_string(config).map_err(|_| AppError::validation("config"))?;
    if json.len() > MAX_CONFIG_BYTES {
        return Err(AppError::validation("config"));
    }
    Ok(json)
}

/// Validates a complete draft: identities, types, bounded configs, and bounds
/// and non-overlap for each breakpoint. Pure, so it runs before any write.
pub fn validate_widgets(widgets: &[Widget]) -> Result<()> {
    if widgets.len() > MAX_WIDGETS {
        return Err(AppError::validation("widgets"));
    }
    let mut ids = HashSet::new();
    for widget in widgets {
        uuid(&widget.id, "id")?;
        if !ids.insert(widget.id.as_str()) {
            return Err(AppError::validation("id"));
        }
        if !valid_type_id(&widget.type_id) {
            return Err(AppError::validation("typeId"));
        }
        if widget.config_version > MAX_CONFIG_VERSION {
            return Err(AppError::validation("configVersion"));
        }
        config_json(&widget.config)?;
        if !in_bounds(&widget.placements.wide, WIDE_COLUMNS) {
            return Err(AppError::validation("placements"));
        }
        if let Some(compact) = &widget.placements.compact {
            if !in_bounds(compact, COMPACT_COLUMNS) {
                return Err(AppError::validation("placements"));
            }
        }
    }
    let compact = widgets
        .iter()
        .filter(|widget| widget.placements.compact.is_some())
        .count();
    if compact != 0 && compact != widgets.len() {
        return Err(AppError::validation("placements"));
    }
    if !no_overlap(widgets.iter().map(|widget| &widget.placements.wide))
        || !no_overlap(widgets.iter().filter_map(|w| w.placements.compact.as_ref()))
    {
        return Err(AppError::validation("placements"));
    }
    Ok(())
}

fn check_revision(value: i64) -> Result<()> {
    if (0..=MAX_REVISION).contains(&value) {
        Ok(())
    } else {
        Err(AppError::validation("expectedRevision"))
    }
}

/// Checks the schema this module's migration introduced. Called by
/// `db::validate_profile` for every profile at or above that version.
pub fn validate_schema(connection: &Connection) -> Result<()> {
    connection.prepare(
        "SELECT id, name, is_active, revision, created_at, updated_at
         FROM dashboard_layouts LIMIT 0",
    )?;
    connection.prepare(
        "SELECT id, layout_id, type_id, config_json, config_version, collapsed, pinned,
                sort_order, created_at, updated_at FROM widget_instances LIMIT 0",
    )?;
    connection.prepare(
        "SELECT instance_id, breakpoint, grid_x, grid_y, grid_w, grid_h
         FROM widget_placements LIMIT 0",
    )?;
    connection.prepare(
        "SELECT destination_key, position, hidden, updated_at FROM navigation_items LIMIT 0",
    )?;
    let active: i64 = connection.query_row(
        "SELECT count(*) FROM dashboard_layouts WHERE is_active = 1",
        [],
        |row| row.get(0),
    )?;
    if active != 1 {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    Ok(())
}

fn read_layout(connection: &Connection, id: &str) -> Result<Option<Layout>> {
    let Some((name, revision)) = connection
        .query_row(
            "SELECT name, revision FROM dashboard_layouts WHERE id = ?1",
            [id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let mut geometry: HashMap<String, Placements> = HashMap::new();
    {
        let mut statement = connection.prepare(
            "SELECT p.instance_id, p.breakpoint, p.grid_x, p.grid_y, p.grid_w, p.grid_h
             FROM widget_placements p JOIN widget_instances i ON i.id = p.instance_id
             WHERE i.layout_id = ?1",
        )?;
        let mut rows = statement.query([id])?;
        let mut compact: HashMap<String, Placement> = HashMap::new();
        while let Some(row) = rows.next()? {
            let instance: String = row.get(0)?;
            let breakpoint: String = row.get(1)?;
            let value = Placement {
                x: row.get(2)?,
                y: row.get(3)?,
                w: row.get(4)?,
                h: row.get(5)?,
            };
            match breakpoint.as_str() {
                "wide" => {
                    geometry.insert(
                        instance,
                        Placements {
                            wide: value,
                            compact: None,
                        },
                    );
                }
                "compact" => {
                    compact.insert(instance, value);
                }
                _ => return Err(AppError::new(ErrorCode::Unexpected)),
            }
        }
        for (instance, value) in compact {
            geometry
                .get_mut(&instance)
                .ok_or(AppError::new(ErrorCode::Unexpected))?
                .compact = Some(value);
        }
    }
    let mut statement = connection.prepare(
        "SELECT id, type_id, config_json, config_version, collapsed, pinned
         FROM widget_instances WHERE layout_id = ?1 ORDER BY sort_order",
    )?;
    let mut rows = statement.query([id])?;
    let mut widgets = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let config: String = row.get(2)?;
        let placements = geometry
            .remove(&id)
            .ok_or(AppError::new(ErrorCode::Unexpected))?;
        widgets.push(Widget {
            id,
            type_id: row.get(1)?,
            config: serde_json::from_str(&config)?,
            config_version: row.get(3)?,
            collapsed: row.get(4)?,
            pinned: row.get(5)?,
            placements,
        });
    }
    Ok(Some(Layout {
        id: id.to_owned(),
        name,
        revision,
        widgets,
    }))
}

/// Reads the active dashboard layout with every instance, in display order.
pub fn active(connection: &Connection) -> Result<Layout> {
    let id: String = connection
        .query_row(
            "SELECT id FROM dashboard_layouts WHERE is_active = 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    read_layout(connection, &id)?.ok_or(AppError::new(ErrorCode::NotFound))
}

/// Replaces a layout's instances and placements. Preserves creation times of
/// instances that remain. The caller owns the transaction.
fn replace(
    transaction: &Transaction<'_>,
    layout_id: &str,
    widgets: &[Widget],
    now_ms: i64,
) -> Result<()> {
    let mut created = HashMap::new();
    {
        let mut statement = transaction.prepare(
            "SELECT id, layout_id, created_at FROM widget_instances WHERE id IN
             (SELECT value FROM json_each(?1))",
        )?;
        let ids = serde_json::to_string(&widgets.iter().map(|w| &w.id).collect::<Vec<_>>())?;
        let mut rows = statement.query([ids])?;
        while let Some(row) = rows.next()? {
            let owner: String = row.get(1)?;
            if owner != layout_id {
                // An instance belongs to exactly one layout.
                return Err(AppError::validation("id"));
            }
            created.insert(row.get::<_, String>(0)?, row.get::<_, i64>(2)?);
        }
    }
    transaction.execute(
        "DELETE FROM widget_instances WHERE layout_id = ?1",
        [layout_id],
    )?;
    let mut instance = transaction.prepare(
        "INSERT INTO widget_instances (id, layout_id, type_id, config_json, config_version,
             collapsed, pinned, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    let mut geometry = transaction.prepare(
        "INSERT INTO widget_placements (instance_id, breakpoint, grid_x, grid_y, grid_w, grid_h)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (order, widget) in widgets.iter().enumerate() {
        instance.execute(params![
            widget.id,
            layout_id,
            widget.type_id,
            config_json(&widget.config)?,
            widget.config_version,
            widget.collapsed,
            widget.pinned,
            order as i64,
            created.get(&widget.id).copied().unwrap_or(now_ms),
            now_ms,
        ])?;
        let breakpoints = [
            ("wide", Some(widget.placements.wide)),
            ("compact", widget.placements.compact),
        ];
        for (key, value) in breakpoints {
            if let Some(p) = value {
                geometry.execute(params![widget.id, key, p.x, p.y, p.w, p.h])?;
            }
        }
    }
    Ok(())
}

fn bump(transaction: &Transaction<'_>, layout_id: &str, expected: i64, now_ms: i64) -> Result<()> {
    if expected == MAX_REVISION {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let updated = transaction.execute(
        "UPDATE dashboard_layouts SET revision = revision + 1, updated_at = ?3
         WHERE id = ?1 AND revision = ?2",
        params![layout_id, expected, now_ms],
    )?;
    if updated == 1 {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::Conflict))
    }
}

fn current(transaction: &Transaction<'_>, layout_id: &str, expected: i64) -> Result<Layout> {
    let layout = read_layout(transaction, layout_id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
    if layout.revision != expected {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(layout)
}

/// Commits a full dashboard draft atomically. Returns the saved layout and
/// whether anything changed (an identical draft does not bump the revision).
pub fn save(
    connection: &mut Connection,
    draft: LayoutDraft,
    now_ms: i64,
) -> Result<(Layout, bool)> {
    uuid(&draft.layout_id, "layoutId")?;
    check_revision(draft.expected_revision)?;
    validate_widgets(&draft.widgets)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing = current(&transaction, &draft.layout_id, draft.expected_revision)?;
    // Compare canonical configs so key order cannot register as a change.
    let canonical: Vec<Widget> = draft
        .widgets
        .iter()
        .map(|widget| {
            Ok(Widget {
                config: serde_json::from_str(&config_json(&widget.config)?)?,
                ..widget.clone()
            })
        })
        .collect::<Result<_>>()?;
    if existing.widgets == canonical {
        return Ok((existing, false));
    }
    replace(&transaction, &draft.layout_id, &canonical, now_ms)?;
    bump(
        &transaction,
        &draft.layout_id,
        draft.expected_revision,
        now_ms,
    )?;
    let saved =
        read_layout(&transaction, &draft.layout_id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok((saved, true))
}

/// Restores the default widgets and arrangement. Only layout rows change;
/// tasks and every other domain record are untouched.
pub fn reset(connection: &mut Connection, reset: LayoutReset, now_ms: i64) -> Result<Layout> {
    uuid(&reset.layout_id, "layoutId")?;
    check_revision(reset.expected_revision)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    current(&transaction, &reset.layout_id, reset.expected_revision)?;
    let defaults = default_widgets();
    validate_widgets(&defaults)?;
    // Default instance IDs are fixed; another layout must not hold them.
    replace(&transaction, &reset.layout_id, &defaults, now_ms)?;
    bump(
        &transaction,
        &reset.layout_id,
        reset.expected_revision,
        now_ms,
    )?;
    let saved =
        read_layout(&transaction, &reset.layout_id)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    transaction.commit()?;
    Ok(saved)
}

/// Saved sidebar order. Keys no longer in the allowlist are skipped; routes
/// never saved are appended by the client in their declared order.
pub fn navigation(connection: &Connection) -> Result<Navigation> {
    let mut statement = connection
        .prepare("SELECT destination_key, hidden FROM navigation_items ORDER BY position")?;
    let items = statement
        .query_map([], |row| {
            Ok(NavigationItem {
                key: row.get(0)?,
                hidden: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|item| NAVIGATION_KEYS.contains(&item.key.as_str()))
        .collect();
    Ok(Navigation { items })
}

pub fn validate_navigation(navigation: &Navigation) -> Result<()> {
    let mut seen = HashSet::new();
    for item in &navigation.items {
        if !NAVIGATION_KEYS.contains(&item.key.as_str()) || !seen.insert(item.key.as_str()) {
            return Err(AppError::validation("key"));
        }
        if item.hidden && ALWAYS_VISIBLE.contains(&item.key.as_str()) {
            return Err(AppError::validation("hidden"));
        }
    }
    Ok(())
}

/// Replaces the saved sidebar order. Returns whether anything changed.
pub fn save_navigation(
    connection: &mut Connection,
    navigation: Navigation,
    now_ms: i64,
) -> Result<(Navigation, bool)> {
    validate_navigation(&navigation)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if self::navigation(&transaction)? == navigation {
        return Ok((navigation, false));
    }
    transaction.execute("DELETE FROM navigation_items", [])?;
    {
        let mut insert = transaction.prepare(
            "INSERT INTO navigation_items (destination_key, position, hidden, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (position, item) in navigation.items.iter().enumerate() {
            insert.execute(params![item.key, position as i64, item.hidden, now_ms])?;
        }
    }
    let saved = self::navigation(&transaction)?;
    transaction.commit()?;
    Ok((saved, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Profile;

    const NOW: i64 = 1_800_000_000_000;

    fn open(temp: &tempfile::TempDir) -> (Profile, Connection) {
        let profile = Profile::lock(temp.path()).unwrap();
        let db = profile.open().unwrap();
        (profile, db)
    }

    fn id() -> String {
        Uuid::new_v4().to_string()
    }

    fn draft(layout: &Layout, widgets: Vec<Widget>) -> LayoutDraft {
        LayoutDraft {
            layout_id: layout.id.clone(),
            expected_revision: layout.revision,
            widgets,
        }
    }

    fn widget(type_id: &str, wide: Placement) -> Widget {
        Widget {
            id: id(),
            type_id: type_id.into(),
            config_version: 1,
            config: json!({"title": "List"}),
            collapsed: false,
            pinned: false,
            placements: Placements {
                wide,
                compact: None,
            },
        }
    }

    fn at(x: u32, y: u32, w: u32, h: u32) -> Placement {
        Placement { x, y, w, h }
    }

    fn count(db: &Connection, sql: &str) -> i64 {
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn fresh_profile_has_the_default_layout_and_valid_schema() {
        let temp = tempfile::tempdir().unwrap();
        let (_profile, db) = open(&temp);
        let layout = active(&db).unwrap();
        assert_eq!(layout.id, DEFAULT_LAYOUT_ID);
        assert_eq!(layout.revision, 0);
        assert_eq!(layout.widgets, default_widgets());
        validate_widgets(&layout.widgets).unwrap();
        validate_schema(&db).unwrap();
        assert!(navigation(&db).unwrap().items.is_empty());
    }

    #[test]
    fn layout_contract_matches_shared_fixture() {
        let fixtures: Value =
            serde_json::from_str(include_str!("../../contracts/fixtures/layout.json")).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let (_profile, mut db) = open(&temp);
        assert_eq!(
            serde_json::to_value(active(&db).unwrap()).unwrap(),
            fixtures["defaultLayout"]
        );
        let draft: LayoutDraft = serde_json::from_value(fixtures["draft"].clone()).unwrap();
        let (saved, changed) = save(&mut db, draft, NOW).unwrap();
        assert!(changed);
        assert_eq!(
            serde_json::to_value(saved).unwrap(),
            fixtures["savedLayout"]
        );
        for invalid in fixtures["invalidDrafts"].as_array().unwrap() {
            let mut value = fixtures["draft"].clone();
            value["expectedRevision"] = json!(1);
            for (key, patch) in invalid.as_object().unwrap() {
                if key == "widget" {
                    for (field, v) in patch.as_object().unwrap() {
                        value["widgets"][0][field] = v.clone();
                    }
                } else {
                    value[key] = patch.clone();
                }
            }
            let outcome = serde_json::from_value::<LayoutDraft>(value)
                .map_err(|_| ErrorCode::Validation)
                .and_then(|draft| save(&mut db, draft, NOW).map_err(|error| error.code));
            assert_eq!(outcome.unwrap_err(), ErrorCode::Validation, "{invalid}");
        }
        let navigation: Navigation =
            serde_json::from_value(fixtures["navigation"].clone()).unwrap();
        let (saved, _) = save_navigation(&mut db, navigation, NOW).unwrap();
        assert_eq!(serde_json::to_value(saved).unwrap(), fixtures["navigation"]);
    }

    #[test]
    fn draft_validation_rejects_bounds_overlap_and_oversized_configs() {
        let ok = vec![
            widget("tasks", at(0, 0, 6, 4)),
            widget("tasks", at(6, 0, 6, 4)),
        ];
        validate_widgets(&ok).unwrap();
        let reject = |widgets: Vec<Widget>, field: &str| {
            assert_eq!(validate_widgets(&widgets).unwrap_err().field, Some(field));
        };
        reject(vec![widget("tasks", at(7, 0, 6, 4))], "placements");
        reject(vec![widget("tasks", at(0, 0, 0, 4))], "placements");
        reject(vec![widget("tasks", at(0, 0, 4, 25))], "placements");
        reject(vec![widget("tasks", at(0, 398, 4, 3))], "placements");
        reject(vec![widget("tasks", at(u32::MAX, 0, 2, 2))], "placements");
        reject(
            vec![
                widget("tasks", at(0, 0, 6, 4)),
                widget("tasks", at(5, 3, 2, 2)),
            ],
            "placements",
        );
        // Compact geometry is validated separately and is all-or-none.
        let mut compact = ok.clone();
        compact[0].placements.compact = Some(at(0, 0, 6, 4));
        reject(compact.clone(), "placements");
        compact[1].placements.compact = Some(at(0, 2, 6, 4));
        reject(compact.clone(), "placements");
        compact[1].placements.compact = Some(at(0, 4, 6, 4));
        validate_widgets(&compact).unwrap();
        compact[1].placements.compact = Some(at(1, 4, 6, 4));
        reject(compact, "placements");

        let mut duplicate = ok.clone();
        duplicate[1].id = duplicate[0].id.clone();
        reject(duplicate, "id");
        let mut bad_id = ok.clone();
        bad_id[0].id = "not-a-uuid".into();
        reject(bad_id, "id");
        let mut upper = ok.clone();
        upper[0].id = upper[0].id.to_uppercase();
        reject(upper, "id");
        for bad in ["", "Tasks", "9lives", "a b", &"x".repeat(65)] {
            let mut typed = ok.clone();
            typed[0].type_id = bad.into();
            reject(typed, "typeId");
        }
        let mut big = ok.clone();
        big[0].config = json!({"title": "x".repeat(MAX_CONFIG_BYTES)});
        reject(big, "config");
        let mut array = ok.clone();
        array[0].config = json!(["title"]);
        reject(array, "config");
        let mut version = ok.clone();
        version[0].config_version = MAX_CONFIG_VERSION + 1;
        reject(version, "configVersion");
        let many: Vec<_> = (0..=MAX_WIDGETS as u32)
            .map(|n| widget("tasks", at(0, n * 2, 1, 1)))
            .collect();
        reject(many, "widgets");
    }

    #[test]
    fn save_round_trips_unknown_types_and_checks_revision() {
        let temp = tempfile::tempdir().unwrap();
        let (profile, mut db) = open(&temp);
        let layout = active(&db).unwrap();
        let mut widgets = layout.widgets.clone();
        let future = Widget {
            config_version: 7,
            config: json!({"b": [1, {"nested": true}], "a": "kept"}),
            ..widget("weather-v9", at(0, 20, 3, 3))
        };
        widgets.push(future.clone());
        widgets[0].collapsed = true;
        widgets[1].pinned = true;
        widgets[2].placements.wide = at(9, 0, 3, 6);
        let (saved, changed) = save(&mut db, draft(&layout, widgets.clone()), NOW).unwrap();
        assert!(changed);
        assert_eq!(saved.revision, 1);
        assert_eq!(saved.widgets, widgets);

        // Same draft again is a no-op that keeps the revision.
        let (same, changed) = save(&mut db, draft(&saved, widgets.clone()), NOW).unwrap();
        assert!(!changed);
        assert_eq!(same.revision, 1);

        // Stale revision conflicts and changes nothing.
        let stale = save(&mut db, draft(&layout, default_widgets()), NOW).unwrap_err();
        assert_eq!(stale.code, ErrorCode::Conflict);
        let mut missing = draft(&saved, vec![]);
        missing.layout_id = id();
        assert_eq!(
            save(&mut db, missing, NOW).unwrap_err().code,
            ErrorCode::NotFound
        );
        drop(db);

        // Persisted across reopen, unknown type and config preserved verbatim.
        let db = profile.open().unwrap();
        let reopened = active(&db).unwrap();
        assert_eq!(reopened, saved);
        assert_eq!(reopened.widgets.last().unwrap(), &future);
        // Removing a widget removes only its instance and placements.
        assert_eq!(count(&db, "SELECT count(*) FROM widget_placements"), 6);
    }

    #[test]
    fn failed_save_rolls_back_every_change() {
        let temp = tempfile::tempdir().unwrap();
        let (_profile, mut db) = open(&temp);
        let layout = active(&db).unwrap();
        let mut widgets = vec![
            widget("tasks", at(0, 0, 4, 4)),
            widget("tasks", at(4, 0, 4, 4)),
        ];
        let failing = widgets[1].id.clone();
        db.execute_batch(&format!(
            "CREATE TEMP TRIGGER fail_placement BEFORE INSERT ON main.widget_placements
             WHEN NEW.instance_id = '{failing}' BEGIN SELECT RAISE(ABORT, 'injected'); END;"
        ))
        .unwrap();
        assert!(save(&mut db, draft(&layout, widgets.clone()), NOW).is_err());
        assert_eq!(active(&db).unwrap(), layout);
        assert_eq!(count(&db, "SELECT count(*) FROM widget_instances"), 5);
        db.execute_batch("DROP TRIGGER fail_placement").unwrap();
        // The retained draft can be retried with the same revision.
        widgets[0].collapsed = true;
        let (saved, _) = save(&mut db, draft(&layout, widgets.clone()), NOW).unwrap();
        assert_eq!(saved.widgets, widgets);
    }

    #[test]
    fn instances_cannot_move_between_layouts() {
        let temp = tempfile::tempdir().unwrap();
        let (_profile, mut db) = open(&temp);
        db.execute(
            "INSERT INTO dashboard_layouts (id, name, is_active, created_at, updated_at)
             VALUES ('00000000-0000-4000-8000-000000000199', 'Spare', 0, 0, 0)",
            [],
        )
        .unwrap();
        let spare = read_layout(&db, "00000000-0000-4000-8000-000000000199")
            .unwrap()
            .unwrap();
        let stolen = active(&db).unwrap().widgets[..1].to_vec();
        let error = save(&mut db, draft(&spare, stolen), NOW).unwrap_err();
        assert_eq!(error.field, Some("id"));
        assert_eq!(active(&db).unwrap().widgets, default_widgets());
    }

    #[test]
    fn reset_restores_defaults_without_touching_tasks() {
        let temp = tempfile::tempdir().unwrap();
        let (_profile, mut db) = open(&temp);
        let (task, _) = crate::tasks::create(
            &mut db,
            serde_json::from_value::<crate::tasks::NewTask>(
                json!({"id": id(), "title": "Keep me"}),
            )
            .unwrap(),
            NOW,
        )
        .unwrap();
        let layout = active(&db).unwrap();
        let (saved, _) = save(
            &mut db,
            draft(&layout, vec![widget("tasks", at(0, 0, 3, 3))]),
            NOW,
        )
        .unwrap();
        let stale = reset(
            &mut db,
            LayoutReset {
                layout_id: layout.id.clone(),
                expected_revision: 0,
            },
            NOW,
        )
        .unwrap_err();
        assert_eq!(stale.code, ErrorCode::Conflict);
        let restored = reset(
            &mut db,
            LayoutReset {
                layout_id: layout.id.clone(),
                expected_revision: saved.revision,
            },
            NOW,
        )
        .unwrap();
        assert_eq!(restored.widgets, default_widgets());
        assert_eq!(restored.revision, saved.revision + 1);
        let tasks = crate::tasks::overview(&db).unwrap().tasks;
        assert_eq!(tasks, vec![task]);
    }

    #[test]
    fn navigation_is_allowlisted_and_keeps_home_and_settings_visible() {
        let temp = tempfile::tempdir().unwrap();
        let (profile, mut db) = open(&temp);
        let item = |key: &str, hidden: bool| NavigationItem {
            key: key.into(),
            hidden,
        };
        let order = Navigation {
            items: vec![
                item("tasks", false),
                item("home", false),
                item("notes", true),
                item("settings", false),
            ],
        };
        let (saved, changed) = save_navigation(&mut db, order.clone(), NOW).unwrap();
        assert!(changed);
        assert_eq!(saved, order);
        assert!(!save_navigation(&mut db, order.clone(), NOW).unwrap().1);
        for bad in [
            vec![item("not-a-route", false)],
            vec![item("gallery", false)],
            vec![item("tasks", false), item("tasks", true)],
            vec![item("home", true)],
            vec![item("settings", true)],
        ] {
            let error = save_navigation(&mut db, Navigation { items: bad }, NOW).unwrap_err();
            assert_eq!(error.code, ErrorCode::Validation);
        }
        // A key dropped from the allowlist later is skipped, not an error.
        db.execute(
            "INSERT INTO navigation_items (destination_key, position, hidden, updated_at)
             VALUES ('retired', 99, 0, 0)",
            [],
        )
        .unwrap();
        drop(db);
        let db = profile.open().unwrap();
        assert_eq!(navigation(&db).unwrap(), order);
        // SQL also refuses hiding Home.
        assert!(db
            .execute(
                "UPDATE navigation_items SET hidden = 1 WHERE destination_key = 'home'",
                []
            )
            .is_err());
    }

    #[test]
    fn schema_enforces_placement_and_config_bounds() {
        let temp = tempfile::tempdir().unwrap();
        let (_profile, db) = open(&temp);
        let instance = "00000000-0000-4000-8000-000000000111";
        for sql in [
            format!("UPDATE widget_placements SET grid_x = 8 WHERE instance_id = '{instance}'"),
            format!("UPDATE widget_placements SET grid_h = 0 WHERE instance_id = '{instance}'"),
            format!("INSERT INTO widget_placements VALUES ('{instance}', 'compact', 2, 0, 5, 2)"),
            format!("INSERT INTO widget_placements VALUES ('{instance}', 'huge', 0, 0, 1, 1)"),
            format!("UPDATE widget_placements SET grid_y = 399, grid_h = 2 WHERE instance_id = '{instance}'"),
            format!("UPDATE widget_instances SET config_json = '[1]' WHERE id = '{instance}'"),
            format!("UPDATE widget_instances SET config_json = '{{bad' WHERE id = '{instance}'"),
            format!("UPDATE widget_instances SET type_id = 'Bad Type' WHERE id = '{instance}'"),
            format!(
                "INSERT INTO widget_placements VALUES ('{}', 'wide', 0, 0, 1, 1)",
                id()
            ),
            "INSERT INTO dashboard_layouts VALUES ('00000000-0000-4000-8000-000000000198', 'Two', 1, 0, 0, 0)"
                .into(),
        ] {
            assert!(db.execute(&sql, []).is_err(), "{sql}");
        }
        // Cascades keep placements tied to their instance.
        db.execute(
            &format!("DELETE FROM widget_instances WHERE id = '{instance}'"),
            [],
        )
        .unwrap();
        assert_eq!(count(&db, "SELECT count(*) FROM widget_placements"), 4);
    }

    #[test]
    fn upgrades_a_populated_version_six_profile() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        {
            let db = Connection::open(profile.database_path()).unwrap();
            db.pragma_update(None, "foreign_keys", true).unwrap();
            for script in [
                include_str!("../migrations/001_settings.sql"),
                include_str!("../migrations/002_activity.sql"),
                include_str!("../migrations/003_tasks.sql"),
                include_str!("../migrations/004_shared.sql"),
                include_str!("../migrations/005_task_details.sql"),
                include_str!("../migrations/006_capture.sql"),
            ] {
                db.execute_batch(script).unwrap();
            }
            db.execute(
                "INSERT INTO tasks (id, list_id, title, created_at, updated_at)
                 VALUES ('00000000-0000-4000-8000-00000000a001',
                         '00000000-0000-4000-8000-000000000002', 'Existing', 1, 1)",
                [],
            )
            .unwrap();
            db.pragma_update(None, "user_version", 6).unwrap();
            db.pragma_update(None, "application_id", 0x484F4D45)
                .unwrap();
        }
        let db = profile.open().unwrap();
        assert_eq!(
            db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            crate::db::SCHEMA_VERSION
        );
        assert_eq!(active(&db).unwrap().widgets, default_widgets());
        assert_eq!(
            crate::tasks::overview(&db).unwrap().tasks[0].title,
            "Existing"
        );
        validate_schema(&db).unwrap();
    }

    #[test]
    fn validate_schema_rejects_a_profile_without_an_active_layout() {
        let temp = tempfile::tempdir().unwrap();
        let (_profile, db) = open(&temp);
        db.execute("UPDATE dashboard_layouts SET is_active = 0", [])
            .unwrap();
        assert_eq!(
            validate_schema(&db).unwrap_err().code,
            ErrorCode::Unavailable
        );
        assert_eq!(active(&db).unwrap_err().code, ErrorCode::NotFound);
    }
}

# M4 Agent L (Explore) status

Branch `m4/explore`, baseline `698e34e`. State: in progress.

## Done
- `migrations/019_explore.sql` (replaces the placeholder; adds only): `explore_items.bookmarked_at` + indexes; `explore_item_tags` (shared 004 tags); `explore_experiences` (history of every "experienced", kept across revisits); `explore_conversions` (intentional task/project conversions, one target, single-use operation id, SET NULL on target delete); `explore_inbox_conversions` (Inbox provenance); trigger `explore_items_keep_image` (blocks deleting an attachment an Explore item shows, see wiring 1).
- `db.rs` marked block: `explore::validate_schema` for version >= 19. `lib.rs`: `pub mod explore;`. `activity.rs` (append only): `ExploreExperienced` (`explore.experienced`), `ExploreConverted` (`explore.converted`).
- `src-tauri/src/explore/`: `mod.rs` (types, validation, reads, `overview`, `validate_schema`), `write.rs` (`create` idempotent by client id with optional Library save via `resources::create_in`; `edit` revision-checked full replacement; `set_bookmarked`; `set_state` experienced/revisit; `set_archived` archive/restore; `record_viewed` no revision change; `save_to_library` reuses the existing resource for a URL), `convert.rs` (`convert`: `confirmed: true` required, task through `tasks::insert_detailed` with no due/planned date, project through `projects::create`; item kept; retry-safe), `inbox.rs` (`convert_inbox_item`/`_in`, `for_item`), `tests.rs` (13 tests).
- `commands/explore.rs` (keeps `setup`): `get_explore`, `create_explore_item`, `edit_explore_item`, `set_explore_bookmarked`, `set_explore_state`, `archive_explore_item`, `record_explore_viewed`, `save_explore_to_library`, `convert_explore_item`, `convert_inbox_to_explore`; registered in `main.rs`, `build.rs`, `capabilities/main.json` marked blocks.

## In progress
- `src/features/explore/*` (contracts, client, query, logic, page, detail, quick add, Inbox button, saved-places widget) and Vitest tests.

## Remaining
- Frontend slice, widget registration, App.tsx listener, docs, final checks.

## Test results
- `cargo test --offline --all-features`: 197 lib (13 explore) + 3 + 10 + 1 + 1 + 1 pass. clippy and fmt clean.

## Wiring needed from the lead
1. **Attachment cleanup** (`src-tauri/src/capture/attachments.rs`, `cleanup_orphans`): add
   `AND NOT EXISTS (SELECT 1 FROM explore_items e WHERE e.image_attachment_id = a.id)` to the unreferenced query. Until then the 019 trigger makes cleanup abort (no file removed, no data lost) whenever an unreferenced-by-others Explore image is older than the safety window.

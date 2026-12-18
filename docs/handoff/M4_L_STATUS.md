# M4 Agent L (Explore) status

Branch `m4/explore`, baseline `698e34e`. State: stopped at user request (WIP); backend complete and tested, frontend written and typechecks, final checks not all run.

## Done
- `migrations/019_explore.sql` (adds only): `explore_items.bookmarked_at` + indexes; `explore_item_tags`; `explore_experiences` (history of every "experienced", kept across revisits); `explore_conversions` (intentional task/project conversions, one target, single-use operation id, SET NULL on target delete); `explore_inbox_conversions`; trigger `explore_items_keep_image` (blocks deleting an attachment an Explore item shows, see wiring 1).
- `db.rs` hook (version >= 19), `lib.rs` `pub mod explore;`, `activity.rs` kinds `explore.experienced` and `explore.converted`.
- `src-tauri/src/explore/`: `mod.rs` (types, validation, reads, overview, validate_schema), `write.rs` (idempotent create with optional duplicate-safe Library save via `resources::create_in`; revision-checked edit; bookmark; experienced/revisit; archive/restore; last viewed without revision change; save_to_library reusing the resource for a URL), `convert.rs` (`confirmed: true` required; task via `tasks::insert_detailed` with no due/planned date; project via `projects::create`; item kept; retry-safe), `inbox.rs` (`convert_inbox_item`/`_in`, `for_item`), `tests.rs` (14 tests incl. wire shapes vs `contracts/fixtures/explore.json`).
- `commands/explore.rs` (keeps `setup`): `get_explore`, `create_explore_item`, `edit_explore_item`, `set_explore_bookmarked`, `set_explore_state`, `archive_explore_item`, `record_explore_viewed`, `save_explore_to_library`, `convert_explore_item`, `convert_inbox_to_explore`; registered in `main.rs`, `build.rs`, `capabilities/main.json`.
- `src/features/explore/`: `contracts.ts` (runtime guards), `client.ts`, `query.ts` (`useExplore`, mutations, `useExploreEvents`), `logic.ts` (tab groups, labels, filters, saved places, messages), `ExplorePage.tsx` (replaces placeholder: tabs, search, show/category/duration/cost/setting/medium/interest/tag filters, card grid, empty/loading/error, inspector at `#explore/<id>`), `ExploreCard.tsx`, `ExploreDetail.tsx` (every §11 property, image upload, Library link, Escape closes), `ConvertPanel.tsx` (choose, review, confirm), `QuickAdd.tsx`, `InboxConversion.tsx`, `widgets.tsx` (`saved-places`), `explore.css`.
- Registered `savedPlacesWidget` in `widgets/catalog.tsx` and `useExploreEvents()` in `App.tsx` marked blocks.
- Tests: `src/test/explore.test.ts` (11, pass), `src/test/explore-render.test.tsx` (5).

## Remaining
1. `src/test/explore-render.test.tsx`: one expectation is wrong. In the first test, replace `'Keep in Library'` with `'Kept in your'` (the fixture video is already linked to a resource, so it correctly shows "Kept in your Library"). The other 4 render tests pass.
2. Run the full checks: `npm run test -- --run`, `npm run build`, then `cargo fmt --check`, clippy, `cargo test`.
3. Docs: ADR and DATA_MODEL entries (proposed ADR below), MANUAL_VERIFICATION checks.
4. Not verified in the running desktop app.

## Last check results (2026-12-18)
- `npm run typecheck`: pass.
- Vitest: explore.test.ts 11/11 pass; explore-render.test.tsx 4/5 pass (remaining item 1). The full suite was not run after the frontend was added.
- Rust (before the frontend): `cargo fmt` clean, clippy `-D warnings` clean, `cargo test --offline --all-features`: 197 lib + 3 + 10 + 1 + 1 + 1 pass. The explore suite has 14 tests since the fixture test was added; all pass.

## Wiring needed from the lead
1. **Attachment cleanup** (`capture/attachments.rs`, `cleanup_orphans`): add `AND NOT EXISTS (SELECT 1 FROM explore_items e WHERE e.image_attachment_id = a.id)` to the unreferenced query. Until then the 019 trigger makes cleanup abort (no file removed, no data lost) when an Explore-only image is older than the safety window.
2. Inbox (`features/inbox/InboxInspector.tsx` "Convert to…" grid): `<ConvertToExploreButton item={item} />` and, for converted items, `<ExploreConversionInfo itemId={item.id} />` from `../explore/InboxConversion`. Optional: `capture/convert.rs` can call `homebase::explore::convert_inbox_item_in(&tx, InboxToExplore { item_id, operation_id, category, title }, now)`.
3. Board cards for `explore_item`: `<ExploreThumb item={item} />` / card summary from `features/explore/ExploreCard.tsx`, with item data from `useExplore()`.
4. Optional: a `projects::create_in(&Transaction, …)` so project conversion runs in a single transaction. Today it uses two retry-safe steps.

## Proposed ADR
Explore details (M4 L). Bookmark is a column, `bookmarked_at`, on 017's row. "Dismiss" is archive, which can be restored. "Revisit" returns an experienced item to saved. Every experience is kept in `explore_experiences`. Conversions to a task or project need `confirmed: true` and a single-use operation id. The item is kept, and the link is recorded in `explore_conversions`. Tasks get no due date. Library links reuse `resources::create_in`, so a URL maps to exactly one resource. Inbox provenance goes in `explore_inbox_conversions`, because 006 is never altered.

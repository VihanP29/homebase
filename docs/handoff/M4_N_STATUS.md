# M4 Agent N (Library enrichment) status

Branch `m4/library`, baseline `698e34e`. State: N scope implemented and all checks pass; stopped at the user's request before lead integration. Not clicked through in the running desktop app.

## Done
- `migrations/021_library.sql` (adds only): `resources.estimated_minutes`, `resume_position`, `resume_updated_at`, `details_revision`; tables `resource_annotations`, `note_resources`, `resource_duplicate_dismissals`; indexes.
- `src-tauri/src/library/` (`mod.rs`, `collections.rs`, `enrich.rs`, `metadata.rs`, `tests.rs`):
  - collections CRUD, ordering, membership and archive/restore on the 017 tables;
  - resource details (own revision), Continue list and recently accessed;
  - annotations; topic links (`topic_resources`) and note references;
  - conservative duplicate hints that the user can dismiss;
  - local metadata with the `remote_lookup` hook, which always returns `None`.
- `commands/library.rs`: 19 commands, registered in `main.rs`, `build.rs` and `capabilities/main.json`. Every change emits `resources`; topic links also emit `learning`.
- Marked-block edits: `lib.rs`, `db.rs` (validate hook for version 21 and later), `App.tsx` (`useLibraryEvents`), `widgets/catalog.tsx` (`recently-accessed`).
- `src/features/library/`:
  - data layer: contracts, client, logic, query;
  - components: `LibraryCollections`, `CollectionView`, `ResourceEnrichment`, `ContinueShelf` and `ResourceRowMeta`, `CollectionPicker`, `CollectionCardBody`, `NoteResources`;
  - the widget, `open.ts` and `library.css`.
- Tests: 11 Rust (`library::tests`), `src/test/library.test.ts` (11), `src/test/library-render.test.tsx` (4).

## In progress / remaining
- Nothing in progress. Remaining: lead wiring (below), docs (ADR, DATA_MODEL, MANUAL_VERIFICATION), and desktop verification.

## Last check results (2026-12-18)
- typecheck: pass. Vitest: 22 files, 193 tests pass. Build: pass.
- cargo fmt --check: pass. clippy -D warnings: pass. cargo test: 195 lib tests plus the other binaries, all pass.

## Wiring needed from the lead
1. `LibraryPage.tsx`:
   - When `isCollectionParam(param)`, render `<CollectionView collectionId={collectionIdFrom(param)} />`. Use a wrapper component so the hook order stays stable.
   - After the header, add `<ContinueShelf />` and `<LibraryCollections />`.
   - In the `ResourceRow` meta, add `<ResourceRowMeta resourceId={resource.id} />`.
2. `ResourceDetail.tsx`: after `<ProjectLinks … />`, add `<ResourceEnrichment resource={resource} />`.
3. Boards: for the `collection` kind, use `<CollectionPicker onPick={id => setTarget(id)} />` and render the card with `<CollectionCardBody collectionId={item.collectionId} />`.
4. Notes: `<NoteResources noteId={note.id} readOnly={archived} />`.
5. Expect append conflicts with K, L and M in `build.rs` and `capabilities/main.json`; keep every block.
6. Agent M can read `resources.estimated_minutes` with plain SQL.

## Proposed ADR
- Details live in columns on `resources` with their own `details_revision`.
- Collection membership, ordering and links are idempotent and do not bump revisions; field edits, archiving and annotations are revision-checked.
- Near duplicates are hints only; the exact URL or file is still merged at create time (ADR-042).
- Metadata stays local; network previews wait behind `remote_lookup` for an approved dependency and an opt-in setting.

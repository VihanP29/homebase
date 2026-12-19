# M5 Agent O (Journal) status

Branch `m5/journal`, baseline 5fc68f4. Synthetic data only; no new dependencies; no network.

## Done
- **Migration `023_journal.sql`** (adds only): `journal_templates` (name, default entry type, Markdown body; never indexed), `journal_entry_tags` (shared tags), `journal_entry_attachments` (managed attachments, `ON DELETE RESTRICT`, ordered), `journal_entry_links` (typed nullable FKs to tasks, projects, milestones, learning_topics, resources, calendar_events, goals; exactly one set, `UNIQUE (entry, type, target)`, CASCADE when the target is permanently deleted), index `journal_entries_by_date_all`.
- **`src-tauri/src/journal/`**: `mod.rs` (types, validation, month/entry reads, in-page search, widget status, `validate_schema`), `write.rs` (create with client id and idempotent retry, full-replacement edit with revision check, archive/restore, confirmed permanent delete), `links.rs` (link writes keep ids, picker search with escaped `LIKE`, titles resolved at read time), `templates.rs` (CRUD with revisions, confirmed delete), `summary.rs` (read-only day activity summary: skips `hidden_at`, generic titles for journal entries, Inbox captures and private notes, "Deleted item" for missing targets, Markdown list to insert), `tests.rs` (13 tests).
- **Activity**: `ActivityKind::JournalEntryCreated` → `journal.entry_created` / `journal_entry`, recorded on create with operation id = entry id, no metadata.
- **`commands/journal.rs`** (14 commands, `setup` kept): `get_journal_month`, `get_journal_entry`, `get_journal_status`, `search_journal`, `get_journal_day_activity`, `get_journal_link_targets`, `get_journal_templates`, `create_journal_entry`, `edit_journal_entry`, `archive_journal_entry`, `delete_journal_entry`, `create_journal_template`, `edit_journal_template`, `delete_journal_template`. Entry writes emit `journal` + `search`; delete also emits `reviews`; template writes emit `journal`.
- **Frontend `src/features/journal/`**: `contracts.ts` (runtime guards), `client.ts`, `query.ts` (+ `useJournalEvents`), `logic.ts`, `Markdown.tsx` (safe preview: React text nodes only, http(s) links via `openExternal`), `JournalPage.tsx` (Entries / Calendar / Templates tabs, `+ Entry`, month nav, month calendar with counts, private search incl. archived toggle, day view, welcome with today's prompt), `JournalEditor.tsx` (date, type, mood, energy, toolbar, preview, title, tags, attachments via `capture` upload, links, template insert, "Insert day's activity", privacy and rediscovery toggles, archive/restore, confirmed delete, stale-revision notice), `LinkPicker.tsx`, `Templates.tsx` (starter templates are created only on click), `widgets.tsx` (Home widget `journal`), `journal.css` (tokens only).
- **Shared fixture** `contracts/fixtures/journal.json`, checked by Rust and Vitest.
- **Tests**: Rust `journal::tests` (13, incl. privacy, backup/restore round trip, orphan cleanup, wire shapes); Vitest `src/test/journal.test.ts` (11) and `src/test/journal-render.test.tsx` (7).

## Remaining / not done
- Desktop run not performed: the app has no isolated-profile switch, so launching it would touch the real profile. The lead should add the manual checks below.
- Rediscovery integration (M4 `recommend`) does not read journal entries yet; `allow_rediscovery` is stored and editable. Any resurfacing must check `allow_rediscovery = 1` (and is a lead/Agent M decision).
- Attachments are attached by file picker only (no paste/drop into the editor).

## Wiring for the lead
1. **Attachment cleanup (required)** — in `src-tauri/src/capture/attachments.rs` `cleanup_orphans`, add after the Explore line:
   ```sql
   AND NOT EXISTS (SELECT 1 FROM journal_entry_attachments j WHERE j.attachment_id = a.id)
   ```
   Until then, an unreferenced-by-others journal attachment older than the safety window makes cleanup's `DELETE` hit the RESTRICT key and the cleanup transaction aborts (no file is removed, nothing is lost; startup ignores the error). Test `journal_attachments_survive_orphan_cleanup` passes either way.
2. Already applied in marked blocks (merge as-is): `lib.rs` `pub mod journal;`, `db.rs` `if expected_version >= 23 { crate::journal::validate_schema(connection)?; }`, `main.rs` 14 handlers under `// M5 Agent O (journal)`, `build.rs` + `capabilities/main.json` (appended), `activity.rs` (`JournalEntryCreated`, appended), `App.tsx` `useJournalEvents()`, `widgets/catalog.tsx` `register(journalWidget)`.
3. Timeline (P): resolve `journal_entry` events to the generic title "Journal entry" (never read the row's title/body).
4. Weekly Reset (Q): writing `weekly` entries by plain SQL on 022 columns works with this module; such entries show in the Journal like any other. Delete of an entry nulls `weekly_reviews.journal_entry_id` (022 FK) and emits `reviews`.
5. Manual checks to add (MANUAL_VERIFICATION.md): write an entry from the Home widget's Write; toolbar + preview; attach an image and see it after restart; link a task and open it; archive → read-only → restore; delete permanently with confirmation; global search (⌘K) finds a private entry only as "Journal entry · <date>"; Insert day's activity with Record activity on/off; templates create / write from / delete.

## Proposed ADR text (ADR-05x: Journal details)
- Journal details live in `023_journal.sql` on top of 022's `journal_entries`. Links use one table with typed nullable foreign keys and a repeated `target_id` for uniqueness (the boards pattern), so integrity is enforced by SQLite and a deleted target removes only the link.
- Journal text never leaves the Journal: global search keeps 022's date-only/title-only projection; the Journal's own search is an in-process substring match over the user's entries (no FTS index, no copy of the text); the widget command returns counts and dates only; `journal.entry_created` carries no metadata; the optional day activity summary is read-only and inserted only by an explicit user action, then saved as part of the body.
- Attachments reuse managed `attachments` with `ON DELETE RESTRICT` and must be listed as an owner in orphan cleanup.
- Permanent delete requires `confirmed: true` and a matching revision; it removes tags, links and attachment references, keeps the textless activity event, and nulls a weekly review's pointer.
- Edits are full replacements guarded by `expectedRevision`; the editor keeps the revision it started from and adopts a newer one only when nothing is unsaved.

## Last check results (2026-12-19, in the worktree)
- `npm run typecheck` ok; `npm run test -- --run`: 30 files, 258 tests passed; `npm run build` ok.
- `cargo fmt --check` ok; `cargo clippy --offline --all-features --all-targets -- -D warnings` ok; `cargo test --offline --all-features`: 268 lib tests + 17 in other targets (3, 10, 1, 1, 1, 1) passed, 0 failed.

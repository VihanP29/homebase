# M5 Agent P (Activity Timeline) — status

Branch `m5/timeline`, baseline `5fc68f4`. Synthetic data only.

## Done

- `src-tauri/migrations/024_timeline.sql` (adds only): `timeline_policy` (singleton revision), `timeline_kind_policy` (one optional row per event type; a missing row means "record"), `timeline_entries` (manual entries: date, optional time, title, note, area ON DELETE SET NULL, privacy private by default, revision).
- `activity.rs` `insert`: after the global Record activity check, skips kinds the per-kind policy turns off (`timeline::records`). Kinds were not changed.
- `src-tauri/src/timeline/`:
  - `mod.rs`: kind catalog `KINDS` (event type, group, label) incl. the M5 kinds `journal.entry_created`, `weekly_reset.completed`, `goal.reached` and the planned `resource.saved` / `resource.consumed`; `validate_schema`.
  - `policy.rs`: read and update (revision check, only changed kinds written, unknown/repeated kinds refused with `eventType`, empty with `kinds`).
  - `query.rs`: local-date range (inclusive, ≤ 3660 days) in a time zone, grouped by day newest first; filters by group, project, learning topic, area; search over resolved titles, labels, project/topic/area names (and a manual entry's note only when unredacted); counts per group; hidden count; filter options. Title resolution by read-only SQL per entity type (task, project, milestone, project_decision, focus_session, daily_review, learning_session, learning_topic, explore_item, resource, inbox_item, note, journal_entry, weekly_review, goal). Private notes → "Private note", private captures → "Private capture", every journal entry → "Journal entry", weekly reviews → "Weekly Reset · week of …", daily reviews → "End-of-day review · date". Missing target → "Deleted item" (`state: deleted`, no link); archived → title kept, `state: archived`. `redact` (default **true**) shows private manual entries as "Private entry" without note; only the Timeline page sends `redact: false`. Heatmap: visible events + manual entries per local day (≤ 371 days).
  - `entries.rs`: create (client id, idempotent retry), edit (revision), delete (revision + `confirmed`), specific fields: `id`, `title`, `localDate`, `localTime`, `note`, `areaId`, `confirmed`.
  - `events.rs`: hide/unhide (idempotent), delete (`confirmed`, NotFound).
  - `export.rs`: JSON (`homebase.timeline.v1`) or CSV text, always redacted, `confirmed` required, ≤ 50 000 rows (else `to`), CSV quoting and formula neutralising.
- `commands/timeline.rs` (keeps `setup`): `get_timeline`, `get_timeline_heatmap`, `get_timeline_settings`, `update_timeline_settings`, `create_timeline_entry`, `edit_timeline_entry`, `delete_timeline_entry`, `set_timeline_event_hidden`, `delete_timeline_event`, `export_timeline`. Emits `timeline` after commits that changed something; export emits nothing.
- Shared marked blocks: `main.rs` (handlers under "// M5 Agent P (timeline)"), `build.rs`, `capabilities/main.json`, `lib.rs` (`pub mod timeline;`), `db.rs` (`expected_version >= 24` hook), `App.tsx` (`useTimelineEvents()`), `widgets/catalog.tsx` (`recentActivityWidget`).
- Front end `src/features/timeline/`: `contracts.ts` (strict guards), `client.ts`, `query.ts` (refresh on `timeline`, `tasks`, `projects`, `learning`, `resources`, `explore`, `settings`, `journal`, `reviews`, `goals`, `capture`, `planner`, focus, online), `logic.ts`, `TimelinePage.tsx` (Today / This week / This month / Range with prev/next, kind tabs with counts, search, project/topic/area filters, show hidden, day-grouped vertical timeline with links, row menu Hide/Unhide/Edit/Delete with confirmation, heatmap, range summary, empty/loading/error states), `EntryDialog.tsx`, `ExportDialog.tsx` (format, only-this-tab, include hidden, explicit confirmation checkbox, download + copyable text like the .ics export), `Heatmap.tsx`, `TimelineSettings.tsx` (Settings card "Activity and timeline"), `widgets.tsx` (Home widget `recent-activity`, always redacted), `timeline.css`.
- Shared fixture `contracts/fixtures/timeline.json` (Rust and Vitest both check it).
- Tests: Rust `timeline::tests` (11: policy off → not recorded and global still rules; catalog covers recorded kinds; grouping/titles/filters/degradation; privacy — no user text of private notes, captures, journal entries, reviews, daily reviews or private entries in results, search or JSON/CSV exports; CSV escaping; manual entry validation/retry/revisions; hide/unhide/delete; heatmap day boundaries; range validation fields; backup/restore round trip; wire fixture). Vitest `timeline.test.ts`, `timeline-render.test.tsx` (18).

## In progress

Nothing.

## Remaining / not done

- **Resource activity kinds.** No module records `resource.saved` or `resource.consumed` yet, but the gate (ROADMAP M5 #1) expects "a resource saved" to appear. The catalog, labels and the Settings toggle are ready; the resources owner (or lead) must append `ActivityKind::ResourceSaved => ("resource.saved", "resource")` and `ResourceConsumed => ("resource.consumed", "resource")` and call `activity::record` in the resources write paths. Until then those two toggles have no effect.
- `journal.entry_created`, `weekly_reset.completed`, `goal.reached` are recorded by O, Q, R; titles resolve from 022 tables (entity types `journal_entry`, `weekly_review`, `goal`). If they choose different entity types, add a resolver row.
- Manual entries are not in global search (not required; private by default).
- "Calendar history" view from the brief is covered by the heatmap (click a day opens it) rather than a separate calendar page.

## Wiring for the lead

1. Mount the Settings card in `src/features/settings/SettingsPage.tsx`, after the Activity history card:
   `import TimelineSettings from '../timeline/TimelineSettings'` and `<TimelineSettings />`.
2. Merge order: the marked blocks only; `db.rs` hook must stay in version order (23 → 24 → 25 → 26).
3. Other agents appending `ActivityKind`s should also append a `kind(...)` row to `timeline::KINDS` (otherwise the event shows as group `other`, label "Activity", and has no Settings toggle). Test `every_recorded_kind_is_in_the_catalog` can be extended.
4. For `m5_gate.rs`: `timeline::update_policy` + `activity::record` for "a kind turned off is not recorded"; `timeline::timeline` and `timeline::export` for "no journal text in the timeline or exports".

## Proposed ADR text

**ADR-05x: Activity timeline reads, policy and privacy.** The timeline stores no copies of module data. Titles, project, topic and area context are resolved at read time by read-only SQL per entity type; a missing target degrades to "Deleted item" and an archived target keeps its title with an Archived state. Private entities only ever resolve to a generic title (private note/capture, every journal entry, reviews by week, daily reviews by date), so no private text can reach results, search, widgets or exports. Recording is gated twice inside `activity::insert`: the global Record activity setting, then a per-kind policy (`timeline_kind_policy`, on unless a row turns it off, guarded by one revision); changing the policy affects future events only and never deletes history — users hide or delete entries explicitly (delete requires confirmation). Manual entries are user content, private by default, not gated by the recording setting; outside the Timeline workspace (widget, export) a private entry is "Private entry" with no note. The query's `redact` flag defaults to true so new callers are safe by default. Export is text (JSON or CSV) produced natively with the same redaction, requires `confirmed: true`, and is downloaded or copied by the UI after an explicit confirmation step. Alternatives considered: storing a title snapshot in `metadata_json` (rejected: would persist user text in activity metadata and go stale); recording manual entries as activity events (rejected: they need editable fields, a revision and their own privacy).

## Last check results

2026-12-19, in the worktree at the final commit:
- `npm run typecheck`: pass. `npm run test -- --run`: 30 files, 258 tests passed. `npm run build`: pass (the pre-existing SettingsPage dynamic-import notice only).
- `cargo fmt --check`: pass. `cargo clippy --offline --all-features --all-targets -- -D warnings`: pass (needs `dist/` from `npm run build`).
- `cargo test --offline --all-features`: lib 266 passed (11 timeline); bin 3; integration foundation 10, m1–m4 gates 1 each; all passed.

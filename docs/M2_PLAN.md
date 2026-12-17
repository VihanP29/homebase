# M2 execution plan: Daily Planner, calendar and reminders

Status: integrated on `main` 2026-12-16; desktop UI verification pending (see PROGRESS). Was: in progress. Lead: integration owner. Baseline: the commit that adds this file.

Scope: ROADMAP M2 and PRODUCT_BRIEF §5 (Planner), §15 (Calendar), reminders, focus sessions and recurrence. Visual references: `docs/references/daily_planner_mock_image.png`, `docs/references/calendar_mock_image.png`.

## Shared contracts (lead-owned; agents do not edit)

| Contract | Files |
|---|---|
| Time semantics (ADR-033): UTC epoch ms instants, `YYYY-MM-DD` local dates, `HH:MM` wall times, IANA zones from jiff's bundled database, half-open intervals. A wall time in a DST gap moves forward; one in a fold takes the earlier offset. | `src-tauri/src/time.rs`, `src/lib/time.ts` |
| Time blocks: one record drawn by the Planner, Calendar and Home. A task block sets the task's planned date and never its due date. Overlaps are warnings. | `migrations/009_schedule.sql`, `src-tauri/src/schedule.rs`, `src-tauri/src/commands/schedule.rs`, `src/features/schedule/*` |
| Categories are the user's areas (`area_id`), for blocks, events and tasks alike. | — |
| Routes `planner` (`#planner/<date>`) and `calendar` (`#calendar/<date>`), sidebar keys, change scopes `schedule`, `calendar`, `planner`, `reminders`. | `src/app/routes.ts`, `src/lib/native.ts`, `layout::NAVIGATION_KEYS` |
| Native notification plugin (`tauri-plugin-notification` 2.8.1), registered in `main.rs`; Rust sends, no webview permission. | `Cargo.toml`, `src/main.rs` |
| Migration slots: 010 calendar (E), 011 planner (F), 012 recurrence and reminders (G). Each owner replaces its placeholder and adds its `validate_schema` hook in `db.rs` in the marked block. | `src-tauri/migrations/010–012`, `src-tauri/src/db.rs` |

Shared files where each owner edits only its marked block: `src-tauri/src/main.rs` (handler list and setup), `src-tauri/build.rs` and `capabilities/main.json` (append commands), `src-tauri/src/lib.rs` (one `pub mod` line), `src-tauri/src/db.rs` (one validate hook), `src/app/App.tsx` (one listener hook), `src/widgets/catalog.tsx` (register lines), `src-tauri/src/activity.rs` (new kinds, append only). Anything else outside the owner's files goes to the lead.

## Ownership

| Agent | Branch | Owns |
|---|---|---|
| E Calendar | `m2/calendar` | `migrations/010_calendar.sql`; `src-tauri/src/calendar/` (events CRUD, categories by area, all-day and timed events with zone, event recurrence RRULE subset with exceptions and bounded expansion, ICS import and export); `commands/calendar.rs`; `src/features/calendar/*`: Day, Week, Month and Agenda views, an upcoming deadlines view, task deadlines and planned tasks layer, time blocks layer (from `schedule`), event detail panel, filters (Events/Deadlines/Tasks), drag events and blocks to reschedule, drag a task onto a day or time to create a block; Home widgets `itinerary` (today: events and blocks in time order) and `upcoming-events`; events in search (registry, `search_sources` arm and triggers in 010; only the `TRIGGERS` list in `search.rs`). |
| F Planner | `m2/planner` | `migrations/011_planner.sql`; `src-tauri/src/planner/` (daily plan with priorities and available hours, end-of-day review that records outcomes and rolls unfinished work forward only when chosen, focus sessions with planned vs actual, overload and available-time computation); `commands/planner.rs`; `src/features/planner/*`: Plan/Focus/Review tabs, an unscheduled tray grouped by area, a day timeline with drag-in, move and resize, keyboard scheduling, conflict warnings (blocks and events), a Today's Plan checklist, a time breakdown by area, a focus timer; Home widgets `focus-timer` and `todays-plan`. |
| G Recurrence and reminders | `m2/reminders` | `migrations/012_reminders.sql`; `src-tauri/src/recurrence/` (recurring task series, distinct occurrence rows as tasks, bounded materialization window, editing one occurrence vs the series, completing one occurrence never affects later ones) and `src-tauri/src/reminders/` (reminders standalone or linked to a task, event or block; delivery log; scheduler while running; missed reminders reconciled at launch; snooze and dismiss); `commands/reminders.rs` (the scheduler starts from `setup`); `src/features/reminders/*`; recurrence controls inside the task inspector, added as a component that `TaskInspector.tsx` mounts with a one-line change; a reminder capture control; Home widget `reminders`; the Settings → Notifications card. |

No agent edits another agent's files. Cross-agent needs (for example, the calendar showing reminders, or the Planner showing events) go through each agent's public Rust function or TS client, written against the contract in this plan and wired by the lead at integration if the other branch is not merged yet.

## Rules

- Synthetic data only. Isolated temporary profiles in tests.
- Revision checks on every edit. Client-generated ids for creates. Transactions for related changes.
- Change events go out after commit through `emit_changed`.
- Every surface has empty, loading and error states. Follow DESIGN_SYSTEM tokens and the reference mocks.
- No new dependencies without asking the lead. ICS parsing and RRULE expansion are handwritten for the subset the brief needs: DAILY, WEEKLY with BYDAY, MONTHLY by day of month, YEARLY; INTERVAL, COUNT, UNTIL, and EXDATE. Unsupported rules import as single events with a visible note.

## Per-agent checks (run in the worktree before reporting)

```
npm run typecheck && npm run test -- --run && npm run build
cd src-tauri && cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features
```

## M2 acceptance gate (ROADMAP)

1. A task due Friday, scheduled Wednesday, keeps its due date (lead baseline test `schedule::tests`, then end to end).
2. A time block change updates the Planner, Calendar and Home.
3. Completing a recurring occurrence does not affect future occurrences.
4. DST and overlap tests pass.
5. The end-of-day review preserves unfinished work.

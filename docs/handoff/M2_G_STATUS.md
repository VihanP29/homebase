# M2 Agent G status (recurrence and reminders)

Branch `m2/reminders`, baseline `a6654e3`. Updated 2026-12-16.

## Done and tested (Rust)

- `src-tauri/migrations/012_reminders.sql`: `recurrence_series`, `recurrence_occurrences`
  (PK series+date, `task_id` → tasks ON DELETE SET NULL, state active/skipped/cancelled,
  detached), `reminders` (local date + HH:MM + zone + `fire_at`, `due_at`, typed links
  task/time block FK + `calendar_event_id` text, at most one; states scheduled/snoozed/
  delivered/missed/dismissed), `reminder_deliveries` (UNIQUE reminder+due instant),
  `reminder_preferences` (single row). All STRICT with CHECKs.
- `src-tauri/src/recurrence/` (`rule.rs` pure rules + bounded `plan`; `mod.rs` create/edit/
  set_state/detach/skip/materialize_all/for_task; `tests.rs` incl. the gate test
  `completing_one_occurrence_never_affects_future_occurrences`).
- `src-tauri/src/reminders/` (`delivery.rs` pure classify/next_wake/notices; `mod.rs` CRUD,
  snooze, dismiss, acknowledge_missed, preferences, `tick`, `record_failure`; `tests.rs`).
- `db.rs` validate hook, `lib.rs` mods.
- `src-tauri/src/commands/reminders.rs`: 17 commands + scheduler thread in `setup`
  (launch pass reconciles missed; sleeps until next due ≤60 s; woken by changes;
  materializes series every 15 min). Registered in `main.rs`, `build.rs`, `capabilities/main.json`.

Last checks: `cargo fmt --check`, `cargo clippy --offline --all-features --all-targets -D warnings`
clean; `cargo test --offline --all-features`: 98 lib tests + others, all pass.

## In progress / remaining

- Frontend `src/features/reminders/*` (contracts, client, query, RecurrenceEditor,
  TaskReminders, reminder capture with presets, Reminders panel, NotificationSettings card),
  mount in TaskInspector (one line), SettingsPage (one line), App.tsx listener,
  Home widget `reminders` in `src/widgets/catalog.tsx`.
- Vitest tests under `src/test/reminders.test.ts`.
- ADR-036 text and docs (lead updates PROGRESS).
- npm typecheck/test/build not yet run on this branch.

## Contract requests

- A `reminders` route (or sidebar entry) for the full Reminders panel; until then it opens
  from the Home widget and Settings.
- FK for `reminders.calendar_event_id` → calendar events at integration (Agent E table).
- SettingsPage needs a one-line mount of `NotificationSettings` (not a listed shared file).

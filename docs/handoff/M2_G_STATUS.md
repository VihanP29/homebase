# M2 Agent G status (recurrence and reminders)

Branch `m2/reminders`, baseline `a6654e3`. Updated 2026-12-16. Status: scope implemented, all checks pass.

## Done and tested

Rust
- `src-tauri/migrations/012_reminders.sql`: `recurrence_series`, `recurrence_occurrences`
  (PK series+date; `task_id` UNIQUE → tasks ON DELETE SET NULL; state active/skipped/cancelled;
  detached), `reminders` (local date + HH:MM + zone + resolved `fire_at`; `due_at` for the
  scheduler; typed links task/time block FKs ON DELETE SET NULL + `calendar_event_id` text,
  at most one; states scheduled/snoozed/delivered/missed/dismissed with state/timestamp CHECKs),
  `reminder_deliveries` (UNIQUE reminder + due instant), `reminder_preferences` (single row).
- `src-tauri/src/recurrence/` — `rule.rs` (pure DAILY/WEEKLY+weekdays/MONTHLY by day/YEARLY,
  INTERVAL/COUNT/UNTIL, clamp to last day, bounded `plan`), `mod.rs` (create from task or
  template, edit series, pause/resume/end, detach, skip, `materialize_all`, `for_task`).
- `src-tauri/src/reminders/` — `delivery.rs` (pure `classify`, `next_wake`, `notices`),
  `mod.rs` (create/edit/snooze/dismiss/acknowledge_missed/delete, preferences, `tick`,
  `record_failure`, delivery log).
- `src-tauri/src/commands/reminders.rs`: 17 commands + scheduler thread from `setup`.
  Registered in `main.rs`, `build.rs`, `capabilities/main.json`. No webview notification permission.
- `db.rs` validate hook (version ≥ 12), `lib.rs` `pub mod recurrence; pub mod reminders;`.

Frontend
- `src/features/reminders/`: `contracts.ts`, `client.ts`, `query.ts` (keys under `['reminders']`,
  `useReminderEvents`), `logic.ts` (summary text, presets, grouping), `RecurrenceEditor.tsx`
  (rule form, "this occurrence / whole series" choice, skip/pause/resume/end, occurrence
  history), `ReminderControls.tsx` (`RemindMe`, `ReminderRow`, `RemindersPanel`, `TaskReminders`),
  `NotificationSettings.tsx`, `reminders.css`, `index.ts`.
- `src/widgets/RemindersWidget.tsx` registered as `reminders` in `catalog.tsx`.
- Mounts: `TaskInspector.tsx` (import + one JSX line), `SettingsPage.tsx` (import + one line),
  `App.tsx` (import + `useReminderEvents()`).
- `src/test/reminders.test.ts` (12 tests).

## Last check results

- `npm run typecheck` clean; `npm run test -- --run` 11 files, 105 tests pass; `npm run build` ok.
- `cargo fmt --check` clean; `cargo clippy --offline --all-features --all-targets -- -D warnings` clean;
  `cargo test --offline --all-features`: lib 99 passed (recurrence 16, reminders 9 incl. pure
  scheduler tests), other targets 3 + 10 + 1 passed.

## Proposed ADR-036 (for the lead to record)

Recurring tasks and reminders. Occurrences are real task rows joined to a series (one row per
series and date). Materialization is date based and bounded (today + 7 days, plus the next rule
date when the window has none, ≤ 31 per pass, only the latest missed date back-filled), idempotent,
run at launch, every 15 minutes and after series changes; it does not depend on completion, so
completing an occurrence changes nothing else. Series edits update the template and future (today
on), open, non-detached occurrences that still match the previous template; others are detached
automatically; past and completed ones never change. Rule changes and ending archive untouched
future occurrences (rows marked cancelled), never delete. Monthly/yearly days clamp to the
month's last day. Reminders fire only while Homebase runs: a Rust thread sleeps until the next
due instant (≤ 60 s), marks due reminders delivered or missed (more than 5 min late) in one
transaction with a unique delivery log row per due instant, then notifies (at most once). Missed
reminders stay until acknowledged; a pass shows at most one summary for missed ones and
summarizes more than 3 due at once.

## Known limitations

- Reminders fire only while Homebase is running (no login item, no OS-scheduled notifications);
  sleep longer than 5 minutes past a reminder makes it missed. Native delivery not verified on
  macOS here (GUI not run); `show()` errors are logged as `failed`.
- Materialization after completion is not immediate (not needed by the date-based policy).
- Occurrences don't copy subtasks; subtasks can't repeat.
- Reminder fire time preset computation uses the webview's local clock; Rust resolves the instant.

## Contract change requests

1. A `reminders` route/sidebar entry for the full panel (today it opens from the Home widget
   dialog and Settings → Notifications "Show all reminders").
2. FK `reminders.calendar_event_id` → Agent E's events table at integration (and E can call
   `reminders::create` with `calendarEventId`).
3. `SettingsPage.tsx` one-line mount of `NotificationSettings` (not in the shared-file list).
4. Optional: a tasks hook exposing `tasks::edit_in(transaction, …)` would let series edits reuse the
   tasks module instead of the narrow SQL in `recurrence::apply_template`.
5. Record ADR-036 above; update PROGRESS/ROADMAP M2 recurrence and reminders items.

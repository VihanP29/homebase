# M5 Agent R (Goals and habits) — status

Branch `m5/goals`, baseline `5fc68f4`. Worktree `.claude/worktrees/m5-goals`.

## Done

- `migrations/026_goals.sql` (adds only): `habits.reminder_time`; joins `goal_projects`, `goal_tasks`,
  `goal_milestones`, `goal_habits`; `habit_occurrences` (unique per habit and local date, count 1–50);
  `habit_pauses` (paused_on / resumed_on local days, one open pause per habit, rows never deleted);
  `habit_reminders` (habit, due day, reminder id, fire_at, confirmed_at); trigger
  `habits_pause_matches_history`.
- `src-tauri/src/goals/`:
  - `mod.rs` types, validation, reads (`overview`, `get_goal`, `get_habit`), `validate_schema`.
  - `write.rs` goals: create (client id, retry-safe), edit (revision), state (active/paused/achieved/dropped;
    achieved records `goal.reached`, no text), quick progress (manual % or target current value),
    archive/restore, idempotent link/unlink (no revision bump). Progress modes none/manual/target/linked
    (linked = done share of non-archived linked tasks and milestones).
  - `habits.rs` habits: create, edit, pause/resume (history kept), archive/restore, idempotent
    `log_day` (sets the day's count) and `unlog_day`, `history` (heatmap days + weekly cells, ≤ 800 days).
  - `evaluate.rs` pure frequency evaluation in the habit's zone (daily, weekly target, chosen weekdays,
    Monday weeks), statuses done/partial/open/rest/paused/before/future (no "missed"), streak computed only
    when `show_streak`.
  - `remind.rs` reminder roll-forward via `reminders::create` (reminders module untouched): link row
    committed before the reminder so restarts reuse the id; stale pending reminders removed; a user-deleted
    confirmed reminder is not recreated; `sync_all` for setup and the periodic pass.
- `activity.rs`: appended `ActivityKind::GoalReached` → `("goal.reached", "goal")`.
- `commands/goals.rs`: 14 commands; `setup` starts a thread that runs `sync_all` at launch and every 15 min.
  Emits `goals`, plus `reminders` when habit reminders changed.
- Frontend `src/features/goals/*`: contracts, client, query (`useGoalEvents` listens to goals, tasks,
  projects, reminders), logic, parts (progress bar, week check-off, heatmap), forms, `GoalDetail`,
  `HabitDetail`, `GoalsPage` (Goals/Habits tabs, + Add, goals list, habits week panel, archived toggle,
  inspectors at `#goals/<id>` and `#goals/habit/<id>`), widgets `habits-today` and `goals`, `goals.css`.
- Fixture `contracts/fixtures/goals.json`, checked from both sides (Rust key-set test, TS guards).
- Tests: Rust `goals::tests` (11) — CRUD and field errors, goal.reached once without text, manual/target/
  linked progress, idempotent log/unlog, pause without losing history (paused days never open, streak kept),
  daily/weekdays/weekly evaluation, DST week (America/New_York 2027-03-08..14), reminder roll-forward
  idempotence (restart, log, unlog, delivery, interrupted create, user delete, time change, pause, off),
  weekday/weekly reminder days, backup/restore, fixture contract. Vitest `goals.test.ts` and
  `goals-render.test.tsx` (17).

## Shared-file edits (marked blocks only)

- `src-tauri/src/main.rs` handler list under `// M5 Agent R (goals)` (setup line already existed).
- `src-tauri/build.rs` and `capabilities/main.json`: 14 commands appended at the end (after learning).
- `src-tauri/src/lib.rs`: `pub mod goals;` (alphabetical, no marker exists).
- `src-tauri/src/db.rs`: `if expected_version >= 26 { crate::goals::validate_schema(connection)?; }` in the M5 block.
- `src/app/App.tsx`: `useGoalEvents()` in the M5 listener block (+ import).
- `src/widgets/catalog.tsx`: `habitsTodayWidget`, `goalsWidget` (+ import).
- `src-tauri/src/activity.rs`: `GoalReached` appended.

## Wiring for the lead

- Merge order: the build.rs / capabilities / main.rs appends will textually conflict with O/P/Q appends at the
  same spot; keep all lines. db.rs hooks must stay in version order (23, 24, 25, 26).
- Commands: `get_goals, create_goal, edit_goal, set_goal_state, set_goal_progress, archive_goal,
  set_goal_link, create_habit, edit_habit, set_habit_paused, archive_habit, log_habit_day, unlog_habit_day,
  get_habit_history`.
- Public functions for other agents / the gate: `goals::overview(conn, now)`, `goals::history`,
  `goals::log_day`, `goals::set_habit_paused`, `goals::remind::sync_all`. Q can read goals by plain SQL on 022.
- M5 gate item 5 (pause without losing history) is covered by
  `pausing_keeps_history_and_paused_days_are_never_missed`; the lead may mirror it in `m5_gate.rs`.
- Timeline (P): event kind `goal.reached`, entity type `goal`, title resolved from `goals.title`.
- Habit reminders are standalone reminders (no link column) with note "Habit reminder"; they show in the
  Reminders surfaces like any other.
- Manual checks to add: create a habit with a reminder, quit and relaunch (one reminder only); log today and
  see tomorrow's reminder; pause and resume and confirm history and heatmap; reach a goal and see it on
  the timeline.

## Proposed ADR text (ADR-05x Goals and habits)

Goals and habits extend 022's core rows with join tables and history tables only. Habit logs are one row per
habit and local day in the habit's own IANA zone, so DST and travel never move a log; weeks run Monday–Sunday
in that zone. Logging sets an absolute count (idempotent) and never bumps the habit revision. Pausing opens a
`habit_pauses` row whose local days (paused_on through resumed_on, inclusive) are never counted as missed;
rows are never deleted. Statuses use no failure language; streaks are opt-in and computed on read only when
enabled. Linked goal progress is the done share of linked, non-archived tasks and milestones; projects and
habits are context. Habit reminders are one-off reminders created through `reminders::create` for the next
due day; a `habit_reminders` row is committed first so a restart reuses the same reminder id, and a confirmed
row whose reminder is gone (user deleted) is not recreated. Roll-forward runs at launch, every 15 minutes and
after each habit change.

## Not done / known limits

- No drag reordering of goals or habits (sort_order is set on create only).
- Area selection is not exposed in the forms (area is kept on edit; the API validates `areaId`).
- The habit `done` flag on goal links is always false (habits do not count toward linked progress).
- Reminder roll-forward runs every 15 minutes, so a reminder for a newly due day can appear up to 15 minutes
  after the previous one fired.

## Last check results

Run on the tree of checkpoint `4a6b4ce` (identical to this commit apart from this file), 2026-12-19:

- `npm run typecheck`: pass.
- `npm run test -- --run`: 30 files, 257 tests passed.
- `npm run build`: pass.
- `cargo fmt --check`: pass.
- `cargo clippy --offline --all-features --all-targets -- -D warnings`: pass, no warnings.
- `cargo test --offline --all-features`: lib 266 passed (11 in `goals::tests`), bin 3, gate suites
  10 + 1 + 1 + 1 + 1 passed, 0 failed.

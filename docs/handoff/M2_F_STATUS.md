# M2 Agent F (Planner) status

Branch `m2/planner`, baseline `a6654e3`.

## Done and tested
- `src-tauri/migrations/011_planner.sql`: `daily_plans`, `daily_plan_priorities`, `daily_reviews`, `daily_review_items`, `focus_sessions` (partial unique index: one active), `focus_session_events`.
- `src-tauri/src/planner/` (`mod.rs` plans + day overview, `focus.rs`, `review.rs`, `tests.rs`): 8 unit tests pass (plans/revisions, DST 23/25 h, tray, overload + suggestions, focus state machine + retries, one-active DB invariant, breakdown, gate "end-of-day review preserves unfinished work").
- `db.rs` validate hook, `lib.rs` `pub mod planner`, `activity.rs` kinds `focus_session.completed`, `daily_review.completed`.
- Commands `commands/planner.rs`: `get_planner_day`, `save_daily_plan`, `start_focus_session`, `change_focus_session`, `submit_daily_review`; registered in `main.rs`, `build.rs`, `capabilities/main.json`.
- Last check: cargo fmt, clippy -D warnings, cargo test all pass (82 lib tests).

## In progress (frontend, uncommitted parts committed as WIP)
- `src/features/planner/`: contracts.ts, client.ts, query.ts, geometry.ts, focus.ts, review.ts, busy.ts, hooks.ts, Timeline.tsx written (not yet typechecked).
- Next: BlockPanel/AddBlock, Tray, PlanView, FocusTimer/FocusView, TodaysPlan, Breakdown donut, ReviewView, PlannerPage, planner.css, widgets (`focus-timer`, `todays-plan`), App.tsx listener, vitest tests.

## Contract requests
- None blocking. Review rolls/unplans tasks with direct SQL inside the review transaction (same precedent as `schedule::plan_task`); completion stays in the tasks module. A `tasks` in-transaction `set_planned_date` helper would remove that duplication.
- `busy.ts::useBusyIntervals` is the adapter for calendar events (lead wires Agent E's events at integration).

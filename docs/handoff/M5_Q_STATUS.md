# M5 Agent Q (Weekly Reset) status

Branch `m5/reviews`, baseline 5fc68f4. Main not merged in. The commit after the lead checkpoint 2be065c removes the temporary fixture-dump test that checkpoint saved.

## Done
- **`migrations/025_reviews.sql`** (adds only):
  - `weekly_review_priorities`: typed task, project, learning topic or goal; title snapshot; rank 0–9; note; `done_at`; revision. Only the column for the row's own type may hold a link, and it becomes NULL when the target is deleted. Each target appears at most once per review.
  - `weekly_review_highlights`: text up to 200 characters, plus an optional suggestion key.
  - `weekly_review_settings`: a singleton row holding the default skipped sections.
  - Freeze triggers: a completed review's week, zone, sections, snapshot, reflection and dates can never change. Its priorities and highlights cannot be inserted, deleted or re-titled. Only `done_at`, the journal link, `updated_at` and `revision` may still change.
- **`src-tauri/src/reviews/`**:
  - `mod.rs`: types, reads, history, overview, objectives, compare, priority candidates, `validate_schema`.
  - `week.rs`: live section data and stats.
  - `daily.rs`: `DailyReviewExtras` data.
  - `write.rs`: start or resume, edit, complete, save to the journal, check a priority off, reschedule, archive, settings.
  - `tests.rs`: 13 tests.
- **Start and resume**: the week is read in the user's IANA zone. A client id makes a retried start return the same review. A missed week can be reviewed up to 52 weeks back. There is one review per week (UNIQUE, and start resumes the week's existing review).
- **Live sections**:
  - Responsibilities: completed, unfinished, overdue and upcoming tasks, plus areas needing attention.
  - Projects: milestones reached, worked on, inactive for 14 days, next actions.
  - Learning: sessions, topics explored, resources consumed, topics to continue.
  - Personal: Explore items saved this week, reminders and calendar events for the next 7 days (via `calendar::list`), shopping marked "arrives in M6".
  - Inbox: open captures (private ones are titled "Private capture"; older than 14 days counts as forgotten) and `recommend::weekly_review_candidates`.
  - Finances: `{available: false, arrivesIn: "M6"}`.
  - Suggested highlights are drawn from the sections that are not skipped.
- **Actions**:
  - Priorities and highlights are full replacements with revision checks.
  - Reschedule changes the planned date only, through `tasks::reschedule_many`, after a task revision check.
  - Archive goes through `capture::inbox::set_archived` and `explore::set_archived`.
  - Every action requires a draft review.
- **Privacy**:
  - The reflection is private. It goes into the snapshot only with `includeReflection: true`.
  - It never appears in history, the widget, search or activity.
  - "Save to Journal" inserts a private `weekly` entry with plain SQL on 022 columns. Updating the linked entry needs `expectedEntryRevision`.
- **Complete**: freezes `snapshot_json` (version 1) and records `weekly_reset.completed` (operation id = review id, no metadata). A retried completion returns the review unchanged.
- **History, compare, settings**: history lists reviews newest first. Compare takes two completed snapshots and returns stat deltas and repeated priorities. Default skipped sections are configurable.
- **`commands/reviews.rs`** (14 commands, main window only, `setup` kept), each emitting its change scope:
  - `get_weekly_reset`, `get_weekly_review`, `start_weekly_review`, `edit_weekly_review`, `complete_weekly_review`
  - `save_weekly_reflection_to_journal` (emits `reviews` and `journal`)
  - `set_weekly_priority_done`
  - `reschedule_review_task` (emits `tasks` and `reviews`)
  - `archive_review_capture` (emits `capture` and `reviews`), `archive_review_explore_item` (emits `explore` and `reviews`)
  - `compare_weekly_reviews`, `update_weekly_review_settings`, `get_weekly_objectives`, `get_daily_review_extras`
- **Frontend `src/features/reviews/`**:
  - `WeeklyResetPage.tsx`, routes `#weekly-reset`, `/<id>`, `/history`, `/compare/<a>/<b>`.
  - `ReviewScreen`: stat cards, Highlights, Next Week Priorities, sections with Skip/Include, private reflection, Save Review.
  - Also `Panels`, `Sections`, `History` (history, default sections, compare), `widgets.tsx` (`weekly-objectives`), `DailyReviewExtras.tsx`, `logic.ts`, `contracts.ts`, `client.ts`, `query.ts`, `reviews.css`.
- **Tests**: shared fixture `contracts/fixtures/reviews.json` (generated from Rust, synthetic), the Rust wire-shape test, and `src/test/reviews.test.ts` plus `reviews-render.test.tsx` (18 tests).
- **Shared-file edits** (marked blocks only): main.rs, build.rs, capabilities/main.json, lib.rs, db.rs (`>= 25`), activity.rs (append `WeeklyResetCompleted`), App.tsx (`useReviewEvents()`), widgets/catalog.tsx.

## Remaining / not done
- `DailyReviewExtras` is not mounted. The lead mounts it, since planner files are off-limits to me.
- The journal entry is created by plain SQL, so it does not record O's `journal.entry_created` activity. The lead can call O's recorder at integration if one is wanted.
- The timeline (P) needs a title rule for `weekly_reset.completed` (entity `weekly_review`): use "Weekly Reset · week of <week_start>" and never the reflection.
- Goal priorities read `goals` core columns only. R's goal states (`active`, `paused`, `achieved`) are assumed as in 022.
- Not verified in the desktop app (no manual run). Rescheduling offers "Plan <next Monday>" and "Unplan"; there is no custom date picker yet.

## Wiring for the lead
1. In `src/features/planner/ReviewView.tsx`, inside the end-of-day review: `import { DailyReviewExtras } from '../reviews/DailyReviewExtras'` and render `<DailyReviewExtras date={day.date} />`. Its `timeZone` prop defaults to `systemZone()`.
2. Keep `useReviewEvents()` in App.tsx. It listens to reviews, tasks, projects, learning, capture, explore, calendar, reminders, recommendations, journal and planner.
3. Keep the marked blocks in main.rs, build.rs and capabilities when merging with O, P and R (all appended at the ends of their lists).
4. Merge conflicts are expected only in shared blocks: activity.rs kinds, db.rs hooks in version order, catalog lines.
5. For `m5_gate.rs`, gate items 3 and 4 are covered by `reviews::complete` + `reviews::snapshot` and by `edit` with `skippedSections`.

## Proposed ADR (ADR-05x Weekly Reset snapshots)
A completed weekly review is one frozen JSON snapshot (`snapshot_json`, version 1): the dated week data with skipped sections omitted, the chosen priorities with title snapshots, and the kept highlight texts. Triggers enforce the freeze. Priorities stay as rows so they can be checked off during the following week (`done_at` is the only mutable column), with links set NULL on target deletion. The private reflection lives in 022's `reflection` column and is copied into the snapshot only on explicit opt-in. It can be saved as a private `weekly` journal entry; updating that entry needs its revision. Actions on other modules go through their public functions; the single database worker makes the revision check before the call hold. Alternatives rejected: recomputing past reviews from live data (breaks history), and normalised snapshot tables (heavy for a read-only record).

## Last check results (after 0d90e2c)
- `npm run typecheck && npm run test -- --run && npm run build`: OK; 30 files, 258 tests passed; build OK.
- `cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features`: OK; lib 267 passed (13 reviews), other targets passed.

# M5 execution plan: Journal, timeline, Weekly Reset, goals and habits

Status: in progress (2026-12-19). Lead: integration owner. Baseline: the commit that adds this file.

Scope: ROADMAP M5 and PROJECT_BRIEF §16 (Journal), §17 (Weekly Reset), §18 (Activity Timeline), §22 (Goals and habits), §6 end-of-day review. Visual references: `docs/references/journal_workspace_mock_image.png`, `activity_timeline_mock_image.png`, `weekly_reset_mock_image.png`, `goals_habits_mock_image.png`.

## Shared contracts (lead-owned; agents do not edit)

| Contract | Files |
|---|---|
| Core rows (ADR-050):<br>- `journal_entries`: local date, seven entry types, optional title, body, mood and energy (1–5), privacy (**private by default**), per-entry `allow_rediscovery` (off by default).<br>- `goals`: six categories, area, optional target date, state (active, paused, achieved, dropped), progress mode (none, manual, target, linked), manual progress, target and current value, unit.<br>- `habits`: frequency (daily, weekly, or chosen weekdays), target count, time zone, state (active, paused), `show_streak` (off by default).<br>- `weekly_reviews`: one per week (`week_start` is that Monday), draft or completed, skipped sections, a frozen `snapshot_json` that is required once completed, a private reflection, an optional journal entry.<br>- Search: journal entries are indexed by **date title only, never by body**, and private entries never show their title. Goals and habits are indexed by name and description; completed reviews by week only. | `migrations/022_m5_core.sql`, `workspace::validate_m5_schema` |
| Routes `journal` (`#journal/<entryId>`, `#journal/day/<YYYY-MM-DD>`), `timeline`, `weekly-reset` (`#weekly-reset/<reviewId>`), `goals` (`#goals/<goalId>`, `#goals/habit/<habitId>`). Sidebar keys, change scopes `journal`, `timeline`, `reviews` and `goals`, widget workspaces, palette routes for `journal_entry`, `goal`, `habit` and `weekly_review`. | `src/app/routes.ts`, `src/lib/native.ts`, `layout::NAVIGATION_KEYS`, `src/widgets/registry.ts`, `src/features/search/palette.ts` |
| Migration slots: 023 journal (O), 024 timeline (P), 025 reviews (Q), 026 goals (R). Each owner replaces its placeholder, adding only (it never alters 001–022), and adds its `validate_schema` hook in `db.rs` in the marked block, in version order. | `src-tauri/migrations/023–026`, `src-tauri/src/db.rs` |

Shared files where each owner edits only its marked block:
- `src-tauri/src/main.rs` (handler list and setup);
- `src-tauri/build.rs` and `capabilities/main.json` (append commands);
- `src-tauri/src/lib.rs` (one `pub mod` line);
- `src-tauri/src/db.rs` (one validate hook);
- `src/app/App.tsx` (one listener hook);
- `src/widgets/catalog.tsx` (register lines);
- `src-tauri/src/activity.rs` (new kinds, append only; P also owns the recording-policy check in `insert`).

Anything else outside the owner's files goes to the lead.

## Privacy rules (all agents)

- Journal text, review reflections and private notes or captures never appear in global search, the timeline, activity metadata, Home widgets, recommendations, exports or review snapshots, unless the user explicitly includes them in that one place.
- Activity metadata never holds user text or amounts. Event titles are resolved at read time, and private entities show a generic title ("Journal entry", "Private note").
- Default to private. Ask for confirmation before any export that could include personal content.

## Ownership

| Agent | Branch | Owns |
|---|---|---|
| O Journal | `m5/journal` | `migrations/023_journal.sql`: templates (name and body, private), typed links to a task, project, milestone, learning topic, resource, calendar event or goal, attachments through managed `attachments`, tags.<br>`src-tauri/src/journal/`:<br>- CRUD with revision checks and client ids; archive and restore; permanent delete with confirmation, removing links and attachment references.<br>- Date navigation (entries by day and month), templates, links.<br>- An optional activity summary of a chosen day that the user inserts into the body (read-only SQL on `activity_events`, respecting `hidden_at` and private entities).<br>- In-page private search over the entry's title, body and tags (never the global index).<br>- Activity `journal.entry_created` with no text.<br>`commands/journal.rs`.<br>`src/features/journal/*`: Journal page per the mock (calendar navigation, entry list, editor with markdown text, mood and energy, tags, attachments, links, templates, privacy and rediscovery toggles, private search).<br>Home widget `journal` (today's prompt and Write; never shows entry text). |
| P Timeline | `m5/timeline` | `migrations/024_timeline.sql`: a recording policy per event kind (on by default, following the global Record activity setting), manual timeline entries (date, title, note, area, privacy).<br>`activity.rs` `insert`: also skip kinds the policy turns off.<br>`src-tauri/src/timeline/`:<br>- Queries for today, this week, this month and a date range, with filters by kind, project, learning topic and area, grouped by day.<br>- Search over resolved titles, with links to the originating entity; deleted or archived targets degrade to "Deleted item" or "Archived".<br>- Hide and unhide an event; delete an event or manual entry with confirmation.<br>- A daily-count heatmap.<br>- Export of a date range as JSON or CSV text, with private titles redacted and a confirmation step in the UI.<br>`commands/timeline.rs`.<br>`src/features/timeline/*`: Timeline page per the mock, plus a Settings card "Activity and timeline" (per-kind recording toggles; the lead mounts it).<br>Home widget `recent-activity`. |
| Q Weekly Reset | `m5/reviews` | `migrations/025_reviews.sql`: priorities (typed task, project, learning topic or goal, with a title snapshot, rank and note), default skipped sections (settings).<br>`src-tauri/src/reviews/`:<br>- Start or resume this week's draft.<br>- Live section data while drafting:<br>  - Responsibilities: completed, unfinished, overdue and upcoming tasks.<br>  - Projects: milestones reached, recent activity, inactive projects, next actions.<br>  - Learning: sessions, topics explored, resources consumed, topics to continue.<br>  - Personal life: saved Explore items, reminders, upcoming events.<br>  - Inbox: open captures and `recommend::weekly_review_candidates`.<br>  - Finances and shopping: "arrives in M6".<br>- Actions: choose priorities; reschedule a task (planned date only, through the tasks module); archive a capture or Explore item through their modules; a private reflection, optionally saved as a `weekly` journal entry by plain SQL on 022 columns.<br>- Complete: freeze the snapshot, which later changes never rewrite. Activity `weekly_reset.completed`.<br>- History list, open and compare two reviews; configurable sections (skip, with defaults).<br>`commands/reviews.rs`.<br>`src/features/reviews/*`: Weekly Reset page per the mock; Home widget `weekly-objectives`.<br>An end-of-day review extension component (`DailyReviewExtras`: completed today, focus planned versus actual, an optional journal link) for the lead to mount in the Planner review. |
| R Goals and habits | `m5/goals` | `migrations/026_goals.sql`: goal ↔ project, task, milestone and habit joins; habit occurrences (habit, local date, count, recorded at; unique per habit and date); pause history (paused at, resumed at).<br>`src-tauri/src/goals/`:<br>- Goals CRUD, states and progress modes (manual, target value, linked: the share of linked tasks and milestones that are done). Achieving a goal records `goal.reached`.<br>- Habits CRUD; log and unlog a day (idempotent).<br>- Frequency evaluation for daily, weekly and chosen weekdays. Paused periods are never counted as missed, and history is never erased.<br>- Heatmap data; an optional streak, computed only when `show_streak` is on.<br>- Optional reminders: a reminder time on the habit, delivered by creating the next one-off reminder with `reminders::create` (rolled forward in `setup` and after logging). Do not edit the reminders module.<br>`commands/goals.rs`.<br>`src/features/goals/*`: Goals page per the mock with goals, habits, a heatmap calendar and history.<br>Home widgets `habits-today` and `goals`. |

No agent edits another agent's files. Cross-agent needs go through the 022 core columns with plain SQL, or through public functions listed for the lead to wire.

## Rules

- Synthetic data only, and isolated temporary profiles in tests.
- Revision checks on every edit, client-generated ids for creates, and transactions for related changes.
- Change events go out after commit through `emit_changed`.
- Every surface has empty, loading and error states. Follow the DESIGN_SYSTEM tokens and the reference mocks.
- Errors keep their `field` (fixed in M4), so give specific messages for refused fields.
- No new dependencies, no network access, no external AI.
- Do not edit merged M1–M4 feature files; ask the lead for any hook you need.

## Per-agent checks (run in the worktree before reporting)

```
npm run typecheck && npm run test -- --run && npm run build
cd src-tauri && cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features
```

## M5 acceptance gate (ROADMAP)

1. Earlier permitted events (a task completed, a learning session, a resource saved) appear in the timeline; a kind turned off is not recorded.
2. No private journal text leaks: not in search, the timeline, activity metadata, widgets, exports or review snapshots.
3. Complete a weekly review, then change the underlying data; the stored snapshot stays the same.
4. Skip review sections.
5. Pause a habit without losing its history.

The lead writes `src-tauri/tests/m5_gate.rs` at integration and adds the M5 checks to `docs/MANUAL_VERIFICATION.md`.

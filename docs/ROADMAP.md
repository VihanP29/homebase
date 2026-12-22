# Homebase — Implementation roadmap

Status: planned. All core features in the [master specification](PROJECT_BRIEF.md) are committed. M0–M7 map to §32 phases 1–8 in order. Each module owns its full brief requirements even where these checklists summarize them. Sequence by dependencies, not importance; optional external integrations remain optional. Implement vertical slices, review at each gate, and update PROGRESS.md. Do not advance automatically after a milestone. Use synthetic fixtures until persistence, privacy and recovery are verified.

At each milestone deliver the applicable widgets (§§4, 19, 21), capture destinations (§7), timeline events (§§18, 28), global search entities and keyboard commands (§23) as their data becomes available. Check cross-module behavior against §24 and final acceptance against §33. User-optional integrations retain a place on the delivery plan.

## Definition of done (every slice)

- User can complete the actual workflow end to end, including empty/error/offline states and accessibility basics.
- Rust/application logic, SQLite persistence and real UI wired together; no hidden mock data or inert controls.
- Related views stay synchronized; restart preserves intended state. Validate data invariants and migrations.
- Relevant automated tests pass and build/type checks run; manually verify actual desktop app where possible. Report exact commands/results, not claims without evidence.
- Update architecture/schema/design notes, ADRs and progress; Git checkpoint with focused changes; disclose known limitations. No silently dropped requirements.

## M0 — Architecture and foundation

Dependencies include [AGENTS.MD](../AGENTS.MD), the master brief and supplied visual references. See the [ordered M0 plan and acceptance tests](M0_PLAN.md). M0 implementation is approved and partial. See [current evidence and manual tests](M0_VERIFICATION.md).

- [x] Finish toolchain verification, resolve packages, check licenses and advisories, record locks and validate the target build. Repository inspection and upstream review are documented. Live npm audit and a RustSec database comparison of all 396 locked crates found no advisories on 2026-12-15; all licenses are permissive.
- [x] Scaffold shell with sidebar/navigation, theme tokens, component gallery; build and launch desktop app.
- [x] SQLite setup, app/dev/test paths, ordered migrations, typed Rust commands/errors, repository test fixture.
- [x] Configurable activity recording, private defaults, transaction and rollback tests, post-commit invalidation. Prove persistent theme changes with a real Settings screen.
- [x] Working synthetic snapshot and staged restore, failure recovery and portable export design. Keep personal data out until verified.
- [ ] Build the widget registry, host and versioned configuration contract. Prove shared queries with two gallery widgets. Spike dashboard grid and board canvas, then record ADRs for persistence, widget/board engine, time semantics, search.

Gate: packaged offline settings save, restart and restore, migration and failure tests, keyboard and UI states, shared widget updates and recorded interaction trials all pass the M0 plan. Approve architectural choices before M1.

Source for the shell, database, commands, widgets and recovery harness is in place. The M0 checkboxes track verified completion. Both lockfiles, frontend and Rust checks, native build and standard Tauri packaging passed. Packaged smoke launch, Settings restart, recovery and synchronized widgets were verified. Registry advisory and license checks passed. Physical offline acceptance, the remaining manual accessibility and layout comparison, are open. The user approved ADR-016–025 on 2026-12-15.

## M1 — Capture, tasks and home (first usable release)

Depends on M0. Implement a minimal persistent task first, then render it in task screen and home; add complexity after synchronization works.

Approved by the user on 2026-12-16. Implemented in source. Slice 1 (2026-12-15) delivered persistent tasks. The remaining slices were built in parallel from baseline `adbcbdd` under the [M1 execution plan](M1_PLAN.md) and integrated on `main`. Every item below is in source with passing automated tests, and an end-to-end gate test (`src-tauri/tests/m1_gate.rs`) passes. The user approved the milestone. Results of the manual desktop check were not recorded in the agent session.

- [x] Areas, lists and tasks CRUD; categories/classes, status, optional due/planned dates, priority, subtasks, dependencies, tags, duplication, quick postponement and applicable links; archive/delete and history.
- [x] Today, Tomorrow, Upcoming, All, area/list, Someday, Completed, task Kanban view; inline creation/completion, bulk move/reschedule, inspector, filters and keyboard alternative.
- [x] Task completion transaction with durable transition history and activity when enabled; idempotent retries and reopen behavior.
- [x] Integrate the M0 registry with persisted sidebar order, configurable task list, priority tasks, Today focus, deadlines, quick links and notes; resize/reorder/duplicate/remove/configure; persist layout; narrow-window behavior.
- [x] Universal Quick Capture window + configurable native shortcut; raw offline capture, files and images with managed storage and verified backup, explicit paste and file import, Inbox tagging, bulk classification, source/date filters, conversion, duplicate handling and archive. Support tasks and standalone notes first. Extend routing as domains arrive.
- [x] Local command palette and FTS search for implemented entities; privacy-aware previews.
- [x] Backup and restore verified with populated tasks/layout and synthetic captures.

Gate: create categorized task via global capture, route to list, display in two widgets, complete in one, see both update, restart and restore. A user can run this as daily task manager.

## M2 — Daily Planner, calendar and reminders

Depends on M1 task data and events.

Accepted by the user to proceed to M3 on 2026-12-16. Desktop verification (3 runs, packaged `Homebase Verify.app`) passed every check except these open follow-ups: 2.17 HTML5 drag and drop under a physical mouse (unverified; synthetic drags do not complete), retests of 1.14 and 2.21 after the layout fixes in `b6caeb3`, and 1.2, the global shortcut pressed on a physical keyboard. See MANUAL_VERIFICATION.

- [x] Calendar day/week/month/agenda and upcoming deadlines, task calendar view, local events, deadlines, categories, all-day/TZ and recurrence semantics, ICS import/export.
- [x] Daily plans, priorities, unscheduled tray, drag into time blocks, resize/move, conflict warnings, keyboard schedule action, separate due/planned dates.
- [x] Home itinerary and upcoming events query same data; manual/intentional rescheduling.
- [x] Recurring tasks with distinct occurrence history, bounded materialization, edit series vs occurrence policy.
- [x] Reminder capture, personal reminder widget and native notifications while running, reconcile missed reminders at launch; explicitly document quit/background limits.
- [x] Focus sessions and timer widget, available-time indicators, optional overload suggestions, planned vs actual, end-of-day review and intentional rollover.

Gate: task due Friday scheduled Wednesday without changing due date; time block updates planner/calendar/home; recurring completion does not affect future occurrence; DST/overlap tests; end-of-day review preserves unfinished work.

## M3 — Projects and nested spatial boards

Depends on M1; M2 needed for scheduling integrations. Canvas spike accepted.

- [x] Projects overview/status, cover, objectives, milestones on the calendar, project capture, backlog, roadmap, next action, derived/manual progress, recent activity and decision log.
- [x] Project tasks link to same canonical task entities; create/complete from board and other views; optional milestone association.
- [x] Reusable board engine: root/sub-boards, pan/zoom, drag/resize, snap, notes, task/milestone widgets, images/attachments, links, placement references, keyboard/list alternative, breadcrumbs.
- [x] Custom spaces and pinned boards, Inbox placement, grouping, Kanban columns, decision logs, connectors, architecture diagrams, code snippets, tables, file references, templates; validate missing targets/cycle prevention.
- [x] Canonical resources, project links, basic URL/file captures and project board references. Reuse managed attachment storage and extend restore coverage. Enrich in M4.
- [x] Home widgets for active projects, next actions, milestones and project activity. Include projects and boards in search.

Accepted by the user on 2026-12-17. Desktop verification run 1 passed 27 checks. Fixes for 3.13, 3.15 and 3.23 are in `bd9727f`; their retest, 3.26–3.32 and a physical-mouse drag check remain follow-ups (MANUAL_VERIFICATION).

Gate: create project and nested board, place existing task twice, complete in one, both reflect change; removing placement retains task; restart preserves coordinates; attach file, backup/restore; test board nesting and performance.

## M4 — Learning, library, Explore and Free-Time Mode

Depends on M1 and M3 boards; M2 optional scheduling link.

- [x] Unified resource library with links/files, metadata retrieval optional/nonblocking, collections, tags, annotations, consumption state, resume when supported, favorites, broken links, conservative dedup and associations. Support note references, board collections and recently accessed widgets.
- [x] Learning topics/states, queue and widget, notes, questions, project and board topic links, prerequisites, paths, exercises, optional milestones, knowledge boards, resource links.
- [x] Learning session start/finish, notes/insights/next step, Continue Learning widget, search/activity integration; preserve informal curiosity without deadlines.
- [x] Explore collections for media, places, activities, hobbies, ideas; estimated duration/context/cost optional; experienced/archive and intentional conversion.
- [x] Free-Time Mode filters (time, energy, activity, indoor/outdoor, digital/physical, budget, optional location), explainable deterministic ranking, start/another/save for later/experienced/snooze/hide controls and saved places widget.
- [x] Forgotten-item resurfacing with cooldown, global disable, adjustable frequency, history reset, archive, no longer relevant, category exclusions, random and related discovery, persistent dismissal shared across surfaces; home and weekly-review hook.
- [x] Inbox conversion targets and quick capture for learning/resource/explore/project items; global search update.

Gate: save one video, link to project and topic without duplicates, record learning session and resume; 30-minute free-time recommendation respects duration and dismissal across restart; no obligation/deadline imposed on Explore.

Status 2026-12-18: all slices built and merged; the automated gate (`tests/m4_gate.rs`) passes. Desktop run 1: 24/26 passed; the 2 failures are fixed. The user approved M4 on 2026-12-19, with the retest of 4.5, 4.14 and 4.15 to follow.

## M5 — Journal, timeline, Weekly Reset, goals and habits

Depends on meaningful events from earlier milestones; M4 rediscovery. Weekly finance panel can show module not yet enabled until M6.

- [ ] Journal editor, date navigation, tags, custom templates, optional mood/energy, attachments, selected activity summaries and user-selected links. Protect raw journal captures, support private search and per-entry resurfacing consent.
- [ ] Personal Activity Timeline filters, date grouping, manual entries, search, originating links, history export, configurable recording, hide/delete, optional heatmap; redact private events and prevent preview leaks.
- [ ] Weekly Reset draft/complete flow: tasks, upcoming deadlines, project activity, learning, inbox/rediscovery, personal life; select priorities, reschedule/archive, reflection, configurable sections, searchable and comparable dated snapshots and weekly objectives widget.
- [ ] Goals and habit tracking, flexible frequency, pause/resume, calendar heatmap, occurrence history, related tasks/projects/milestones, optional reminders/streaks.
- [ ] Home journal, activity, review, goals/habits widgets; private defaults and consent for sensitive exports; end-of-day review enhancement.

Gate: earlier permitted events appear in timeline; no private journal text leaks; complete weekly review and see stable historical snapshot after later changes; skip sections; pause habit without losing history.

Status 2026-12-19: all slices built and merged; `tests/m5_gate.rs` passes. User directed M6 to begin; recorded as accepted with follow-ups (desktop checks 5.1–5.31 not yet run). Boxes stay unticked until desktop verification. Follow-up: rediscovery does not offer journal entries yet (consent flag stored).

## M6 — Everyday life and utility widgets

Depends on M1 widgets, M5 review/history.

- [ ] Manual financial transactions, categories, budgets, savings goals, subscription/bill tracking, CSV import preview/dedup/export; integer money/currency correctness.
- [ ] Finance overview, weekly/monthly summaries, purchase planning and dashboard spend, budget, bills, savings, category and subscription views with privacy toggle. Include budget, spending, bills and shopping needs in Weekly Reset, user-selected milestones on Timeline; no live bank dependencies.
- [ ] Shopping lists, grocery/essentials/wishlist, category/notes/quantity/cost/store/links, shopping capture, wishlist rediscovery and purchase history; optional confirmed expense conversion.
- [ ] Weather provider adapter with configurable location, current conditions, daily and weekly forecasts, freshness/cached offline display, network error handling; validate provider usage terms.
- [ ] World clocks, countdowns, birthdays/travel, photos, links, notes, custom filtered widgets, board shortcuts; configuration and layout tests.
- [ ] Extend Inbox routing, search, relevant timeline/review links for new modules.

Gate: add budget/expense with correct totals, mark shopping purchase and confirm one expense, repeat retry safely; offline cached weather marked stale; all core daily-life widgets usable.

Status 2026-12-20 · Accepted by user with desktop verification follow-ups. The four slices and lead integration are on main. Automated M6 gates passed and a packaged desktop smoke run covered the shopping-to-budget workflow. See [manual verification](MANUAL_VERIFICATION.md) for the full 6.x checklist.

## M7 — Product hardening and optional integrations

Integrated 2026-12-22. The combined Verify build passed the automated and local desktop gates. Release signing and device-specific checks remain open in the [acceptance ledger](M7_ACCEPTANCE.md).

- [x] Full backup/restore including attachments, integrity checks, rollback, portable exports with explicit approval of sensitive content; migration rehearsal from previous releases.
- [ ] Performance and accessibility pass with representative synthetic data, dark theme, keyboard-first and window resizing, screen-reader smoke test.
- [ ] Verify global shortcut/tray/reminders behavior on macOS, signing/packaging and clean installation/uninstall data semantics.
- [ ] Deliver opt-in external calendar sync starting read-only with explicit write/conflict policy, GitHub links, browser extension, macOS share menu and external drag/drop. Verify explicit clipboard and file import. Track platform obstacles as blockers.
- [x] Optional AI organization/recommendation assistance with explicit consent, no core dependency; provider failure and disabling tested.
- [x] Full cross-feature integration tests and product acceptance audit against PROJECT_BRIEF §§1–35, including all widget variants, search and command actions.

Gate: install cleanly, run full daily workflow offline, backup and restore, optional integrations fail without disrupting local features; all required product scope accounted for. Release notes distinguish implemented vs planned integrations.

## Cross-cutting acceptance scenarios

1. **Capture → act:** global capture offline → Inbox → task with source provenance → plan → complete from widget → timeline → weekly review. No duplicate entities.
2. **Project:** nested board with task, milestone, note, file and resource → shared completion → move layout → restart → restore backup.
3. **Learning and leisure:** resource linked to topic/project → session and next step → eligible suggestion → dismiss/snooze → correct resurfacing; no forced deadline.
4. **Personal administration:** shopping purchase → explicit expense confirmation → budget and review update; mixed currencies not silently summed.
5. **Privacy:** private journal/financial data hidden in previews and general activity; deletion removes affected index/recommendation/history as specified.
6. **Resilience:** kill app during write, failed metadata fetch, migration failure, missing attachment, DST change, duplicate conversion, unavailable integration, invalid backup. Recover without data loss or silent reset.

## Milestone execution template

Before work: inspect repo and progress, select smallest next unchecked slice, identify dependencies and impacted modules, propose changes/test plan. During work: implement functionality, migrations and tests together. After work: record command results, manual workflow, decisions, known limitations, progress, and next recommended slice; stop at approved boundary.

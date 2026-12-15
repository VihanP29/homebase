# Homebase — Implementation roadmap

Status: planned. All core features from PRODUCT_BRIEF are committed. Sequence by dependencies, not importance; optional external integrations remain optional. Implement vertical slices, review at each gate, and update PROGRESS.md. Do not advance automatically after a milestone. Use synthetic fixtures until persistence, privacy and recovery are verified.

## Definition of done (every slice)

- User can complete the actual workflow end to end, including empty/error/offline states and accessibility basics.
- Rust/application logic, SQLite persistence and real UI wired together; no hidden mock data or inert controls.
- Related views stay synchronized; restart preserves intended state. Validate data invariants and migrations.
- Relevant automated tests pass and build/type checks run; manually verify actual desktop app where possible. Report exact commands/results, not claims without evidence.
- Update architecture/schema/design notes, ADRs and progress; Git checkpoint with focused changes; disclose known limitations. No silently dropped requirements.

## M0 — Architecture and foundation

Dependencies: existing AGENTS.md and product brief; supplied reference images.

- [ ] Inspect repository, installed toolchain, Tauri target, dependency compatibility/licensing; document choices.
- [ ] Scaffold shell with sidebar/navigation, theme tokens, component gallery; build and launch desktop app.
- [ ] SQLite setup, app/dev/test paths, ordered migrations, typed Rust commands/errors, repository test fixture.
- [ ] Minimal activity event table/service and privacy defaults; transaction tests.
- [ ] Basic backup/export design and restore smoke test; no real personal data until verified.
- [ ] Spike dashboard grid and board canvas; record ADRs for persistence, widget/board engine, time semantics, search.

Gate: actual app launches offline; creates/reopens test DB; fresh/upgrade migration tested; shell navigation and UI states demonstrable. Approve architectural choices before M1.

## M1 — Capture, tasks and home (first usable release)

Depends on M0. Implement a minimal persistent task first, then render it in task screen and home; add complexity after synchronization works.

- [ ] Areas, lists and tasks CRUD; categories/classes, status, optional due/planned dates, priority, subtasks, dependencies/links as needed; archive/delete and history.
- [ ] Today, Tomorrow, Upcoming, All, area/list, Someday, Completed, board view; inline creation/completion, bulk move/reschedule, inspector, filters and keyboard alternative.
- [ ] Task completion transaction with durable activity event; idempotent retries and reopen behavior.
- [ ] Widget registry + configurable task list, Today focus, deadlines, quick links and notes; resize/reorder/duplicate/remove/configure; persist layout; narrow-window behavior.
- [ ] Universal Quick Capture window + configurable native shortcut; raw offline capture, attachments as supported, Inbox classification/conversion, duplicate handling and archive; begin with task/note targets, add others in later milestones.
- [ ] Local command palette and FTS search for implemented entities; privacy-aware previews.
- [ ] Backup and restore verified with populated tasks/layout and synthetic captures.

Gate: create categorized task via global capture, route to list, display in two widgets, complete in one, see both update, restart and restore. A user can run this as daily task manager.

## M2 — Daily Planner, calendar and reminders

Depends on M1 task data and events.

- [ ] Calendar day/week/month/agenda, local events, deadlines, categories, all-day/TZ and recurrence semantics, ICS import/export.
- [ ] Daily plans, priorities, unscheduled tray, drag into time blocks, resize/move, conflict warnings, keyboard schedule action, separate due/planned dates.
- [ ] Home itinerary and upcoming events query same data; manual/intentional rescheduling.
- [ ] Recurring tasks with distinct occurrence history, bounded materialization, edit series vs occurrence policy.
- [ ] Reminders and native notifications while running, reconcile missed reminders at launch; explicitly document quit/background limits.
- [ ] Focus sessions, planned vs actual, end-of-day review and rollover.

Gate: task due Friday scheduled Wednesday without changing due date; time block updates planner/calendar/home; recurring completion does not affect future occurrence; DST/overlap tests; end-of-day review preserves unfinished work.

## M3 — Projects and nested spatial boards

Depends on M1; M2 needed for scheduling integrations. Canvas spike accepted.

- [ ] Projects overview/status, cover, objectives, milestones, next action, derived/manual progress, recent activity and decision log.
- [ ] Project tasks link to same canonical task entities; create/complete from board and other views; optional milestone association.
- [ ] Reusable board engine: root/sub-boards, pan/zoom, drag/resize, snap, notes, task/milestone widgets, images/attachments, links, placement references, keyboard/list alternative, breadcrumbs.
- [ ] Grouping, connectors, architecture diagrams, code snippets, tables, file references, templates; validate missing targets/cycle prevention.
- [ ] Resource references support basic URL/file captures now; enrich in M4. Safe managed attachment storage and backup coverage.
- [ ] Home projects/next actions/milestones widgets and project activity, search.

Gate: create project and nested board, place existing task twice, complete in one, both reflect change; removing placement retains task; restart preserves coordinates; attach file, backup/restore; test board nesting and performance.

## M4 — Learning, library, Explore and Free-Time Mode

Depends on M1 and M3 boards; M2 optional scheduling link.

- [ ] Unified resource library with links/files, metadata retrieval optional/nonblocking, collections, tags, annotations, consumption state, conservative dedup and associations.
- [ ] Learning topics/states, questions, prerequisites, paths, exercises, optional milestones, knowledge boards, resource links.
- [ ] Learning session start/finish, notes/insights/next step, Continue Learning widget, search/activity integration; preserve informal curiosity without deadlines.
- [ ] Explore collections for media, places, activities, hobbies, ideas; estimated duration/context/cost optional; experienced/archive and intentional conversion.
- [ ] Free-Time Mode filters (time, energy, activity, indoor/outdoor, digital/physical, budget, optional location), explainable deterministic ranking, start/another/snooze/hide controls.
- [ ] Forgotten-item resurfacing with cooldown, per-category opt-out, persistent history and dismissal shared across surfaces; home and weekly-review hook.
- [ ] Inbox conversion targets and quick capture for learning/resource/explore/project items; global search update.

Gate: save one video, link to project and topic without duplicates, record learning session and resume; 30-minute free-time recommendation respects duration and dismissal across restart; no obligation/deadline imposed on Explore.

## M5 — Journal, timeline, Weekly Reset, goals and habits

Depends on meaningful events from earlier milestones; M4 rediscovery. Weekly finance panel can show module not yet enabled until M6.

- [ ] Journal editor, date navigation, templates, optional mood/energy, attachments and user-selected entity links; private defaults.
- [ ] Personal Activity Timeline filters, date grouping, manual entries, search, originating links, hide/delete, optional heatmap; redact private events and prevent preview leaks.
- [ ] Weekly Reset draft/complete flow: tasks, upcoming deadlines, project activity, learning, inbox/rediscovery, personal life; select priorities, reschedule/archive, reflection; historical snapshots.
- [ ] Goals and habit tracking, flexible frequency, pause, occurrence history, related tasks/projects/milestones, optional reminders/streaks.
- [ ] Home journal, activity, review, goals/habits widgets; opt-in privacy and export controls; end-of-day review enhancement.

Gate: earlier events appear in timeline; no private journal text leaks; complete weekly review and see stable historical snapshot after later changes; skip sections; pause habit without losing history.

## M6 — Everyday life and utility widgets

Depends on M1 widgets, M5 review/history.

- [ ] Manual financial transactions, categories, budgets, savings goals, subscription/bill tracking, CSV import preview/dedup/export; integer money/currency correctness.
- [ ] Finance overview and dashboard budget/bills widgets with privacy toggle; weekly reset spend/bills section; no live bank dependencies.
- [ ] Shopping lists, grocery/essentials/wishlist, quantity/cost/store/links, purchase history; optional confirmed expense conversion.
- [ ] Weather provider adapter with configurable city, freshness/cached offline display, network error handling; validate provider usage terms.
- [ ] World clocks, countdowns, birthdays/travel, photos, links, notes, custom filtered widgets, board shortcuts; configuration and layout tests.
- [ ] Extend Inbox routing, search, relevant timeline/review links for new modules.

Gate: add budget/expense with correct totals, mark shopping purchase and confirm one expense, repeat retry safely; offline cached weather marked stale; all core daily-life widgets usable.

## M7 — Product hardening and optional integrations

Depends on core slices; reliability work is ongoing, not deferred exclusively here.

- [ ] Full backup/restore including attachments, integrity checks, rollback, export portability and privacy; migration rehearsal from previous releases.
- [ ] Performance and accessibility pass with representative synthetic data, dark theme, keyboard-first and window resizing, screen-reader smoke test.
- [ ] Verify global shortcut/tray/reminders behavior on macOS, signing/packaging and clean installation/uninstall data semantics.
- [ ] Optional read-only calendar import/sync then explicit write/conflict policy; GitHub repository/issue links; browser extension and OS share entry points if supported.
- [ ] Optional AI organization/recommendation assistance with explicit consent, no core dependency; provider failure and disabling tested.
- [ ] Full cross-feature integration tests and product acceptance audit against PRODUCT_BRIEF.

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

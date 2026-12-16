# M1 execution plan — remaining slices

Status: integrated on `main` 2026-12-16; desktop UI verification pending (see PROGRESS). Was: in progress (2026-12-15). Slice 1 (persistent tasks, `44efe10`) is complete in source. This plan covers the rest of [ROADMAP M1](ROADMAP.md#m1--capture-tasks-and-home-first-usable-release). Parallel work starts from the baseline commit that adds this file.

## Integration owner and shared contracts

The lead agent owns architecture, integration and every shared contract below. Implementation agents do not edit these files except where a row grants them a marked section.

| Shared contract | File(s) | Rule |
|---|---|---|
| Migration order | `src-tauri/src/db.rs` (`MIGRATIONS`, `SCHEMA_VERSION = 8`, `validate_profile` hooks) | Lead only. Each owner fills its reserved migration and its `validate_*schema` hook. |
| Shared schema | `migrations/004_shared.sql`, `src-tauri/src/tags.rs` | Lead only. `tags` (normalized unique name) and `activity_events.area_id`. |
| Reserved migrations | `005_task_details.sql` A, `006_capture.sql` B, `007_layout.sql` C, `008_search.sql` D | Owner only. Unreleased, so owners may rewrite their own file until integration. Reference only tables from 001–004 or their own file. |
| Activity kinds | `src-tauri/src/activity.rs` | Lead. `TaskCompleted`, `TaskReopened`, `InboxConverted` exist. Request others in the report. |
| Native shell | `src-tauri/src/main.rs`, `src-tauri/src/commands/mod.rs` | Lead. Owners add their command paths only in their marked block of `generate_handler!`. |
| Window access | `authorize(label, MAIN \| MAIN_AND_CAPTURE)` in `main.rs` | Capture-window commands use `MAIN_AND_CAPTURE`; all others `MAIN`. |
| Change events | `emit_changed(&window, scope)`; TS `ChangeScope` | Scopes `settings`, `tasks`, `capture`, `layout`, `search`. Emit only after commit. Events reach every window. |
| Window security | `secured(builder)` in `main.rs` | Every new window must be built through it. |
| Permissions | `src-tauri/build.rs` command list, `capabilities/*.json` | Owners append their commands. B owns the new `capabilities/capture.json`. |
| Dependencies | `package.json`, `Cargo.toml`, both lockfiles | Only B may add `tauri-plugin-global-shortcut` (official, MIT/Apache-2.0). No other new dependency without lead approval. |
| External links | `open_external_url` command, `openExternal(url)` in `native.ts` | Lead. Main window, http(s) only. Use it for captured URLs and quick links. |
| Routes | `src/app/routes.ts` | Lead. Hash form `#route/param`: `#tasks/<taskId>`, `#inbox/<itemId>`, `#notes/<noteId>`. `appEvents.openPalette` / `openCapture` window events. |
| Typed calls | `src/lib/native.ts` (`command`, `isNull`, `listenForChange`) | Lead, except the `taskClient` block (A). Other features define clients in their own folder. |
| Validators | `src/lib/contracts.ts` (`object`, `isId`, `isInstant`, `isRevision`, `nullable`, `isLocalDate`, `commandError`) | Lead, except the Tasks section (A). Other features put contracts in their own folder. |
| Design tokens | `src/styles/base.css` | Lead. Owners add styles in a CSS file inside their own folder and use existing tokens only. |
| Task insert | `tasks::insert(&Transaction, NewTask, now)` | A keeps this signature so Inbox conversion can create a task in its own transaction. |
| Task row | `TaskRow`/`QuickAdd` props in `src/features/tasks/TaskRow.tsx` | A keeps existing props working (widgets use them). New props are optional. |

## Ownership and scope

| Owner | Files | Scope (from ROADMAP M1 and PROJECT_BRIEF §§4, 5, 7, 23) |
|---|---|---|
| A — Tasks | `005_task_details.sql`, `src-tauri/src/tasks.rs` (+ `tasks/` submodules), `src-tauri/src/commands/tasks.rs`, Tasks sections of `contracts.ts`/`native.ts`, `src/features/tasks/**`, `contracts/fixtures/tasks.json`, `src/test/tasks*.test.ts` | Areas and lists CRUD (create, rename, color, reorder, archive); subtasks, dependencies (no cycles), task tags, estimate, Someday, Kanban stage; duplication, quick postponement, bulk move/reschedule/complete/archive; archived view, restore, confirmed permanent delete; completion history in the inspector; views Today/Tomorrow/Upcoming/All/area/list/Someday/Completed/Kanban; filters; keyboard alternative; `#tasks/<id>` deep link. |
| B — Capture | `006_capture.sql`, `src-tauri/src/capture.rs` (+ `capture/`), `src-tauri/src/commands/capture.rs`, `capabilities/capture.json`, CSP `img-src` in `tauri.conf.json`, global-shortcut dependency, `src/features/{inbox,notes,capture}/**`, `src/widgets/NoteWidget.tsx`, `src/widgets/CaptureWidget.tsx`, `contracts/fixtures/capture.json`, `src/test/capture*.test.ts` | Inbox items (raw text/URL/file, source, captured date, privacy), tags, filters by source and date, bulk classify/archive, duplicate detection, single-use transactional conversion to task or standalone note with provenance; standalone notes; managed attachment storage for files and images (explicit paste, drop and file import) with orphan cleanup; Quick Capture window and configurable global shortcut while the app runs; Notes workspace; note and quick-capture widgets (lead registers them). |
| C — Dashboard | `007_layout.sql`, `src-tauri/src/layout.rs`, `src-tauri/src/commands/layout.rs`, `src/features/home/**`, `src/widgets/**` except B's two files, `src/app/Sidebar.tsx`, `src/dev/**`, `src/test/layout*.test.ts` | Persisted layouts, widget instances and breakpoint placements (ADR-020/024 CSS Grid); Customize mode with staged draft, Done (atomic, revision-checked) and Cancel; add/configure/duplicate/remove/resize/reorder/collapse with pointer and keyboard; restore default; narrow-window behavior; configurable task list, priority tasks, Today focus, deadlines and quick links widgets; persisted sidebar order. |
| D — Search | `008_search.sql`, `src-tauri/src/search.rs`, `src-tauri/src/commands/search.rs`, `src/features/search/**`, `src/test/search*.test.ts` | ADR-019 `search_documents` + external-content FTS5 with triggers, backfill and rebuild; tasks indexed first; privacy filter before results and snippets; search command; Cmd+K command palette with keyboard navigation, navigation and create-task actions, `appEvents.openCapture` dispatch. |
| Lead | Shared contracts above, `src/features/settings/DataSettings.tsx`, `recovery.rs`, docs | Integration; search triggers for notes and captures; conversion tag carry-over; widget registration for B; backup and restore with attachments and a Settings flow; full verification; ROADMAP/PROGRESS/DECISIONS. |

## Rules for every agent

- Work only in your assigned worktree and branch. Commit there. Do not push, merge or edit other worktrees.
- Use synthetic data. Dev profiles live in the worktree's `.homebase-dev/`, tests use temporary directories.
- Follow `AGENTS.MD`, `docs/ARCHITECTURE.md` §4 (command contract), `docs/DATA_MODEL.md` conventions and `docs/DESIGN_SYSTEM.md`. Real interactions only, with empty, loading and error states. No placeholder controls.
- Before reporting: `npm run typecheck`, `npm run test -- --run`, `npm run build`, and in `src-tauri`: `cargo fmt --check`, `cargo clippy --all-features --all-targets -- -D warnings`, `cargo test --all-features`. Report exact results, changed files, schema, commands and open issues. Do not edit PROGRESS.md or ROADMAP.md.

## Acceptance (ROADMAP M1 gate)

Create a categorized task via global capture, route it to a list, display it in two widgets, complete it in one and see both update, restart, and restore a backup. A user can run Homebase as a daily task manager.

# M3 execution plan: Projects and nested spatial boards

Status: in progress (2026-12-16). Lead: integration owner. Baseline: the commit that adds this file.

Scope: ROADMAP M3; PROJECT_BRIEF §8 (Projects), §9 (Nested Project Workspaces), §14 (basic Library: canonical resources only, enriched in M4), §24 (cross-module). Visual references: `docs/references/projects_overview_mock_image.png`, `project_board_mock_image.png`, `project_board_concept_mock_image.png`, `milanote_user_reference.webp`, `library_resources_mock_image.png`. Board engine: React Flow (`@xyflow/react` 12, ADR-025) with custom DOM nodes and a list/keyboard alternative; `src/dev/BoardTrial.tsx` and `src/dev/geometry.ts` are the accepted spike to learn from (copy, do not import from `src/dev`).

## Shared contracts (lead-owned; agents do not edit)

| Contract | Files |
|---|---|
| Core rows: `boards` (tree via `parent_board_id`, kind `project`/`space`, pinned, viewport), `projects` (one root board each, status, area, cover attachment, progress mode, manual progress, last worked), `milestones` (per project, due date, open/done), `tasks.project_id` + `tasks.milestone_id`, `resources` (canonical link or file; `normalized_url` UNIQUE for duplicate detection), `project_resources (project_id, resource_id, created_at)`, `board_items` (one placement; typed nullable FK per reference kind, `ON DELETE SET NULL` leaves a "missing" card; content kinds keep bounded JSON), `board_connectors`. Search arms and triggers for project, board, milestone, resource. ADR-041. | `migrations/013_workspace.sql` |
| Board tree rules: `workspace::insert_board` (child inherits kind, depth ≤ 32), `ancestors` (breadcrumbs), `would_cycle`, `project_of_board`; typed `EntityRef` + `exists`/`require` for placement targets. | `src-tauri/src/workspace.rs` |
| Attachments stay in managed storage (`capture::attachments::store`); orphan cleanup keeps files referenced by resources, project covers and board items; backups already include every attachment row. | `capture/attachments.rs` |
| Routes `projects` (`#projects/<projectId>`), `boards` (`#boards/<boardId>`), `library` (`#library/<resourceId>`); sidebar keys; change scopes `projects`, `boards`, `resources`; widget workspaces; palette routes for project, board, milestone, resource. | `src/app/routes.ts`, `src/lib/native.ts`, `layout::NAVIGATION_KEYS`, `src/widgets/registry.ts`, `src/features/search/palette.ts` |
| Migration slots: 014 projects (H), 015 boards (I), 016 resources (J). Each owner replaces its placeholder (it may add columns, tables, indexes and triggers; it never alters 013) and adds its `validate_schema` hook in `db.rs` in the marked block. | `src-tauri/migrations/014–016`, `src-tauri/src/db.rs` |

Shared files where each owner edits only its marked block: `src-tauri/src/main.rs` (handler list and setup), `src-tauri/build.rs` and `capabilities/main.json` (append commands), `src-tauri/src/lib.rs` (one `pub mod` line), `src-tauri/src/db.rs` (one validate hook), `src/app/App.tsx` (one listener hook), `src/widgets/catalog.tsx` (register lines), `src-tauri/src/activity.rs` (new kinds, append only). Anything else outside the owner's files goes to the lead.

## Ownership

| Agent | Branch | Owns |
|---|---|---|
| H Projects | `m3/projects` | `migrations/014_projects.sql` (objectives, success criteria, roadmap phases, decision log entries, task dependencies within a project); `src-tauri/src/projects/` (project CRUD creating its root board through `workspace::insert_board` in the same transaction; status changes; archive/restore; milestones CRUD and completion; derived progress from tasks or milestones, or manual; next action = highest-priority open project task, or pinned; backlog = open project tasks without a planned date; recent activity from `activity_events` joined to project tasks and milestones; decision log; project capture creating a canonical task, note or resource linked to the project; `last_worked_at` touched on project work); `commands/projects.rs`; `src/features/projects/*`: Projects overview with status tabs (Active, Planned, On hold, Someday, Completed, Archived) and cards (cover or abstract art, description, status, current milestone, next action, task completion, last worked, resource count), project page with tabs Overview, Tasks, Milestones, Roadmap, Decisions, Resources and Board (Board tab links to `#boards/<rootBoardId>`); create/complete project tasks (normal tasks with `project_id`, optional milestone); milestones exposed as a TS hook `useMilestonesInRange(from, to)` for the calendar layer (the lead wires it); Home widgets `active-projects`, `next-actions`, `milestones`, `project-activity`. |
| I Boards | `m3/boards` | `migrations/015_boards.sql` (board templates, anything else board-only); `src-tauri/src/boards/` (board CRUD for sub-boards and custom spaces via `workspace::insert_board`; move/reparent with `would_cycle`; pin/sort; viewport save; placements CRUD with revision checks: create a reference placement for an existing entity (validated with `workspace::require`), create content items (note card = canonical note; task card created on a board = canonical task with `project_id = project_of_board`; code snippet, table, shape, label, Kanban column, group, decision log as bounded JSON with validation), move/resize/z-order in one batched transaction, snap to grid in the UI, group membership, connectors CRUD, remove placement (never deletes the entity), "missing" state for dangling references; templates (software project, blank, architecture); Inbox placement (place an Inbox item on a board, or convert it into a board card); board card counts for nested-board cards); `commands/boards.rs`; `src/features/boards/*`: React Flow board with pan/zoom, drag/resize, snap, multi-select, connectors and arrows, custom DOM nodes for every kind (task card with live completion shared with every other view, milestone card, note card, image/file card, link card, sub-board card with card count, code, table, Kanban column, group, decision log, architecture shape), expanded view for a card, breadcrumbs from `ancestors`, toolbar (+ Add card, zoom − % + Fit), list/keyboard alternative listing every item with move/resize/open/remove controls, Boards page listing custom spaces and pinned boards; Home widget `pinned-boards`. Performance: 500 items pan/zoom without jank (reuse the spike's frame sample in a dev-only check). |
| J Resources | `m3/resources` | `migrations/016_resources.sql` (resource tags, favorites, reading status, last opened; project links use 013's `project_resources`); `src-tauri/src/resources/` (create from URL with normalization and duplicate detection returning the existing resource, create from file via managed attachments, edit, archive/restore, link/unlink to projects, list by project, open tracking, broken-link state set by a user-initiated check only, no background network); `commands/resources.rs`; `src/features/resources/*`: basic Library page (list, filter by type/project/favorite, search box), resource detail with notes, project link controls, a `ResourcePicker` component the boards and projects use to place or link an existing resource, URL/file capture conversion from the Inbox into a resource (through a public Rust function the lead wires into `capture/convert.rs`). |

No agent edits another agent's files. Cross-agent needs go through each agent's public Rust function or TS client written against this plan, wired by the lead at integration if the other branch is not merged yet. In particular: I places projects' milestones and J's resources through `workspace::EntityRef` and reads display data with plain SQL on 013 columns; H lists and counts project resources with SQL on 013's `project_resources` and `resources`; J owns the link/unlink commands and the `ResourcePicker`, and H mounts the picker after integration (until then H shows the linked list read-only).

## Rules

- Synthetic data only. Isolated temporary profiles in tests.
- Revision checks on every edit. Client-generated ids for creates. Transactions for related changes (a project and its root board; a board card and its canonical task).
- Change events go out after commit through `emit_changed`. A task completed on a board emits `tasks` too, so every task view refreshes.
- Every surface has empty, loading and error states. Follow DESIGN_SYSTEM tokens and the reference mocks.
- No new dependencies without asking the lead. No network fetches for link previews in M3 (M4 enriches); a link card shows title, host and the user's notes.
- Do not edit merged M1/M2 feature files; ask the lead for any hook you need (for example a project picker in the task inspector).

## Per-agent checks (run in the worktree before reporting)

```
npm run typecheck && npm run test -- --run && npm run build
cd src-tauri && cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features
```

## M3 acceptance gate (ROADMAP)

1. Create a project and a nested board.
2. Place an existing task twice; complete it in one placement; both reflect the change.
3. Removing a placement keeps the task.
4. Restart preserves coordinates.
5. Attach a file, back up and restore; the file returns.
6. Board nesting (cycle refusal, depth bound, breadcrumbs) and performance tests pass.

The lead writes `src-tauri/tests/m3_gate.rs` at integration and extends `docs/MANUAL_VERIFICATION.md` with M3 checks.

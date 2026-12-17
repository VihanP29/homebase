# M3 Agent H (Projects): status

Branch `m3/projects`, baseline `4636e2c`. Scope: M3_PLAN "H Projects" row.

## Done

- **Migration 014** (`src-tauri/migrations/014_projects.sql`): `projects.pinned_task_id` (pinned next action, `ON DELETE SET NULL`); `project_objectives` (objectives and success criteria, checkable `met_at`); `project_phases` (roadmap, optional local date range, planned/active/done); `project_decisions` (never deleted; `superseded` status keeps history); `project_notes` (canonical notes linked to a project); indexes `projects_by_status`, `tasks_by_milestone`. 013 is untouched. `db.rs` validates it from version 14 (marked block).
- **Rust `projects` module** (`src-tauri/src/projects/`):
  - `rules.rs` (pure): progress in each mode (tasks, milestones, manual; 0 when there is nothing to count); next action (pinned while it is open and in the project, otherwise the highest-priority open task that is not Someday and not blocked by an open dependency, ties by deadline, then planned date, then task order); backlog (open tasks with no planned date); current milestone (first open milestone by due date, undated last).
  - `write.rs`: create project + root board via `workspace::insert_board` in one transaction (idempotent retry; conflict on other content or a board another project owns); edit with a revision check (area, pinned task, image cover validated; renaming also renames the root board unless the user renamed it); archive/restore (the root board is archived and restored with it, so both leave and return to search; tasks, milestones and decisions are untouched; an archived project is read-only); milestone create/edit/complete/reopen/archive (completion is a no-op when repeated, and records `project.milestone_completed`); project tasks are normal `tasks` rows created through `tasks::insert_detailed` plus `project_id`/`milestone_id` in the same transaction (land in the project area's first list when the project has an area); `set_task_project` moves a task in or out of a project/milestone and bumps the task revision; project capture creates a linked task (first line becomes the title, the rest the notes) or note.
  - `planning.rs`: objectives, phases, decisions CRUD with revision checks and per-project bounds.
  - `read.rs`: overview (every project with derived card values), detail, activity (from `activity_events` joined to project tasks, milestones, decisions and the project), milestones in a date range, task→project link.
  - `last_worked_at` moves forward on project work without bumping the revision; the read value is the later of that and the latest change to a project task, so completing a task anywhere counts.
- **Activity kinds** (append-only in `activity.rs`): `project.created`, `project.status_changed`, `project.archived`, `project.restored`, `project.milestone_completed`, `project.milestone_reopened`, `project.decision_recorded`.
- **Commands** (`commands/projects.rs`, `setup` kept): `get_projects`, `get_project`, `get_task_project`, `get_project_activity`, `get_milestones_in_range`, `create_project`, `edit_project`, `set_project_archived`, `create_milestone`, `edit_milestone`, `set_milestone_status`, `set_milestone_archived`, `create_project_task`, `set_task_project`, `capture_to_project`, `create_project_objective`, `edit_project_objective`, `delete_project_objective`, `create_project_phase`, `edit_project_phase`, `delete_project_phase`, `create_project_decision`, `edit_project_decision`. They are registered in the marked blocks of `main.rs`, `build.rs` and `capabilities/main.json`. Writes emit `projects` after a change; project tasks also emit `tasks`; create/edit/archive emit `boards`; note capture emits `capture`.
- **Frontend** (`src/features/projects/`): `contracts.ts` (types and exact-shape runtime guards), `client.ts`, `query.ts` (queries, writes always reconciled, optimistic project-task completion through `taskClient.setStatus`, `useProjectEvents`, **`useMilestonesInRange(from, to)`** for the calendar), `rules.ts` (pure view logic), `ProjectsPage.tsx` (overview with Active/Planned/On hold/Someday/Completed/Archived tabs and counts; cards with cover or abstract art, description, status, progress, current milestone, next action, last worked, resource count; New project dialog), `ProjectView.tsx` (header, keyboard tabs Overview/Tasks/Milestones/Roadmap/Decisions/Resources with a Board link to `#boards/<rootBoardId>`, edit dialog including progress mode and cover upload, archive with confirmation, restore), `OverviewTab.tsx`, `ProjectTasks.tsx`, `MilestonesTab.tsx`, `PlanningTabs.tsx`, `ProjectCover.tsx`, `TaskProjectPicker.tsx`, `widgets.tsx`, `projects.css`. Deep links: `#projects/<id>` and `#projects/<id>/<tab>`.
- **Home widgets** registered in `widgets/catalog.tsx` (marked block): `active-projects`, `next-actions`, `milestones`, `project-activity`.
- `App.tsx` mounts `useProjectEvents()` in the M3 block.

## Test results (last run, 2026-12-16)

- `npm run typecheck`: passes. `npm run test -- --run`: 17 files, 151 tests passed (15 are new project tests: `src/test/projects.test.ts` has 9, `src/test/projects-render.test.tsx` has 6). `npm run build`: passes.
- `cargo fmt --check` and `cargo clippy --offline --all-features --all-targets -- -D warnings`: clean.
- `cargo test --offline --all-features`: 165 passed: lib 150 (19 of them in `projects::tests`), bin 3, foundation 10, m1_gate 1, m2_gate 1.
- Not done: I did not click through the workflows in the running desktop app. Only render smoke tests and Rust use-case tests cover them.

## Remaining / known limits

- **Resources tab is read-only.** Linking and unlinking belong to Agent J's `ResourcePicker`. Mount it in `ResourcesTab` (`src/features/projects/PlanningTabs.tsx`) after integration. Project capture of a *resource* is also left to J's create-from-URL function.
- The project task list shows dependencies ("Blocked by …") and adds them through `taskClient.addDependency`. Removing a dependency stays in the task inspector.
- Board placements of project tasks or milestones are Agent I's work. This branch only creates the root board.
- There is no manual sort order for projects, milestones or phases. Projects sort by creation order, milestones by due date, phases by start date.
- Activity appears only while activity recording is on (Settings). The empty state says so.

## Wiring needed from the lead

1. **Task inspector:** mount `<TaskProjectPicker taskId={task.id} />` from `src/features/projects/TaskProjectPicker.tsx` in `src/features/tasks/TaskInspector.tsx` (a "Project" field). It reads `get_task_project` and writes `set_task_project`.
2. **Calendar milestone layer:** use `useMilestonesInRange(from, to)` from `src/features/projects/query.ts` (`from` inclusive, `to` exclusive local dates; each item has `projectId`, `projectName`, `title`, `dueDate`, `status`, `revision`). Link items to `#projects/<projectId>/milestones`.
3. **Agent J:** mount `ResourcePicker` in `ResourcesTab`; J's link/unlink should emit `resources` (project views already refresh on it).
4. **Agent I:** board milestone cards can complete through `set_milestone_status` (`{ id, expectedRevision, status }`). Task cards on project boards should set `project_id` through `projects::create_task` or the same SQL.
5. **Design tokens:** the category tints used for abstract cover art are scoped in `projects.css` (and in `tasks.css` by Agent A). Promote them to `base.css`.
6. **Proposed ADR (for DECISIONS.md):** "Project derived values (progress, next action, backlog, current milestone, last worked) are computed in Rust on read from canonical tasks and milestones, never stored. The only stored inputs are `progress_mode`, `manual_progress`, `pinned_task_id` and `last_worked_at`. A project's root board is archived and restored with the project." Rationale: no drift between the cards, the page and the widgets, and every task surface stays authoritative.

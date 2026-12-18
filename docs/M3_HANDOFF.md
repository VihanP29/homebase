> **Closed 2026-12-17.** All three branches are merged and integrated; see PROGRESS. The rest of this file is kept for history.

# M3 handoff (paused 2026-12-17 for a usage limit)

Resume with: "resume M3 from docs/M3_HANDOFF.md".

## State of `main` (latest commit includes this file)
- Baseline `4636e2c`: migration 013, `workspace.rs`, routes, plan ([M3_PLAN](M3_PLAN.md)), ADR-041.
- **J Resources merged** (`46c3062`) plus Inbox "Resource" conversion wired and ADR-042 (`0e36ebb`).
- **H Projects merged** (`35e4558`). All checks passed after the merge: 163 frontend and 176 Rust tests, typecheck, build, fmt, clippy.
- Worktrees for J and H: J removed; H at `.claude/worktrees/m3-projects` can be removed (`git worktree remove`).

## I Boards: NOT merged, unfinished
- Branch `m3/boards`, worktree `.claude/worktrees/m3-boards`. The agent stopped at the usage limit.
- Committed and tested by the agent: migration 015, `src-tauri/src/boards/` (23 tests), `commands/boards.rs`, the TS contracts, client, queries, geometry, card nodes and canvas (`24e17a4`).
- The lead checkpointed the remaining unfinished UI files as `92fd9d4` (AddCard, BoardScreen, BoardsList, ExpandedCard, ItemList, PerfCheck, boards.css, widgets, and edits to App.tsx, BoardsPage and catalog). These are **unreviewed and may not build**.
- To resume, run the checks in the worktree and finish the frontend per its status file `docs/handoff/M3_I_STATUS.md` and its M3_PLAN row. Either resume the agent if the same session is still open, or start a new one with the same prompt and a note to continue from `92fd9d4`. Review it (scope, no risky patterns), then merge. Expect marked-block conflicts in main.rs, build.rs, capabilities/main.json, db.rs, App.tsx and widgets/catalog.tsx; resolve them by union, with db.rs hooks in version order 14, 15, 16.

## Lead integration still to do
1. Mount `<TaskProjectPicker taskId={task.id} />` (`src/features/projects/TaskProjectPicker.tsx`) in `src/features/tasks/TaskInspector.tsx`, next to `<RecurrenceEditor …/>` (line ~148).
2. Replace the read-only list in `ResourcesTab` (`src/features/projects/PlanningTabs.tsx`) with `<ProjectResources projectId={detail.summary.id} readOnly={detail.summary.archivedAt !== null} />` from `../resources/ProjectResources`.
3. Calendar milestone layer: `useMilestonesInRange(from, to)` from `src/features/projects/query.ts` (from inclusive, to exclusive). Link to `#projects/<projectId>/milestones`.
4. After I merges, swap I's fallback resource picker for J's `ResourcePicker`. Milestone cards complete through `set_milestone_status`.
5. Promote category tints from `projects.css`/`tasks.css` to `base.css` (H's suggestion).
6. Add ADRs: H's proposal (derived project values computed on read; the root board follows its project's archive state; see `docs/handoff/M3_H_STATUS.md` on `m3/projects`) and I's. Add tables 014–016 to DATA_MODEL.md.
7. Write `src-tauri/tests/m3_gate.rs`:
   - project plus nested board;
   - the same task placed twice, completed once, both placements updated;
   - removing a placement keeps the task;
   - coordinates survive a restart;
   - an attached file survives backup and restore;
   - a cycle or depth violation is refused.
8. Add M3 checks to `docs/MANUAL_VERIFICATION.md`. J's suggestions: add a link twice, add a file, link to a project, archive/restore, convert an Inbox URL, back up and restore with a file resource. Add the projects and boards flows.
9. Update PROGRESS and ROADMAP (M3 stays partial until the user verifies), then stop at the M3 boundary.

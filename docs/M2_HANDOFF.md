# M2 handoff: resume after an interruption

**Closed 2026-12-16:** all three branches are merged and integrated (see PROGRESS, M2 integration). Kept as a record.

Snapshot taken 2026-12-16 while three agents were still running and usage limits were near. Agents may have committed more since. **Always re-check the branches (step 1) before acting on this table.**

## Update (resume session, 2026-12-16)

- G (`m2/reminders`, `03d6eb4`) and F (`m2/planner`, `b9a3443`) finished their scope. Each passed all checks in its own copy. The lead reviewed both (scope, shared-file edits, capabilities, risky patterns: clean) and merged them into `main` (`9e55fb9`, `d7582f3`).
  - `main` after the merges: 117 frontend tests and 121 Rust tests pass (107 lib); typecheck, build, fmt and strict Clippy pass.
  - Build warning: the main JS chunk is 525 kB. Split it with lazy routes at integration.
- Lead contract requests done (`6d10006`): restore emits all M2 scopes; `planner` and `calendar` widget workspaces; `calendar_event` in the palette.
- E (`m2/calendar`) was resumed. The Rust side (schema, rules, ICS, 9 commands) was committed. The frontend was in progress.
- Remaining after E: merge E; reconcile `calendar/rule.rs` with `recurrence/rule.rs`; feed events into `planner/busy.ts`; FK `reminders.calendar_event_id`; record ADR-036 (G's proposed text in `docs/handoff/M2_G_STATUS.md` on `m2/reminders`, now on `main`); the M2 gate test; docs; lazy routes.

## State (original snapshot)

- `main` holds the M2 baseline `a6654e3` (time semantics, `time_blocks`, routes, the notification plugin, the [M2 plan](M2_PLAN.md)) plus the progress commit. All checks passed at the baseline: 88 Rust and 94 frontend tests.
- Each agent works in its own worktree, branched from `a6654e3`. Nothing is merged and nothing is pushed.
- Each agent was asked to commit work in progress (`WIP:` prefix) and to keep `docs/handoff/M2_<E|F|G>_STATUS.md` on its branch. Read that file first when it exists.

| Agent | Worktree | Branch | Committed at snapshot | Uncommitted at snapshot | Not started or unknown |
|---|---|---|---|---|---|
| E Calendar | `.claude/worktrees/m2-calendar` | `m2/calendar` | `aa0a531` migration 010, `calendar/{mod,rule,ics,tests}.rs`, events added to search (`TRIGGERS`), the db hook | none | `commands/calendar.rs` and its registration; the whole frontend (`src/features/calendar/*`: views, detail panel, drag); the `itinerary` and `upcoming-events` widgets; vitest tests |
| F Planner | `.claude/worktrees/m2-planner` | `m2/planner` | `4687eb4` migration 011, `planner/{mod,focus,review,tests}.rs`, commands registered, activity kinds | `src/features/planner/{Timeline.tsx, busy.ts, client.ts, contracts.ts, focus.ts, geometry.ts, hooks.ts, query.ts, review.ts}` | `PlannerPage.tsx` with Plan, Focus and Review tabs; the tray, Today's Plan and Time Breakdown; the `focus-timer` and `todays-plan` widgets; vitest tests |
| G Recurrence and reminders | `.claude/worktrees/m2-reminders` | `m2/reminders` | `c8b979f` recurring series (migration 012); `7aa864f` reminders, delivery log, scheduler pass and launch reconciliation; `4389574` WIP commands and scheduler thread | none | possible finishing of the commands; the frontend (`src/features/reminders/*`, `RecurrenceEditor` in the inspector, reminder presets, Settings → Notifications); the `reminders` widget; vitest tests |

## Resume procedure (lead / integration owner)

1. Inspect each branch:
   ```
   for n in calendar planner reminders; do
     git -C .claude/worktrees/m2-$n log --oneline a6654e3..HEAD
     git -C .claude/worktrees/m2-$n status --short
   done
   ```
   Read `docs/handoff/M2_*_STATUS.md` in each worktree when it exists. If a worktree has uncommitted files, review them and commit them on that branch (`WIP:`) before anything else. Never discard them.
2. Run the per-agent checks in each worktree (commands in [M2_PLAN](M2_PLAN.md)). A worktree needs `dist/` for the Tauri build context; create it with `npx vite build` in the worktree.
3. Finish each slice. Either start a fresh agent per worktree with the same scope as M2_PLAN §Ownership plus "continue from the status file and the existing commits", or finish it in the lead session. Keep file ownership.
4. Integrate in this order: G, F, E (Rust-heavy first; the calendar touches search). Merge each with `git merge --no-ff m2/<name>` on `main`.
   - Expected conflicts: `main.rs` handler blocks, `build.rs`, `capabilities/main.json` (union both sides), `db.rs` validate hooks, `lib.rs` module lines, `App.tsx` listener lines, `widgets/catalog.tsx` register lines.
5. Integration work known now:
   - **Duplicate recurrence logic.** `calendar/rule.rs` (E) and `recurrence/rule.rs` (G) both implement recurrence rules. Reconcile them into one shared module, or record in a decision why they stay separate.
   - Feed calendar events into the Planner's busy-interval adapter (`src/features/planner/busy.ts`) so conflict warnings include events.
   - Show reminders and recurring occurrences on the Calendar where the brief needs it.
   - Add an end-to-end M2 gate test like `tests/m1_gate.rs`: due Friday scheduled Wednesday; a block change visible in the planner overview, the calendar range and the widget queries; completing a recurring occurrence leaves future ones alone; DST and overlap; the end-of-day review preserves unfinished work.
6. On `main`, after merging, run the full checks:
   - `npm run typecheck`, `npm run test -- --run`, `npm run build`
   - `cargo fmt --check`, strict Clippy, `cargo test --all-features`
7. Update ROADMAP (M2 boxes), PROGRESS, DATA_MODEL (010–012), DECISIONS and ARCHITECTURE (the reminder scheduler and the quit limits). Then remove the worktrees with `git worktree remove`; keep the branches. Stop at the M2 boundary.

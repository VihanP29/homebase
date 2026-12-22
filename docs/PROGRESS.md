# Homebase — Development progress

**2026-12-22 · M7 integrated. Release verification remains open.** [M6 plan](M6_PLAN.md) · M5 accepted with follow-ups · M4 approved with follow-ups. [M4 plan](M4_PLAN.md) · M3 approved · **2026-12-16 · M2 accepted with follow-ups.** [M2 plan](M2_PLAN.md) · M1 approved. [M1 plan](M1_PLAN.md) · **2026-12-15 · M0 partial.** The approved foundation is in the working tree. Both lockfiles and the actual dependencies are present. Frontend, Rust, the standard Tauri bundle and desktop smoke checks passed. Remaining acceptance checks are open. [Implementation and verification](M0_VERIFICATION.md)

## Current checkpoint

M6 integration is on `main` at `004079c`. The automated gate and targeted desktop smoke run passed. See [manual checks 6.1–6.23](MANUAL_VERIFICATION.md) for remaining verification. The user accepted M6. M7 is integrated on main with automated and packaged evidence in the [acceptance ledger](M7_ACCEPTANCE.md).

### Original foundation checkpoint

- Baseline `369eb10`. The application shell, settings workflow, two SQL migrations, native command boundary, serialized worker, privacy-aware activity writer, recovery harness and development widget and interaction trials are implemented in source.
- SQL probes and all twelve frontend tests passed. The latter include a shared Query cache test with two widget observers and simulated IPC responses.
- Rust and Cargo 1.100.1 are on PATH. Both lockfiles validate from local caches. The user ran Cargo fetch from regular Terminal.
- Benchmark both interaction engines in the macOS webview before selecting and operationalizing a production grid or canvas.

## Milestone status

| Milestone | Status | Evidence / notes |
|---|---|---|
| M0 Foundation | Partial | Frontend, Rust, packaging, smoke, advisory and license checks passed. Physical offline use, remaining interaction/accessibility checks are open. ADR-016–025 approved 2026-12-15. |
| M1 Capture/tasks/home | Approved | All M1 slices are in source on `main` (`18f41e0`). 89 frontend and 81 Rust tests pass, including the end-to-end gate test. Native desktop UI verification of the workflows is still pending. |
| M2 Planner/calendar | Accepted with follow-ups | The user directed M3 to begin on 2026-12-16. Open: 2.17 physical-mouse drag check; 1.14 and 2.21 retests; 1.2 physical shortcut. |
| M3 Projects/boards | Accepted with follow-ups | User approved 2026-12-17. Open: retest 3.13/3.15/3.23, 3.26–3.32, physical-mouse board drag. |
| M4 Learning/discovery | Approved with follow-ups | All four slices merged on `main` with lead integration. 240 frontend and 271 Rust tests pass, including `tests/m4_gate.rs`; typecheck, build, fmt and strict Clippy pass. Desktop run 1 (2026-12-19): 24/26 passed; the 2 failures are fixed and await retest (4.5, 4.14, 4.15). ADR-046–049. |
| M5 Reflection/history | Accepted with follow-ups (user directed M6, 2026-12-19) | All four slices merged on `main` with lead integration. 311 frontend and 323 Rust tests pass, including `tests/m5_gate.rs` (all five gate items); typecheck, build, fmt and strict Clippy pass. Not yet run in the desktop app (checks 5.1–5.31). Open: journal entries are not yet offered by rediscovery (the per-entry consent flag is stored and enforced as off). ADR-050–054. |
| M6 Everyday life | Accepted with follow-ups | All slices merged. Combined gate and desktop smoke passed. See [M6 handoff](M6_HANDOFF.md) and the integration log below. |
| M7 Hardening/integrations | Integrated. Release verification open. | 396 frontend and 380 Rust tests passed. The signed local Verify app passed the combined smoke run. Remaining platform checks are in the [acceptance ledger](M7_ACCEPTANCE.md). |

Status vocabulary: Planned / In progress / Partial / Blocked / Verified. A milestone is Verified only if acceptance gate and evidence exist. Keep individual slice checkboxes in ROADMAP.md current; do not maintain conflicting duplicate checklists here.

## Current verification ledger

| Check | Result | Evidence |
|---|---|---|
| M6 integrated suite (2026-12-20) | Passed | 341 frontend tests and 363 Rust tests, typecheck, production build, rustfmt and strict offline Clippy. Both cases in `tests/m6_gate.rs` passed. |
| M6 desktop (2026-12-20) | Partial | Packaged synthetic-profile smoke passed for spending, Inbox conversion, Weekly Reset, hidden amounts, Home and relaunch. Full manual checklist pending. |
| M4 integrated suite (2026-12-18) | Passed | On `main` after merging K, L, M and N plus lead wiring: `npm run typecheck`, `npm run test -- --run` (239 passed), `npm run build`, `cargo fmt --check`, strict Clippy, `cargo test --all-features` (271 passed, including the M1–M4 gates). |
| M4 gate scenario (automated) | Passed | `tests/m4_gate.rs`: one video saved twice and from Explore stays one resource, linked once to a project and a topic; a learning session finishes and the next resumes from its next step; a 15–30 min window offers only items that fit, and a hidden item stays hidden after restart; Explore has no deadline columns and a task made from an item has no due or planned date. |
| M1 integrated suite (2026-12-16) | Passed | On `main` after merging all four branches: `npm run typecheck`, `npm run test -- --run` (89 passed), `npm run build`, `cargo fmt --check`, strict Clippy, `cargo test --all-features` (81 passed: 67 lib, 3 bin, 10 foundation, 1 M1 gate) |
| M1 gate scenario (automated) | Passed | `tests/m1_gate.rs` covers: create an area and list; capture a tagged item; convert it to the list with an idempotent retry; tags carry over; set planned date and priority so one record feeds both widget filters; search finds it; complete it once, and a stale retry is a no-op with one transition; restart; back up; change the status; restore; status, list, layout and search consistency return. |
| M1 desktop bundle | Built, UI not verified | `npm run tauri -- build --bundles app` and an isolated `app.homebase.m1-verify` bundle built and launched. The process created no profile during the check (seen before when launching from the agent shell). Computer use was unavailable because Accessibility and Screen Recording permissions are not granted. |
| Documentation review | Passed | `git diff --check` and Markdown structure, local paths, 32 reference names, eight milestone headings and byte comparison of the master against `369eb10` |
| SQLite scripts | Passed | Python-linked SQLite 3.54.1 with repository migrations, populated upgrade, failed upgrade rollback, CAS, private event rollback, FTS5, integrity/FK and snapshot probes |
| Full frontend suite | 12 passed | `npm run test -- --run` with real dependencies. Includes offline reads and writes, two widget observers, lost reply reconciliation and frame sample calculation. |
| Frontend full type check and production build | Passed | `npm run typecheck` and `npm run build`. Release assets exclude gallery trial code. |
| npm lock and clean install | Passed | 106 packages installed from cache via `npm ci --offline` in an isolated directory. Optional fsevents lifecycle script was blocked by npm policy. |
| Rust tests, formatting and Clippy | Passed | 15 tests with all features, rustfmt and strict Clippy. Includes native FTS5, migration, full SQLite storage, abrupt exit recovery and subprocess interruption around restore replacement. The previous generation survives a later write after interruption. |
| Native build, launch, restart and recovery | Passed in smoke | The user built the standard Tauri app in Terminal; its ad hoc signature verified, and the app saved Dark and read it after restart. The synthetic Rust recovery CLI restored the snapshot and retained the previous database. The bundle is not notarized. |
| Dependency advisories and licenses | Passed | Live `npm audit`: 0. RustSec database comparison of 396 locked crates: 0. All licenses permissive. [Details](M0_VERIFICATION.md) |
| Native widget and interaction trials | Partial | Widgets synchronized in both directions in WKWebView. Both grid and both board candidates rendered. Both grids rendered at 1024 and 1440 px with each sidebar state. Native pan samples and partial first-frame measurements are recorded in the verification guide. Full keyboard, accessibility and geometry readback remain open. |

## Known limitations and open questions

- M0 manual checks (physical offline launch, keyboard/VoiceOver at exact widths, DOM first-frame timing) were deferred with the user's approval on 2026-12-15 so M1 could begin.
- Release validation still includes the physical offline check and the remaining accessibility and interaction checks.
- Mockups are visual references, not screenshots of an implemented app. Illustrative data must not seed production automatically.
- Global capture/reminders when the app is quit are not promised; platform spike required.
- Dependency versions are locked and reviewed. Board and grid choice (proposed ADR-024/025), recurrence details and integration providers remain open.
- No actual user data imported; use synthetic fixtures.

## Session log (append; newest last)

### Planning handoff
- Prepared architecture, data model, design system, roadmap, progress and decisions files.
- No source code written and no test execution claimed.
- Next: Codex architecture/repo review and M0 implementation plan.

### 2026-12-15 · Architecture review · main

- Four read-only disciplines reviewed the baseline and reconciled findings with the supplied v2.0 brief. The lead reviewed all 32 visuals. Corrected the brief path through a pointer and retained the original unchanged.
- Updated architecture, data model, design, roadmap, decision log, handoff, reference index and this tracker. Added the M0 plan. Changes affect documentation only.
- Checked local versions, system SQLite FTS5 flag, Xcode selection, package registry reachability and upstream dependency documentation. Measured token contrast. Application verification remains unrun as shown above.
- Next action depends on plan approval. No migrations applied, dependencies installed or user data imported.

### 2026-12-15 · Approved M0 implementation · main

- Implemented source in `src/`, `src-tauri/` and `contracts/`. Recorded environment, checks and manual workflows in [M0 verification](M0_VERIFICATION.md).
- Added databases and snapshot handling for synthetic development profiles. No user data was migrated.
- Verified with file-backed SQLite probes and cached frontend tests. Registry resolution, full checks, native launch and interaction measurements remain outstanding.
- Next M0 work begins with dependency resolution and locks, followed by compiler fixes if needed, the native acceptance workflow and recorded engine trials.

### 2026-12-15 · Installed toolchain and native verification attempt · main

- Verified arm64 Rust and Cargo 1.100.1, npm 12.2.3, Node 26.13.1, Command Line Tools and Xcode 27.2. Verified npm's lock with a clean offline install of the actual dependencies.
- Formatted Rust. Frontend type checks, nine tests and production build passed. No temporary dependency substitutes were found in the workspace.
- Fixed implicit React Grid Layout compaction so both candidates use explicit draft geometry. Added pointer controls to CSS Grid, shared board grouping and deterministic trial resets. Native performance and interaction results remain pending.
- The Cargo index is unreachable in this sandbox. The escalation request was rejected by the session policy. Tauri's manifest watcher and Vite's loopback server also failed under sandbox restrictions. [Manual verification and exact commands](M0_VERIFICATION.md)

### 2026-12-15 · Native build and smoke verification · main

- The user populated Cargo's cache and generated Cargo.lock from Terminal. Locked offline builds succeeded after correcting SQLite integer bindings.
- Passed nine frontend tests, twelve Rust tests, frontend type checks and build, Rust formatting and strict Clippy. Built the optimized macOS executable and verified native widget IPC, persisted Settings after restart, migrations and recovery in synthetic profiles.
- Fixed blank nested board rendering in WKWebView and confirmed navigation in both board engines. Recorded preliminary 500-card comparisons and exact remaining manual steps in [M0 verification](M0_VERIFICATION.md).
- Paused at the user's request. Resume with the standard bundle, offline and interaction acceptance, and the remaining failure and accessibility checks.

### 2026-12-15 · M0 recovery and pan comparison · main

- Added passing tests for full SQLite storage and interrupted restore. All 15 Rust tests passed with all features, plus rustfmt and strict Clippy.
- Verified pointer edits and cross-engine saved geometry at 1220 px. Completed native 50 and 500 card pan samples for both board engines at that width. Recorded the measurements in [M0 verification](M0_VERIFICATION.md).
- The standard Tauri packager still hit the sandbox watcher failure. Paused further benchmarking at the user's direction. M0 status stays partial.

### 2026-12-15 · M0 Settings and gallery follow-up · main

- Integrated the portable export design and gallery measurement slice from separate Git worktrees based on the same working snapshot. Shared native and Settings changes were integrated in the main workspace.
- Settings distinguishes a committed change with a lost reply from a conflicting edit. Explicit refresh preserves unsaved inputs. The independent-client fixture verifies one committed revision even when the second client missed the event.
- Restore now retains an independent synced copy. The interruption test verifies it remains intact after a subsequent write. Strict Clippy, formatting, 15 Rust tests, 12 frontend tests, type checking and both frontend build modes passed.
- Native launch uses the configured window dimensions and retains the navigation restrictions. Signed WebKit fixtures verified both grids at 1024 and 1440 logical pixels with each sidebar state. Exact readbacks and remaining coverage are in [M0 verification](M0_VERIFICATION.md).
- Standard Tauri packaging still fails at the sandbox file watcher. Physical offline use, the remaining manual interaction and accessibility checks, and online dependency advisories remain open. M0 is partial.

### 2026-12-15 · M0 continuation · main

- Reviewed the unfinished M0 gate and independently reviewed bundling and recovery. The Tauri build and bundle commands both still fail at the sandbox file watcher. The optimized executable builds.
- Settings now reports a failed refresh separately while retaining the draft. The updated signed smoke app saved Dark through native IPC.
- Re-ran 12 frontend tests, type checking and frontend build, 15 Rust tests, formatting and strict Clippy. The release executable was rebuilt.
- Offline npm audit returned zero cached findings, but cannot establish current registry advisories. The physical offline launch, official Tauri bundle, exact-width keyboard and VoiceOver checks, and full engine comparison remain open.

### 2026-12-15 · Standard packaged app verification · main

- The user built the standard Tauri smoke bundle in Terminal. Its ad hoc signature verified; notarization was skipped. Launched it, saved Dark and confirmed the selection after quit and relaunch.
- M0 remains partial: physical offline operation, remaining layout and accessibility acceptance, engine decisions and current dependency advisories are open. No application code changed in this session.

### 2026-12-15 · M0 gate continuation · main

- Lead agent only; no subagents. The remaining M0 work is manual native acceptance and approval, which is sequential and not parallelizable.
- Re-ran checks: `npm run typecheck`, `npm run test -- --run` (12 passed), `npm run build`, rustfmt, strict Clippy and `cargo test --all-features` (15 passed).
- Closed the toolchain item: live npm audit 0 vulnerabilities; RustSec comparison of 396 crates 0 advisories; licenses permissive.
- Proposed ADR-024 (CSS Grid dashboard) and ADR-025 (React Flow board) from recorded trial evidence. Both await user approval.
- No application code or schema changed. M0 stays partial. Next: physical offline check, exact-width keyboard/VoiceOver checks, DOM first-frame timing, then approve ADR-024/025 and start M1.

### 2026-12-15 · M1 slice 1: persistent tasks · main

- The user approved ADR-016–025 and deferred the M0 manual checks. M1 started from `7cdca0e`. Lead agent only: schema, commands and UI share one contract and were built in sequence.
- Added migration 003, `tasks.rs` (create, edit, set status, archive, overview), five native commands with app permissions, the TS contract with a shared fixture, task query hooks, the Tasks screen and inspector, the task widget, and two Home widgets in place of the empty Home.
- Tests: 21 frontend tests passed (9 new), including two observers updating when one completes a task offline and a rollback on a failed write. 20 Rust tests passed (5 new), covering validation, idempotent create, a single transition and activity event per completion, explicit reopen, revision conflicts, archive retaining history, schema invariants, and fixture parity across reopen. Type check, build, rustfmt, strict Clippy, the release binary and the standard `tauri build --bundles app` (identifier `app.homebase.m1-smoke`) passed.
- Native UI check not done. The computer-use session lacked macOS Screen Recording permission. The bundle launched from the agent shell created no profile directory, cause unconfirmed. Verify manually (below).
- Manual check: run `npm run tauri -- dev` (or open the smoke bundle). On **Tasks → Today**, add a task, then open it and set a priority and a deadline later than its planned date. On **Home**, confirm it appears in both Today and Priority tasks. Complete it in one widget and confirm both update and Tasks → Completed lists it. Quit, relaunch and confirm the state persists. Reopen it from Completed.
- Next slice: persisted Home layout and widget configuration (ADR-024 CSS Grid), then tags, subtasks and Kanban, Quick Capture with Inbox, and FTS.

### 2026-12-16 · M1 remaining slices (parallel) · main

- Lead: shared baseline `f7b54b9`/`adbcbdd` with migration 004 (tags, activity area), reserved migrations 005–008, owner command modules, window authorization, change events to every window, routes with params, `open_external_url`, and the [M1 plan](M1_PLAN.md) with file ownership.
- Four agents worked in isolated worktrees. A: tasks (areas and lists CRUD, subtasks, dependencies, tags, Someday, Kanban, duplication, postponement, bulk actions, archived view with restore and confirmed delete, history, keyboard, `#tasks/<id>`). B: Inbox, notes, managed attachments, the Quick Capture window and global shortcut. C: persisted dashboard with Customize/Done/Cancel, widgets and sidebar order. D: FTS5 search and the Cmd+K palette. D reported normally. A, B and C stopped on an API usage limit before reporting. The lead reviewed their diffs for scope and suspicious changes (none found), ran every check in each worktree, and committed B and C on their branches.
- Lead integration: backup format 2 with attachments and in-app restore (Settings → Backups), search drift repair on open, notes and captures in search, capture tags carried to converted tasks, widget registration, the open-capture handler, the toolbar search entry, the `--warning` token, vitest excluding worktrees, and the gate test. ADR-029–032.
- Not verified: the desktop UI workflows. Computer use was unavailable (macOS permissions), and the launched bundle created no profile. The checkboxes in ROADMAP stay open until the manual check below passes.
- Manual check: run `npm run tauri -- dev`.
  1. See [MANUAL_VERIFICATION](MANUAL_VERIFICATION.md) for the consolidated M1 and M2 checklist. Settings → Quick Capture: confirm the shortcut, default ⌘⇧Space.
  2. In another app press the shortcut. Type a task, choose Task and a list, add a tag, press Enter.
  3. Inbox: the item shows as converted. Tasks → that list: the task has the tag.
  4. Inspector: set planned for today and a priority.
  5. Home: it shows in Today focus and Priority tasks. Complete it in one widget and confirm both update.
  6. Customize: move or resize a widget, then Done. Quit and relaunch: the layout and the completed task persist.
  7. ⌘K: search the title, and the result opens the task.
  8. Settings → Backups: Back up now. Reopen the task. Restore the backup and confirm it is completed again.
  9. Also check dark theme, 1024 px width and keyboard-only use of Customize and Kanban.
- Next: run the manual check and fix what it finds, then tick the M1 boxes. M2 starts only after approval.

### 2026-12-16 · M1 approval · main

- The user approved M1 and asked to begin M2. The manual desktop check results were not shared in the session. Any issues it finds will be fixed as M1 follow-ups.

### 2026-12-16 · M2 baseline · main

- Lead: `time.rs`/`time.ts` (ADR-033), migration 009 `time_blocks` with `schedule` (task blocks set the planned date and never the due date; overlap warnings; bounded ranges; ADR-034), six schedule commands, `tauri-plugin-notification` registered with Rust-only sending (ADR-035), reserved migrations 010–012, `planner` and `calendar` routes, sidebar keys and placeholder pages, the schedule client and query, and the M2 plan.
- Checks: `cargo test --all-features` passes 88 tests (74 lib, including 3 time and 4 schedule tests: due Friday scheduled Wednesday, DST gap, half-open overlap, retries and conflicts). Strict Clippy is clean. `npm run test` passes 94 tests. Typecheck and build pass.
- New dependencies: `jiff` 1.1.1 (Unlicense/MIT, bundled tzdb), `tauri-plugin-notification` 2.8.1 (MIT/Apache-2.0) with transitive `notify-rust` and `mac-notification-sys`.

### 2026-12-16 · M2 integration · main

- Agents F (planner) and G (recurrence and reminders) stopped on the usage limit after committing their full scope. E (calendar) was resumed after the reset and finished. None of the three reports was safety-reviewed, so the lead reviewed every branch for scope, shared-file edits (marked blocks only; two-line mounts in TaskInspector and SettingsPage), capability grants (commands only, no notification permission) and risky patterns (none found). Merged G, F, E (`9e55fb9`, `d7582f3`, `6df1049`); conflicts in the shared registration files were resolved by union, with schema hooks in migration order.
- Lead integration (`6d10006`, `6abd406`, `7b7de07`): restore emits all M2 scopes; planner and calendar widget workspaces; events in the palette; calendar events feed Planner conflict warnings; `reminders.calendar_event_id` foreign key and validation; lazy workspace pages (main chunk 525 to 447 kB); the M2 gate test; ADR-036–040.
- The gate test `tests/m2_gate.rs` covers:
  1. A task due Friday and scheduled Wednesday keeps its due date.
  2. One block record appears in the planner day and the calendar range, and a move updates both.
  3. Overlap is a warning.
  4. Completing a daily occurrence leaves later ones open, with their own due dates.
  5. A review without decisions is rejected; rolling moves only the planned date; history is kept.
  6. A calendar event appears in the week; a reminder linked to it is kept, unlinked, after the event is deleted.
  7. Everything persists across a restart.
  DST cases are unit tests (`time`, `schedule`, `planner` 23/25 h days, `calendar` series across DST).
- Checks on `main`:
  - `npm run typecheck`: passed.
  - `npm run test -- --run`: 135 passed.
  - `npm run build`: passed, no chunk warning.
  - `cargo fmt --check`: clean.
  - Strict Clippy: clean.
  - `cargo test --all-features`: 141 passed (126 lib, 3 bin, 10 foundation, M1 gate, M2 gate).
  - `npm run tauri -- build --bundles app`: built `Homebase.app` (20 MB).
- Known limitations:
  - Reminders fire only while Homebase runs.
  - The ICS export blob download is unverified in WKWebView (a copy fallback exists).
  - In Month view a dropped task is scheduled at 09:00.
  - Occurrences that were edited individually offer only "This event".
  - Changing a series rule drops exceptions that no longer match.
  - There is no dedicated Reminders route (the panel opens from the widget and from Settings).
  - Subtasks do not repeat.
  - Native notification delivery is unverified.
- Manual check: run `npm run tauri -- dev`.
  1. Create a task due Friday. In Planner (Wednesday), drag it from the tray into the timeline: its due date stays Friday and it shows in Today's Plan and in the Calendar week.
  2. Move or resize the block in the Calendar; the Planner and the Home itinerary update.
  3. Add an overlapping event: the Planner shows a conflict.
  4. Make a task repeat daily; complete today's occurrence; tomorrow's stays open.
  5. Run the end-of-day review: roll one task forward and keep another.
  6. Focus tab: start, pause and stop a session; check planned versus actual.
  7. Set a reminder two minutes ahead and wait for the notification. Quit before another reminder is due, relaunch, and check that it is flagged as missed.
  8. Calendar: create a weekly event; edit one occurrence, then this-and-following.
  9. Export an ICS file, then import it again: nothing is duplicated.
  10. Check dark theme, a 1024 px window and keyboard scheduling (planner keys, Alt+arrows in the calendar).

### 2026-12-16 · M2 fix: existing profiles failed to open · main

- Symptom (user, `tauri dev`): "Homebase couldn’t reach its local database". The dev profile was still at version 8 with no changes, because the upgrade rolled back.
- Cause: before upgrading, `search::validate_schema` checked the v8 profile against the trigger list, which now included the three calendar triggers from migration 010. Fresh profiles never hit this, so the tests missed it.
- Fix (`1e9e58d`): calendar triggers are checked only from version 10 on (`search::CALENDAR_TRIGGERS`, `validate_triggers`). New test `db::tests::every_older_version_validates_and_upgrades` validates and upgrades a profile from every version 1 to 11. Reproduced on a copy of the dev database and confirmed that it opens after the fix. `cargo test` passes 142 tests and Clippy is clean.

### 2026-12-16 · Fix: packaged builds used the dev profile · main

- Found when a screen-reading tester was blocked: it could not attach to `tauri dev` (a bare executable, not a `.app`), and the packaged verification bundle showed "Homebase couldn’t reach its local database".
- Cause: `main.rs` chose the profile root and the dev navigation allowance with `cfg!(feature = "custom-protocol")`. The Tauri 2 CLI enables `tauri/custom-protocol`, not this crate's feature, so bundles opened the repository's `.homebase-dev` profile instead of the app data folder. It was locked by a running `tauri dev`, so every command was busy, shown as unavailable. Packaged builds also allowed navigation to the dev server address. This affected every bundle since M1, and the M1 notes about "no profile created" were this bug.
- Fix: both checks use `tauri::is_dev()`. Temporary stderr diagnostics confirmed the wrong root; with the fix, the packaged bundle creates `~/Library/Application Support/app.homebase.verify/homebase.sqlite3`, and a screenshot showed Home with its widgets loaded. Checks: `cargo test` 142, strict Clippy clean, `npm run test` 135.
- The manual checklist now builds and opens a packaged `Homebase Verify.app` (identifier `app.homebase.verify`).
- First tester report: 0 Pass, 0 Fail, 36 Blocked (could not attach). Rerun needed.

### 2026-12-16 · Manual verification run 2 and fixes · main

- Screen-reading tester on `ffabfbd` (packaged `Homebase Verify.app`): **30 Pass, 4 Fail, 2 Blocked.**
  - Blocked: 1.2, because synthetic input cannot press the global shortcut. 2.12: delivered and confirmed in macOS logs, but the banner is suppressed while the display is shared.
  - Fails: 1.14 (widget titles truncated and Today focus details clipped at about 1025 px), 2.13 (a reminder 1 minute late was delivered rather than missed), 2.17 (dragging a deadline onto the calendar created nothing and mouse clicks stopped working afterwards), 2.21 (the event panel covered the calendar header at about 1025 px).
  - Side finding: in ⌘K, Enter ran the preselected "Create task" when results existed, creating duplicate tasks.
- Fixes:
  - 2.17: Tauri's native drag-drop handler swallowed HTML5 drag and drop on macOS. `secured()` now calls `disable_drag_drop_handler()` for every window. This also fixes the task, Kanban, sidebar and planner-tray drags and the file drops in Capture and Notes, which all use HTML5 `DataTransfer`.
  - 1.14: widgets are size containers. In widgets narrower than 380 px the "Open" link is hidden (it stays in the ⋯ menu); Today focus stacks its ring under 460 px.
  - 2.21: the event panel is a side column while the calendar is wider than 760 px and otherwise overlays only the grid (`position: absolute`), never the header.
  - Palette: results come before actions, so Enter opens the best match (test updated).
  - A busy or locked profile now shows "Homebase is busy or already open…" instead of "couldn’t reach its local database". This was found when a leftover tester instance held the lock.
  - 2.13 was not a bug: reminders less than 5 minutes late are delivered by design (ADR-036). The checklist now waits at least 6 minutes.
- Checks: `npm run typecheck`, `npm run test -- --run` (136), `npm run build`, `cargo fmt --check`, strict Clippy and `cargo test` (142) pass. The verify bundle builds. The drag and layout fixes have not been seen on screen yet; the retest list is in MANUAL_VERIFICATION.

### 2026-12-16 · Manual verification run 3 · main

- On `51ff5d1`: 1.10 and 2.13 passed.
  - 1.14 failed: itinerary block durations were cut off.
  - 2.21 failed: the event panel covered the timeline's date headings.
  - 2.17 failed under synthetic input for the calendar, task, Kanban and sidebar drags; clicks froze until Escape.
- Fixes:
  - Itinerary rows keep duration and location on the line and shrink the title first.
  - In narrow calendar layouts the event panel stacks above the grid.
- 2.17 is unresolved: HTML5 drag sessions do not complete under the tester's synthetic events, while pointer-based drags pass. A physical-mouse check by the user decides whether the app needs pointer-based dragging. Steps are in MANUAL_VERIFICATION, "Retest after run 3".

### 2026-12-16 · M2 accepted to proceed; M3 begins · main

- The user asked to finish the run-3 changes (done, `b6caeb3`) and begin M3. M2 is recorded as accepted with the follow-ups above. They are verification items, and a failed physical drag check is fixed as an M2 follow-up.

### 2026-12-16 · M3 baseline · main

- Shared contract: migration 013 (boards, projects, milestones, task project/milestone links, resources, board items, connectors, search arms), `workspace.rs` (board tree, breadcrumbs, cycles, entity references), routes `projects`/`boards`/`library` with placeholder pages, change scopes, palette routes. ADR-041. Plan: [M3_PLAN](M3_PLAN.md).
- Fix: attachment orphan cleanup would have deleted files used by resources, project covers and board cards; it now keeps them (test added).
- Agents H (projects), I (boards) and J (resources) start from this commit.

### 2026-12-17 · M3 paused for usage limit · main

- Merged: J resources (Library, duplicate-safe resources, project links, Inbox conversion) and H projects (overview, project page, milestones, progress, next action, decisions, four Home widgets). All checks pass: 163 frontend, 176 Rust.
- Not merged: I boards; the agent stopped mid-frontend and its work is checkpointed on `m3/boards`.
- Resume steps: [M3_HANDOFF](M3_HANDOFF.md).

### 2026-12-17 · M3 integrated · main

- Merged I (boards) after its resumed agent finished.
  - Boards cover spaces and sub-boards with breadcrumbs, the React Flow canvas with pan/zoom/drag/resize/snap, every card kind, connectors, templates, Inbox placement and conversion.
  - A list and keyboard view is the alternative to the canvas. The Boards page lists spaces, and Home has a Pinned boards widget.
  - The boards' resource picker now uses J's shared `ResourcePicker`.
- Lead integration:
  - The task inspector gets a project and milestone picker.
  - The project Resources tab links and unlinks through the Library picker.
  - The calendar Deadlines layer shows milestones in Day, Week and Month (Agenda later).
  - Inbox → Resource conversion.
  - A vendor chunk split: the app entry dropped from 506 kB to 174 kB, and the warning is gone.
  - ADR-042 (resources), ADR-043 (derived project values), ADR-044 (board engine). DATA_MODEL documents migrations 013–016.
- `tests/m3_gate.rs` covers:
  - a project with its root board, and a nested board with breadcrumbs and the owning project;
  - a task created on a board is a project task;
  - placing it twice, then completing it once updates both cards and project progress;
  - removing a placement keeps the task;
  - a batched move/resize, with a stale revision refused;
  - an image card and a file resource, which survive a restart along with the coordinates;
  - backup and restore bring back the card position and the file bytes;
  - a cycle refused, depth stopped at 32;
  - projects, boards and resources found in search.
- Checks: `npm run typecheck`, `npm run test -- --run` (177), `npm run build`, `cargo fmt --check`, strict Clippy and `cargo test` (198, including the M1, M2 and M3 gates) all pass.
- Known limits:
  - Kanban columns are spatial only and do not set a task's stage.
  - Milestone cards on boards are read-only.
  - Milestones are not in Agenda view.
  - There are no link previews, collections or permanent resource deletion (M4).
  - The 500-card check runs only in development builds.
  - Not seen in the running app yet.

### 2026-12-17 · M3 manual verification run 1 · main

- On `bce2d64`, 3.1–3.25 were reported (27 Pass / 5 Fail; the rows for 3.26–3.32 were missing from the paste).
- Fixes:
  - **3.13:** project task checkboxes are disabled on an archived (read-only) project.
  - **3.15:** milestone results route to `#projects/milestone/<id>`. The new `get_milestone_project` command finds the project and opens its Milestones tab (Rust and palette tests).
  - **3.23:** the canvas ignored node moves while a resize flag was set. The flag is now cleared on every node drag start, so a resize whose handle unmounted mid-gesture can no longer disable dragging.
- Checklist fix:
  - **3.22:** removing a reference card is immediate by design (nothing is lost); content cards confirm.
- Retest list in MANUAL_VERIFICATION, "Retest after M3 run 1".

### 2026-12-17 · M3 approved; M4 begins · main

- The user approved M3 ("m3 approved begin m4"). The follow-ups above stay open.

### 2026-12-17 · M4 baseline · main

- Shared contract:
  - Migration 017: topics, Explore items, collections and their links; `board_items` rebuilt for the new card kinds, with a populated-v16 upgrade test; search arms.
  - `workspace::EntityType` extended; board picker search for the new kinds.
  - Routes `learning`, `explore` and `free-time` with placeholder pages; scopes; palette routes.
  - Plan: [M4_PLAN](M4_PLAN.md), ADR-045.
- Agents K (learning), L (explore), M (recommendations) and N (library) start from this commit.

### 2026-12-18 · M4 checkpoint (usage limit) · main

- All four M4 agents stopped at the usage limit with their backends committed and the frontends in progress. The lead committed WIP checkpoints on each branch. Resume steps: [M4_HANDOFF](M4_HANDOFF.md).

### 2026-12-18 · M4 paused at the user's request · main

- All four agents committed and stopped. Library (N) is complete and passes every check. Explore (L) and Recommendations (M) each have one small test fix left. Learning (K) has its backend done and a partial frontend. Details and resume order: [M4_HANDOFF](M4_HANDOFF.md).

### 2026-12-18 · M4 integration · main

- Merged `m4/library` (N), `m4/recommendations` (M), `m4/explore` (L) and `m4/learning` (K).
- Lead fixes:
  - typed the Free Time render-test seed;
  - rediscovery orders equal scores oldest first, so the order is deterministic;
  - Explore render test expects the kept-in-Library label;
  - attachment orphan cleanup keeps Explore images (it would otherwise stop at the first one);
  - Library duplicate hints are ordered strongest first, then by title and id (they were in database order, which flaked).
- Lead wiring:
  - Library collection route, Continue shelf, collections, resource enrichment and note resources;
  - Inbox conversions to Explore and to learning topics;
  - the Recommendations settings card;
  - the project Topics panel;
  - board cards for learning topics, Explore items and collections (Rust views, guards, labels, links, sizes; with tests).
- Added `tests/m4_gate.rs`, ADR-046–049 and the M4 checks 4.1–4.26 in MANUAL_VERIFICATION.
- M4 stays **Partial** until those checks pass in the desktop app. ROADMAP boxes stay unticked until the user approves.

### 2026-12-19 · M4 desktop run 1 and fixes · main

- Tester run on `018ea32`: 24 Pass, 2 Fail, 0 Blocked, across four separate app copies (tracks A–D). Parallel testers timed out on desktop control, so the lead tester reran all tracks one after another.
- Failures and fixes in `1302ebc`:
  - **4.14:** a capture turned into a learning topic didn't link to it. Added `get_inbox_topic` and `TopicConversionInfo`.
  - **4.15:** a no-duration item appeared with no explanation. It now says it has no time estimate; it is still offered, ranked below items known to fit (ADR-048: unknowns never exclude).
  - **4.5 (passed, but vague):** the generic error text was a cross-cutting bug: `commandError` dropped the error `field`, so every field-specific message in the app was hidden. It is fixed and tested.
- Retest list: MANUAL_VERIFICATION "Retest after M4 run 1". The optional M3 retest is still unscored, because desktop control timed out.

### 2026-12-19 · M4 approval · main

- The user approved M4 ("approved m4 move onto m5"). Follow-ups: retest 4.5, 4.14 and 4.15; the M3 retest section; the physical-mouse board drag.

### 2026-12-19 · M5 baseline · main

- Migration 022 adds the core rows `journal_entries`, `goals`, `habits` and `weekly_reviews`, with privacy-safe search entries (ADR-050). Slots 023–026 are reserved.
- Added routes (`journal`, `timeline`, `weekly-reset`, `goals`) with placeholder pages, change scopes, sidebar keys, palette routes and command stubs.
- New test: journal text never reaches search, and a completed review needs its snapshot.
- Plan: [M5_PLAN](M5_PLAN.md), with agents O, P, Q and R. Resume: [M5_HANDOFF](M5_HANDOFF.md).

### 2026-12-19 · M5 integration · main
- Merged `m5/timeline` (P), `m5/journal` (O), `m5/goals` (R) and `m5/reviews` (Q). Two agents paused at the 5-hour usage limit and resumed from lead checkpoints.
- Lead wiring: `resource.saved` and `resource.consumed` activity (needed for gate 1), the timeline Settings card, journal attachments kept by orphan cleanup, `DailyReviewExtras` in the Planner end-of-day review, and a `journal.entry_created` event for reflections saved to the Journal.
- `tests/m5_gate.rs`: permitted events reach the timeline and a turned-off kind is not recorded; private journal text never reaches search, the timeline, activity metadata, the widget or exports; a completed review's snapshot is unchanged after later edits and cannot be rewritten; skipped sections are left out; pausing a habit keeps history and paused days are never missed.
- Checks: 311 Vitest, 323 Rust, typecheck, build, fmt and Clippy all pass. Manual checks 5.1–5.31 are written in MANUAL_VERIFICATION.md and not yet run.
- Known limits: rediscovery does not offer journal entries yet; goals and habits can't be reordered; no area picker on goal and habit forms; Weekly Reset reschedule offers only next Monday or unplan; journal attachments use the file picker only.

### 2026-12-19 · M6 baseline · main
- User directed M6 ("continue m6"); M5 recorded as accepted with follow-ups (desktop checks 5.1–5.31 still to run; journal rediscovery).
- User chose Open-Meteo, opt-in, for weather. Added `ureq` 3 (system TLS).
- Migration 027 (ADR-055): finance settings, categories, transactions, budgets, bills, shopping items, privacy-safe search. `homebase::money` and `src/lib/money.ts` with tests. Slots 028–031, routes `finances` and `shopping`, scopes, stubs, M6_PLAN.
- Checks: 313 Vitest, 325 Rust, typecheck, build, fmt and Clippy pass.

### 2026-12-19 · M6 paused for usage limit · main
- The user stopped all agents. Each agent's unfinished work is committed as an unreviewed lead checkpoint and pushed: `m6/finance` `2499c67`, `m6/shopping` `c1443bb`, `m6/weather` `6303b91`, `m6/utilities` `0773a5f`. Nothing is merged into main.
- Per-branch state and exact resume steps: [M6_HANDOFF](M6_HANDOFF.md).

### 2026-12-20 · M6 integration · main

- All four isolated branches passed typecheck, Vitest, production build, rustfmt, offline Clippy with warnings denied, and offline all-feature Rust tests. Each merge and corresponding branch tip was pushed separately.

| Slice | Branch tip | Merge | Vitest | Rust |
|---|---|---|---:|---:|
| Weather | `503142e` | `97c5389` | 316 | 343 |
| Finance | `4aaf839` | `acf90ec` | 318 | 329 |
| Shopping | `eb2782f` | `d2dc532` | 323 | 331 |
| Utilities | `f407966` | `0d15bfb` | 321 | 330 |

- Lead integration `004079c` connects the Settings cards, Inbox conversion and restore, search, Timeline, Weekly Reset, attachment cleanup and weather scheduler after restore. All 59 M6 handlers have matching build permissions and main-window capabilities. See ADR-056–062 and [DATA_MODEL](DATA_MODEL.md).
- Schema 032 fills wholly absent checkpoint migrations. Synthetic reopen and restore tests cover both empty slots and a partially implemented branch, and reject a damaged slice.
- Final combined checks passed with 341 Vitest tests and 363 Rust tests. The new native gate verifies exact USD/JPY totals, explicit confirmation and retry with a different ID, private capture conversion, review updates, search and activity privacy, stale offline weather and layout persistence. The frontend integration tests exercise the 16 widget configurations, route links and invalidation scopes.
- The offline build produced an ad hoc signed Homebase Verify M6 bundle, identifier `app.homebase.verify-m6-dec20`. In its fresh synthetic profile a USD 200.00 budget stayed untouched after declining a USD 12.34 expense. Confirming later showed USD 187.66 remaining in Finance and Weekly Reset. The purchase link opened the transaction. Inbox conversion added a needed item to Shopping and the draft. The widget picker showed all 16 types. Saved Budget remaining, Weather and World clocks persisted after relaunch. Mask, reveal and re-hide worked. Weather stayed disabled. The app was closed and its profile retained.
- At the integration checkpoint, the desktop smoke run covered parts of checks 6.1–6.23. The full manual matrix, including CSV download, the remaining widget interactions and backup restore in the packaged UI, remains open. Weather verification used synthetic fixture responses only. No macOS permissions were approved.

### 2026-12-20 · M6 acceptance and M7 start · main

- The user accepted M6 and directed M7 to begin. Outstanding desktop checks stay in the manual verification ledger.
- The first M7 recovery change compares the backup attachment inventory with the staged database before restore and verifies the exact staged file before publishing it. Backups that declare missing files can still recover the database. The backup format and schema are unchanged. See ADR-063.
- Verification passed with 341 Vitest tests and 364 Rust tests, TypeScript, production build, rustfmt and strict offline Clippy.
- The synthetic restore regression checks that an omitted entry, duplicate entry, contradictory missing marker, or size mismatch leaves the live profile intact. It also restores a deliberately partial backup. A subsequent packaged Settings smoke test also restored a theme preference and found the pre-restore backup.

### 2026-12-20 · M7 portable export slice · main

- Settings now previews active tasks, journal entries and transactions by count. Native export requires explicit confirmation and separate consent for journal or financial content. It saves both version 1 JSON files in a fresh local directory. See [format and scope](PORTABLE_EXPORT.md) and ADR-064.
- The full verification suite passed with 341 Vitest tests and 365 Rust tests, TypeScript, production build, rustfmt and strict offline Clippy.
- The ad hoc signed bundle passed signature verification. On the isolated `app.homebase.verify-m7-export` profile, the desktop smoke run exported a synthetic task, blocked a selected journal scope until consent, and exercised Settings backup and restore. Both saved export folders contained valid JSON with the expected task. Native regression tests cover private journal content, exact financial amounts and changed preview counts. The test profile was retained.
- M7 remains in progress. Exporting relationships, attached files and other record types remains open, along with the wider acceptance audit.

### 2026-12-21 · M7 portable attachments and relationships · main

- Portable export now includes explicitly approved files from selected active tasks and journal entries. Shared files have one manifest entry. Task hierarchy, dependencies and links from journal entries to tasks appear only when both endpoints are exported. See ADR-065 and the [format](PORTABLE_EXPORT.md).
- Verified 341 Vitest and 366 Rust tests, TypeScript, the production build, rustfmt and strict offline Clippy. The new Rust test checks shared files, omitted links, explicit consent and failure without publication for corrupt or missing files.
- In the separate signed `app.homebase.verify-m7-files` build, attached a synthetic text file to a journal entry. Settings preview showed one 30-byte file. Saving required consent. Verified the exported file’s bytes, hash and journal relationship on disk.
- Broader record coverage and portable import remain open. M7 desktop accessibility, performance and optional integrations remain on the roadmap.

### 2026-12-22 · M7 integrated and verified locally · main

- Merged read-only external calendar snapshots at `95e50b9`, desktop and menu bar at `7552b9c`, and browser and macOS Share handoffs at `e5e84b6`. Added GitHub shortcuts, on-device tag suggestions, journal rediscovery and combined release gates.
- Combined suite passed with 396 frontend and 380 Rust tests. Verified the signed Verify bundle, its embedded Share extension and PlugInKit registration. The desktop run covered capture review and discard, pasted text, local file import, read-only calendar refresh, GitHub shortcut rendering, AI suggestions, dark and narrow layouts, menu bar close behavior and records surviving a replacement bundle.
- Public signing and notarization are blocked by missing credentials. The browser popup and native Share sheet, physical shortcut and native notification, continuous drag performance and VoiceOver narration are still open. See the [M7 acceptance ledger](M7_ACCEPTANCE.md) and [release notes](M7_RELEASE_NOTES.md).

### 2026-12-22 · Home redesign preview checkpoint · paused for review

- Rendered a [single Home dashboard](prototypes/home-dashboard-prototype.png) based on the original neutral Home, Customize and Milanote references. See the [design proposal and rollout plan](DESIGN_SYSTEM.md#proposed-home-direction).
- The design preview is available at `/src/dev/home-prototype.html` on Vite. It reuses the app shell, dashboard grid, picker and registered widgets. Synthetic mutations live in memory for the current page load. Production data and layouts continue through the existing native commands and SQLite.
- TypeScript, the Vite production build and all 396 Vitest tests passed. The Chrome preview workflow exercised task completion and creation, widget configuration, Customize cancel and save, Quick Capture to Inbox, learning resume and rediscovery snooze. Checked the preview at 1440, 1024 and 650px, including the dark variant.
- **Resume here.** Review the rendered Home dashboard and decide whether to approve the direction. Home production integration, full native verification and all remaining workspace redesigns are pending. The preview covers selected Home workflows, so native file handling and broader workspace operations were outside this check.

### Session template
- Date / agent / branch / commit:
- Milestone and slice:
- Scope and acceptance criteria:
- Changes implemented:
- Migrations / data implications:
- Tests and exact results (include failures/not run):
- Manual desktop verification:
- Decisions / ADR links:
- Known bugs, debt, blockers:
- Files updated:
- Next recommended slice:

## Handoff checklist

Read AGENTS.MD, PROJECT_BRIEF.md, current ROADMAP, architecture/schema/design docs and DECISIONS before code. Check actual git status and recent commits. Do not trust tracker alone over repository evidence. Keep this ledger updated at the end of every session, including unfinished work. Do not mark complete based on screenshots or generated code alone.

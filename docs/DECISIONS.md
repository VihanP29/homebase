# Homebase — Engineering decision record

This log records product constraints, proposed technical baselines and unresolved decisions. Proposed entries require validation in the actual repository; update status, date, evidence and consequences when accepted or superseded. Do not silently change the product scope.

| ID | Decision | Status | Rationale / tradeoff |
|---|---|---|---|
| ADR-001 | Local-first single desktop app; no mandatory server/account | Product requirement | Privacy/offline simplicity; cross-device sync not core |
| ADR-002 | macOS-first, portable modular core | Proposed | Matches primary usage; platform-specific behavior needs testing |
| ADR-003 | Tauri + React/TypeScript + Rust + SQLite | Proposed | Compact native shell, typed UI, relational local persistence; verify toolchain |
| ADR-004 | SQLite authoritative; widgets/boards reference entities | Product requirement | Consistent task state, no duplicate records; relationships require deliberate schema |
| ADR-005 | Rust use-case commands, no arbitrary frontend SQL | Proposed | Enforce invariants and capabilities; typed boundary adds mapping cost |
| ADR-006 | Meaningful domain events stored from M0, not event sourcing | Proposed | Later timeline/review need history; minimal transactional event log avoids broker complexity |
| ADR-007 | Dashboard snapping grid vs flexible nested spatial boards | Product requirement | Daily overview and deep work have different spatial needs |
| ADR-008 | Independent due date, planned date and time block | Product requirement | Realistic planning without changing obligations |
| ADR-009 | Learning/Explore distinct from tasks, optional progress | Product requirement | Curiosity not forced obligation |
| ADR-010 | Deterministic local recommendations, explicit dismissal/cooldown | Proposed | Explainable and offline; avoid AI dependency |
| ADR-011 | Private journal/finance default; no passive tracking | Product requirement | Meaningful history without surveillance |
| ADR-012 | Vertical slice delivery and milestone gates | Proposed | Prevents static-only implementation and disconnected data |
| ADR-013 | Managed attachments + consistent backup/restore | Proposed | Portability and reliable recovery; file lifecycle complexity |
| ADR-014 | External integrations optional and isolated | Product requirement | Network failure must not block local app |
| ADR-015 | Shared design tokens and reusable interactive widgets | Product requirement | Visual cohesion and accessible interaction |

## M0 decisions · 2026-12-15

The user approved the M0 plan. Dependency and runtime verification are tracked separately. [Plan](M0_PLAN.md) · [Actual verification](M0_VERIFICATION.md)

| Decision | Implementation status |
|---|---|
| ADR-016, ADR-017, ADR-018, ADR-021 | Implemented in source. The database uses a bounded worker and standard-library profile lock. Shared fixtures exercise the Rust/TypeScript contract in their respective suites. SQL checks and frontend contract tests passed independently. Native compilation and live Settings IPC passed in a standalone signed smoke app. |
| ADR-019 | FTS5 remains scheduled for M1. The system SQLite probe passed. The bundled feature test passed. |
| ADR-020 | Registry, host and development trials are in source. Synthetic trial geometry uses development-only localStorage. Production layouts remain scheduled for M1 and use SQLite. Both grid candidates preserve explicit placement geometry and both board candidates use shared grouping. Both nested board engines rendered in WKWebView after seeding React Flow node dimensions and endpoints. The preliminary 500-card zoom samples were 18 ms p95 for React Flow and 19 ms for Transformed DOM. Both grids rendered at 1024 and 1440 px with each sidebar state. The follow-up adds live geometry readback, a first-frame estimate and frame sample cancellation when the test setup changes. Engine choice still awaits final interaction and accessibility checks. |
| ADR-022 | M0 stages and replaces one SQLite file using a synced same-volume rename and a retained prior generation. The harness supports staging an older schema and upgrading before the swap. Native migration rollback, CLI restore, abrupt write recovery and process interruption on both sides of the restore rename passed. The fresh synced rollback copy survives subsequent writes after interruption. The [portable export design](PORTABLE_EXPORT.md) records a separate interchange format. |
| ADR-023 | npm and Cargo manifests are present. The npm lock passed a clean install from cache with actual packages. Cargo.lock was generated from Terminal and verified offline. Live npm audit and RustSec comparison found no advisories; licenses are permissive (2026-12-15). Tailwind uses its PostCSS plugin with Vite. |

| ID | Recommendation | Alternatives, cost and validation |
|---|---|---|
| ADR-016 | One Rust worker owning rusqlite with bundled SQLite and backup support. Ordered embedded SQL and transactional user_version. | SQLx offers async pooling and migration tooling. A single worker simplifies write ordering, backup and rollback but long reads can queue writes. Measure contention. Start with rollback journaling, reassess WAL after version and load checks. |
| ADR-017 | Handwritten serde and TS contracts with shared positive/negative fixtures. Local queries and mutations run offline. | Code generation can reduce drift but adds tooling. Revisit as contracts multiply. Verify unknown fields, revision conflicts, denied callers and dropped events. |
| ADR-018 | UTC epoch milliseconds for instants, local YYYY-MM-DD for dates and wall time plus IANA zone for recurrence. | ISO text is readable but requires canonical precision and offsets for reliable ordering. Enforce safe JS range. Test DST gaps, folds and all-day boundaries before M2. |
| ADR-019 | M1 rebuildable search_documents with external-content [FTS5](https://www.sqlite.org/fts5.html#external_content_tables) and triggers. | Direct FTS storage reduces tables but complicates visibility and routing. Test trigger consistency, backfill, rebuild and removal of private previews. Probe FTS5 in M0. |
| ADR-020 | Versioned widget registry in M0, separate instance and breakpoint placements in M1. Dashboard Done/Cancel stages edits. Board gestures persist independently. | Immediate dashboard autosave conflicts with Cancel. Staging needs dirty-state protection. Validate both interaction models and choose engines independently. |
| ADR-021 | Configurable private activity, separate task transitions and operation identities, payload-free invalidations. | Reusing activity as business history would lose evidence when recording is disabled or deleted. Separate records require transactional tests and deletion rules. |
| ADR-022 | Snapshot API, staged restore, retain old generation until verified. Include managed files with first file support. | Live file copies can miss commits. Staging requires extra disk space. Fail safely when storage is insufficient and rehearse interrupted replacement. |
| ADR-024 | **Accepted by user 2026-12-15.** Dashboard: CSS Grid with explicit placement and Homebase-owned pointer/keyboard controls. | React Grid Layout 2 also passed pointer move/resize and save at 1220 px and rendered at 1024/1440 px. Both need custom keyboard controls and explicit geometry (RGL implicit compaction had to be disabled). CSS Grid removes a dependency and keeps staged Done/Cancel geometry fully in app code; cost is owning collision and drag code. Confirm after exact-width keyboard and VoiceOver checks; switch to RGL if CSS Grid drag fails them. |
| ADR-025 | **Accepted by user 2026-12-15.** Spatial board: React Flow (MIT) with custom DOM nodes and a list/keyboard alternative. | Transformed DOM + SVG panned slightly better at 500 cards (p95 19/18/26 ms vs 25/24/23 ms; equal 18 ms at 50 cards). React Flow supplies connectors, zoom/pan, selection and embedded-control isolation that M3 requires and that would otherwise be built and maintained here. Accept only if DOM first-frame timing and accessibility checks show no blocker; otherwise retain Transformed DOM. |
| ADR-023 | npm and Cargo lockfiles, local React state and strict TypeScript. | Additional package managers or client stores add maintenance. Reconsider shared transient state after interaction trials. Verify clean installs, licenses and macOS bundle. |

## M1 decisions · 2026-12-15

| ID | Decision | Rationale / tradeoff |
|---|---|---|
| ADR-026 | Accepted. The client generates the task UUID, so a retried create returns the existing task and a different payload under the same ID is a conflict. Status changes carry an operation UUID that is unique in `task_transitions`. | Makes lost replies safe without a separate idempotency table. Archived IDs are never reused. |
| ADR-027 | Accepted. One `get_tasks` overview query (lists and non-archived tasks) feeds every task surface. Views filter on the client. Status toggles update optimistically, roll back on failure and always reconcile with a refetch. | Simple and consistent at personal scale. Revisit with paged or indexed queries if measurements show large task counts are slow. |
| ADR-028 | Accepted. Today means planned for today or due today. Overdue deadlines and earlier plans appear in separate sections and are never moved automatically. | Follows the brief: no forced rollover, and the deadline stays separate from the planned date. |

| ADR-029 | Accepted (lead, 2026-12-16). Backup format 2 lists every attachment the snapshot's own records reference (size and sha256) and copies the verified files beside the database. A missing or damaged live file is recorded rather than blocking every backup. In-app restore saves a `pre-restore` backup first, installs files that are missing (files are immutable and named by opaque id, so nothing is overwritten or deleted), then performs the M0 swap. | Merging instead of replacing the attachment folder keeps files the previous generation needs. Orphan cleanup (24 h safety window) later removes unreferenced files; the pre-restore backup keeps its own copies. Backups stay in app data; copying them elsewhere is manual ("Show in Finder"). |
| ADR-030 | Accepted (lead). The search index is derived data: `Profile::open` runs a cheap count check and rebuilds on drift instead of refusing to open. FTS5 works inside triggers with `trusted_schema = OFF` (tested). Notes and Inbox triggers re-read rows through `search_sources`, so the mapping is defined once. | Rebuild cost is O(n) on drift only. Structural damage (missing triggers or tables) still fails validation. |
| ADR-031 | Accepted. Quick Capture is a second hidden window (`capture`) built through `secured()`, with its own capability limited to capture commands. The shortcut is registered in Rust through `tauri-plugin-global-shortcut` 2.4.1 (MIT/Apache-2.0); the default is Cmd+Shift+Space, configurable in Settings. It works only while Homebase runs. | Commands check the calling window (`MAIN` or `MAIN_AND_CAPTURE`). Change events reach every window. |
| ADR-032 | Accepted. Inbox conversion runs in one transaction: `tasks::insert` or the note insert, the single-use conversion row, the capture's tags copied to `task_tags`, attachment links and the `inbox.converted` activity record when recording is on. Retrying with the same operation id returns the same target. | The raw capture is retained as converted, under the destination's privacy. |

| ADR-033 | Accepted (lead, 2026-12-16). Time semantics: instants are UTC epoch ms; local intent is stored as local date + `HH:MM` + IANA zone. Conversion happens in Rust with `jiff` 1.1 and its bundled tz database (Unlicense/MIT), so results do not depend on the OS database. RFC 5545 "compatible" disambiguation: a time in a DST gap moves forward; a time in a fold takes the earlier offset. Intervals are half-open. Categories for blocks and events are the user's areas, with no separate taxonomy. | One time library for planner, calendar, recurrence and reminders. The client never converts wall time to instants. The bundled database adds about 0.2 MB and is updated with the crate. |
| ADR-034 | Accepted (lead). One `time_blocks` table is shared by Planner, Calendar and Home. Scheduling a task block sets the task's planned date (and clears Someday) and never changes its due date. Moving the block moves the planned date. Deleting the block leaves the plan alone, because unplanning is an explicit task edit. Overlaps return as warnings. Range queries are bounded at 62 days. | Planned versus due separation is enforced in one place. Conflict warnings with events are computed by the Planner client from both sources. |
| ADR-035 | Accepted (lead). Native notifications come from `tauri-plugin-notification` 2.8.1 (MIT/Apache-2.0), registered in Rust and sent only from Rust; no webview gets the notification permission. Reminders fire only while Homebase runs, and missed reminders are reconciled at launch. | No background agent or login item in M2. Quit/background limits are documented in the product (G). |

| ADR-036 | Accepted (Agent G proposal, recorded by the lead). Each occurrence of a recurring task is a real `tasks` row joined to its series (one per series and date). Materialization is date based and bounded: today plus 7 days, plus the next rule date when the window has none, at most 31 per pass, and only the latest missed date back-filled. It is idempotent and runs at launch, every 15 minutes and after series changes, so completing an occurrence changes nothing else. Series edits update the template and the future, open, non-detached occurrences that still match the old template; past and completed occurrences never change. Ending a series or changing its rule cancels the untouched future rows; nothing is deleted. Monthly and yearly days clamp to the month's last day. Reminders: a Rust thread sleeps until the next due instant (at most 60 s), then in one transaction marks due reminders delivered, or missed when more than 5 minutes late, with a unique delivery-log row per due instant, and notifies at most once. Missed reminders stay until acknowledged. | Reminders fire only while Homebase runs: no login item and no OS-scheduled notifications. Sleeping more than 5 minutes past a reminder makes it missed. Subtasks do not repeat. Occurrences reuse the tasks surfaces unchanged. |
| ADR-037 | Accepted (Agent F, recorded by the lead). The Planner day overview is one Rust query: the plan, blocks, the tray of open tasks (planned, overdue or due soon) grouped by area, totals for the real day length (23, 24 or 25 h), overload suggestions, the area breakdown, focus time and review state. Focus sessions allow one active session (partial unique index) with idempotent operation ids. The end-of-day review needs one explicit decision per unfinished task (roll to a later date, keep or unplan) and applies them in one transaction. Due dates never change, and reviews are kept as history. | Busy intervals from calendar events reach conflict warnings through the `planner/busy.ts` adapter. |

| ADR-038 | Accepted (Agent E, recorded by the lead). Timed calendar events store local intent (dates, `HH:MM`, IANA zone) plus resolved instants. All-day events store floating dates with an exclusive end. Recurrence is a canonical RRULE subset string with exception rows keyed by the occurrence's original local date (cancel or override). One series revision guards the series and all its exceptions. Edits apply to the series, one occurrence, or this-and-following, which splits the series using a client-supplied id. Range expansion is bounded (62 days, 2000 occurrences). ICS is handwritten with no new crates: the webview reads the picked file as text (2 MiB, 5000 components) and saves the export as a blob download, with a copy fallback. | No new plugins or permissions; the CSP is unchanged. Whether WKWebView saves blob downloads is unverified; a native save dialog needs `tauri-plugin-dialog` (not added). The calendar view and layer choice are UI preferences kept in localStorage, not domain data. |
| ADR-039 | Accepted (lead, integration). Calendar event rules (`calendar/rule.rs`) and recurring-task rules (`recurrence/rule.rs`) stay separate. Event rules follow RFC 5545 so ICS round-trips: a monthly 31st is skipped in shorter months. Task rules clamp to the month's last day, so a monthly obligation is never silently dropped. Both resolve dates through `time.rs`. | Two small rule engines (about 600 lines each) with different, tested semantics. Revisit if task series need ICS export (VTODO RRULE). |
| ADR-040 | Accepted (lead, integration). Planner conflict warnings include timed calendar occurrences through `planner/busy.ts`, which reads the calendar's cached range query; all-day events do not block time. `reminders.calendar_event_id` references `calendar_events` with ON DELETE SET NULL (migration 012 was edited before release), and creating a reminder for an unknown event is a validation error. Workspace pages are lazy-loaded; the main chunk drops from 525 kB to 447 kB. | A failed calendar read never blocks planning: the Planner then shows block conflicts only. |
| ADR-041 | Accepted (lead, M3 baseline). Boards form a tree through `boards.parent_board_id`; each project owns exactly one root board, and a custom space is a root board with no project. Cycles are refused in Rust (`workspace::would_cycle`) and the direct case by a CHECK; depth is capped at 32; a parent with children cannot be deleted. A board placement (`board_items`) references a canonical entity through one typed nullable foreign key per kind, never a polymorphic id, so a missing target cannot be created. Deleting the target sets the key to NULL and the card shows as missing instead of vanishing. Content-only kinds (code, table, shape, label, column, group, decision log) keep bounded JSON (≤ 64 KiB). Tasks stay canonical with `tasks.project_id` and `tasks.milestone_id`. A resource is one row per normalized URL (UNIQUE) or managed attachment. Orphan cleanup treats resources, project covers and board items as attachment owners. | Polymorphic `(entity_type, entity_id)` placements would need triggers for integrity and would silently dangle. A board JSON document would duplicate entities and break "place an existing task twice". Per-kind columns cost one column per reference kind but SQLite enforces them. |

## Validation backlog

Resolve foundation choices and record grid and canvas results in M0. Record interfaces for later domains now and finalize recurrence in M2, attachment lifecycle by first file capture, optional providers and signing before their delivery gates.

| Topic | Candidates / validation |
|---|---|
| Rust SQLite crate | rusqlite vs SQLx; compare transaction/migration ergonomics, build/FTS/backup support; choose one |
| Dashboard engine | React Grid Layout or equivalent; test resizing, persistence, nested controls, keyboard alternatives, responsive width |
| Spatial board engine | React Flow vs custom DOM/canvas vs suitable alternative; test interactive cards, nested boards, connectors, accessible fallback, scale, license |
| Typed command contracts | Handwritten shared DTOs vs generated types; ensure Rust/TS schema consistency without overengineering |
| Date/time storage | UTC ISO text vs integer instants; separate local dates and TZ; test DST |
| Recurrence | Supported rule subset / library; materialization horizon, series edit and occurrence override behavior |
| Search | FTS5 availability; external-content vs maintained search table; privacy policy, rebuild, tokenizer |
| Attachment/backup strategy | Managed storage, consistency mechanism, manifest, restore validation, migration backup and orphan cleanup |
| Widget config migration | Schema validation/versioning, unknown type behavior, layout breakpoint strategy |
| Native lifecycle | Capture shortcut conflicts, main window close vs quit, tray opt-in, notification limitations, keychain |
| Security/privacy | Tauri capabilities, safe markdown/links, remote metadata SSRF protections, OS permissions, optional encryption |
| Package/test tooling | Package manager, lockfile, CI and desktop smoke tests, release/signing approach |

## ADR template

### ADR-XXX — Title
- Status: Proposed / Accepted / Rejected / Superseded
- Date:
- Context and requirements:
- Options considered:
- Decision and rationale:
- Consequences and tradeoffs:
- Verification or prototype evidence:
- Migration/compatibility implications:
- Supersedes / related ADRs:

## Change control

Product changes require explicit user approval; implementation changes should be justified and recorded. Update corresponding architecture, schema, design or roadmap docs when accepted. Never invent test results or imply a proposed dependency was installed. Keep historical decisions when superseding them.

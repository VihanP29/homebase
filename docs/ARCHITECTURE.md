# Homebase — Architecture

Status: M0 foundation in source. See [verification status](M0_VERIFICATION.md). Read `PROJECT_BRIEF.md` and root `AGENTS.MD` first. The complete product scope remains committed; the roadmap sequences delivery. Validate library APIs, versions, licenses, and platform behavior in the actual repository before locking dependencies.

See the [M0 plan](M0_PLAN.md) for the inspected environment, dependency evidence, proposed contracts and approval gate. [ADR-016 onward](DECISIONS.md) record proposed refinements.

## 1. Constraints and boundaries

- macOS-first desktop app; keep portable domain logic. Single install, no mandatory account, server, cloud, AI, or paid provider.
- Core capture, task/project/learning operations, boards, search, planning, journal, manual finance, shopping, history, reviews, recommendations and backups must work offline. Weather and optional remote metadata show cached data and freshness.
- SQLite is the source of truth; attachments live in app-controlled storage. Frontend cache is disposable. Widgets and boards reference shared entities rather than cloning data.
- No passive monitoring of other applications, clipboard, browser history or screen. Explicit user-initiated capture only. Local-first is not synonymous with encryption.
- Build a modular monolith. Avoid service proliferation, message brokers, full event sourcing, and speculative framework abstractions.

## 2. Proposed stack

| Layer | Baseline | Validation |
|---|---|---|
| Desktop | Tauri 2 + Rust | Build on target macOS; verify global shortcut, notification, multiwindow, path and signing behavior |
| UI | React + TypeScript + Vite | Strict TS, production build, keyboard navigation |
| Style | Tailwind and accessible primitives (e.g. shadcn/ui) | Pin compatible versions, audit token usage |
| Persistence | SQLite via Rust (proposed rusqlite with bundled SQLite and backup) | Transactions, migration support, backup API, FTS5 availability |
| Local query cache | TanStack Query | Confirm cache invalidation across windows |
| Ephemeral UI state | Component state first, Zustand when justified | No entity copies in persistent client stores |
| Dashboard | React Grid Layout or equivalent | Test keyboard reorder, variable width, drag vs controls |
| Board | React Flow or custom canvas | Test nested navigation, pan/zoom, DOM cards, large boards, a11y, licensing |
| DnD | dnd-kit or compatible native interactions | Verify library coexistence, keyboard alternative |
| Charts | Recharts or equivalent | Accessible text summary, responsive layout |
| Editor | Markdown-first editor | Safe rendering and attachment handling |
| Tests | Rust tests, Vitest, Testing Library, desktop smoke/manual tests | Validate platform-specific runner support |

Keep versions and lockfiles in repository. Prefer a small proof of concept over a dependency choice based solely on familiarity. No Python/FastAPI, Redis, or standalone HTTP service required.

## 3. Logical structure

```text
Native application shell (Tauri)
  React workspaces / dashboard / capture window
    UI design primitives -> feature components -> widgets
    typed command client + TanStack Query cache
                  | invoke / typed results / invalidation events
  Rust command boundary (validate input, authorize scope, map errors)
    application services (use cases, domain invariants)
      repositories / transactions / clock / platform interfaces
        SQLite (relational records, FTS, activity, settings)
        managed attachment and backup directories
    optional integration adapters (network only when enabled)
```

Suggested physical layout (adapt to scaffold, not an obligation to create empty directories):

```text
src/
  app/             shell, navigation, routing, providers
  components/      primitives and shared patterns
  features/        tasks, planner, projects, boards, learning, library,
                   explore, free-time, inbox, journal, timeline, reviews,
                   finances, shopping, goals, habits, search, settings
  widgets/         registry, dashboard host, widget adapters
  lib/             typed commands, query keys, formatting
  styles/          tokens, themes
src-tauri/
  src/             commands, services, db/repositories, platform, integrations
  migrations/      ordered SQL migrations
  tests/           integration fixtures
```

Keep feature ownership clear; import shared contracts and primitives rather than another feature's UI internals. Extract reusable helpers only once genuine duplication or cross-feature invariants appear.

## 4. Command and consistency contract

- Commands correspond to use cases, e.g. `create_task`, `complete_task`, `convert_inbox_item`, `schedule_task`, `update_widget_layout`, `record_learning_session`. Avoid unrestricted SQL exposed to the webview.
- Validate typed requests in Rust, even if frontend validated. Return typed DTOs and stable error codes (validation, not_found, conflict, permission, unavailable, unexpected). Present meaningful actionable errors; redact secrets and private content in logs.
- One transaction for related entity mutations and durable activity records; retry only transient failures, not arbitrary writes. Repeated completion is idempotent; use client operation IDs for retryable create/convert flows where needed.
- On successful commit, invalidate relevant query keys and emit a minimal change notification to other windows. Requery on focus/reconnect; an ephemeral notification is not the historical event log. Never emit success before commit.
- Local invoke reads and writes must run even when the webview reports offline. Set TanStack Query networkMode to `always` for both, disable automatic mutation retries and give optional network adapters independent policies. Reconcile missed events by refetching. Purge stale sensitive data on privacy changes and clear caches after restore.
- Use optimistic updates only for reversible actions with rollback and revalidation. Disable duplicate submissions or deduplicate them. Preserve edits if save fails. Use revision checks on concurrently edited content if multiwindow writes warrant them.
- Store instants as UTC epoch milliseconds. local date-only and wall-clock recurring schedules retain explicit semantics and timezone (see DATA_MODEL). Inject a clock in tests.

## 5. Widget platform

A widget type definition has a stable type ID, title, icon, default/min/max grid dimensions, config schema and version, privacy defaults, and render/settings adapters. A persisted instance stores configuration and references. Breakpoint placements store geometry. Domain data stays in the referenced records. Examples: `task-list` with area/list/date filters; `today-focus`; `schedule`; `project-next-actions`; `learning-resume`; `free-time`; `rediscovery`; `budget`; `weather`; `shopping`; `journal`; `timeline`; `quick-capture`; `board-shortcut`.

Host responsibilities: register known types, validate and migrate configs, render per-widget error/empty/offline states, offer edit mode, resize/reorder, remove instance without deleting domain records, update a draft after each gesture or keyboard action, commit all placements atomically on Done, discard on Cancel, retain draft on failure, restore default layout without losing data, handle unavailable widget types gracefully. Compact and expanded widgets use the same query and mutation contracts as their workspaces. Give keyboard and menu equivalents to dragging. No arbitrary user JS plugins in core.

## 6. Spatial boards

Board = navigable container with stable ID, optional parent board and context (project/topic/custom). BoardItem = visual placement with a typed target or bounded widget configuration. Connectors are separate edges between placements on the same board. Coordinates in board space independent of zoom; store bounds, z-order, item configuration. Board deletion removes placements, not shared targets by default. Validate parent cycles, connector endpoints and access to targets. Provide missing-target placeholders. Persist final board position/size on gesture completion or keyboard commit, with retry on failure. Keep viewport separate from world coordinates. The dashboard has its own explicit Done/Cancel model. Keep transient drag state in the UI. Start with basic cards, notes, links and sub-boards, then add connectors and richer widgets. Pan, zoom, breadcrumbs, selection, grid snap, keyboard movement and accessible list alternative. Benchmark many cards before choosing a canvas implementation; don't load every nested board at once.

## 7. Domain services

| Service | Responsibilities |
|---|---|
| Capture | Parse explicit captures; save raw immediately; convert transactionally; dedup optional |
| Tasks | Areas/lists, status, recurrence, dependencies, task/project/topic links |
| Scheduling | Local events, time blocks, priorities, conflicts, date/time semantics |
| Projects/Boards | Outcomes, milestones, next actions, canvas placement, nested navigation |
| Learning | Topics, paths, sessions, next step, resources, optional progress |
| Resources | URL normalization, file storage, tagging, metadata fetch, consumption state |
| Explore/Recommendations | Casual interests, free-time filtering/ranking, snooze/dismiss, rediscovery |
| Activity/Review | Meaningful events, privacy filters, weekly review snapshots, historical search |
| Journal/Goals/Habits | Private entries, intentions, flexible occurrence history |
| Finance/Shopping | Integer minor-unit transactions, budgets, subscriptions, confirmed conversions |
| Search | Permission/privacy-aware FTS index, entity routing, command palette |
| Settings/Layout | Theme, widget configuration, shortcut and module preferences |
| Backup/Integrations | Consistent export/restore, optional provider adapters, status and cache |

## 8. Activity and recommendations

Apply configurable recording and privacy rules inside the use case. Store required business history and retry identities independently of removable activity. Emit cache invalidations even with recording disabled. Activity is an append-oriented history of meaningful state changes, not event sourcing. Persist selected events with minimal metadata, visibility, timestamps, and links to originating entities. Exclude journal body, financial amounts and other sensitive details from general feed unless explicitly opted in. Support user deletion/hiding and privacy changes. Use snapshots for completed reviews so historical summaries are stable; redact or delete historical snapshots containing content the user removes when appropriate.

Recommendations start deterministic: filter out archived/dismissed/snoozed/consumed items unless explicitly eligible for revisiting, incompatible context/budget, and known duration exceeding available time. Show unknown duration separately. Rank by interest, fit, age/rediscovery, and repeat penalty. Persist exposure only on meaningful display/interaction, with cooldown and user explanation. No AI required, no guilt language, no location or journal inference without opt-in.

## 9. Storage and operations

- Use OS app data directory and separate dev/test database locations. Start with one serialized SQLite worker per active profile off the UI thread, a process-level profile lock, rollback journal, FULL synchronization, enforced foreign keys on every connection and bounded waits. Revisit WAL after contention measurements and SQLite fix verification. Keep backup destination connections separate.
- Ordered transactional migrations. Test fresh install and upgrade from previous supported versions. Backup before risky upgrades; fail safely, never silently reset database.
- Backup using SQLite consistent backup API or equivalent (not just copying a live WAL DB), with manifest, schema version and managed attachments. Stage file writes and backup snapshots to avoid mismatched records/files. Restore to staging, validate integrity/paths, keep rollback backup, replace only after closing connections and confirming. Test actual restore.
- The M0 restore harness keeps a synced, independent copy of the closed database before replacing the active file. After a process interruption, writes to the reopened profile cannot change that copy. The [portable export format](PORTABLE_EXPORT.md) describes a separate user-selected interchange format for future implementation.
- M7 restore verifies the attachment manifest against the staged database before installing files. Every attachment must have a matching manifest entry or an explicit missing marker. Installed bytes are verified again before publication. See ADR-063.
- Managed attachment paths are relative opaque IDs; validate types/size, sanitize paths, never trust imported paths; do not silently delete originals. Cleanup orphaned files safely after committed deletes.
- Use OS keychain for integration secrets. No keys in source, logs, or backups. List enabled Tauri capabilities explicitly. Restrict registered application commands with AppManifest::commands and window permissions, validate the native caller and limit production CSP to bundled resources and needed IPC. Deny remote IPC, arbitrary shell and broad file access. Always validate paths, URLs and command parameters. Render markdown as safe content, do not execute HTML or remote scripts. Open approved http(s) URLs externally; block unexpected schemes. Metadata requests use timeouts, size caps, redirect restrictions, and deny local/private network addresses by default.
- Conversion to private content must protect the original capture and all derived surfaces including previews, attachment thumbnails, indexes, snapshots and caches. Require explicit approval for sensitive exports. Explain that previous external copies retain their data. Keep recovery snapshots in restricted application storage. Checksums detect damage and do not establish trust.
- Lock app or hide sensitive widget amounts where appropriate; document OS file permissions and optional disk encryption. No telemetry by default.

## 10. Background work and integration boundaries

M2 implementation (ADR-035/036): a Rust reminder thread started at setup sleeps until the next due instant, for at most 60 s, and is woken by reminder changes. It marks due reminders delivered or missed in one transaction with a unique delivery-log row, then sends at most one native notification through `tauri-plugin-notification` from Rust; webviews hold no notification permission. Recurring-task materialization runs at launch, every 15 minutes and after series changes. Global capture and reminders are best-effort while app runs (including explicitly enabled tray/background mode). Do not imply they work after quit until OS scheduling is implemented and verified. Reconcile missed due reminders on launch; don't spam. Network metadata and weather fetch use bounded timeouts, retries and stale cached values, never block saving. Stop pending retries when an adapter is disabled. External calendar sync begins read-only/import; provider IDs, update timestamps and explicit conflict policy before write sync. External integrations must be removable without deleting local records unexpectedly.

M7 external calendars use manually refreshed, read-only ICS snapshots. The cache is isolated from local writable events. Browser and Share handoffs use an untrusted local launch URL and an explicit review screen. GitHub shortcuts build direct links offline. AI tag suggestions run through the system on-device model only after session consent and an explicit request on a standard capture. Model failure leaves ordinary capture and tag editing available.

## 11. Verification and performance

Test domain invariants, SQL migrations, transactions, recurrence/DST, privacy filters, recommendation scoring, backups, UI keyboard workflows, cross-widget synchronization and multiple windows. Use synthetic data. Benchmark startup, search, grid drag and board pan/zoom on target device with representative seeded data; set budgets after measurements (proposed targets: responsive input at 60fps where practical, quick capture available promptly, search results under ~200ms for 10k entities). Never claim tests passed unless executed; document environment and commands. See ROADMAP and PROGRESS.

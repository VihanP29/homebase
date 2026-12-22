# Homebase — Data model

Status: M0 migrations are in source. Later tables describe the target model. Build migrations in vertical slices rather than creating every table upfront. `PROJECT_BRIEF.md` governs scope; this document establishes cross-module invariants. Exact SQL, naming, indexes and migration IDs should be updated alongside implementation.

## Conventions

- SQLite tables use snake_case; IDs are stable application-generated UUID strings (choose generation library in implementation). FK enforcement enabled on every connection. Use `NOT NULL`, `CHECK`, `UNIQUE` and FKs as appropriate. Avoid SQLite implicit coercion in financial/date operations.
- Mutable entities normally have `id`, `created_at`, `updated_at`, and optional `archived_at`. Add revision/version when conflict detection is needed. Event and join tables need only relevant timestamps.
- Instants use UTC integer epoch milliseconds (proposed ADR-018), with safe-integer checks on the JS boundary; date-only values are `YYYY-MM-DD`; timezone uses IANA identifiers. Do not turn all-day deadlines into UTC midnight. Time intervals use half-open `[start,end)` with end > start. Recurrence stores local wall time and TZ where applicable.
- Money uses nonnegative integer minor-unit magnitudes with explicit ISO currency and direction; never floating point. Do not sum different currencies without explicit conversion.
- Use JSON only for bounded heterogeneous config (widgets, recurrence rules, event metadata), validate schemas and versions. Avoid a generic entity-attribute-value model. Keep relationships relational; do not use unchecked `type/id` pairs for important links. Where polymorphism is essential, use typed nullable FKs with one-target checks or a validated registry. Choose deletion behavior explicitly.

## M0 schema boundary

- `001_settings.sql` sets up `settings` and a single validated preferences row with system theme and activity recording off. The database version lives in SQLite `user_version`. The payload schema version controls decoding. A separate revision guards concurrent edits.
- `002_activity.sql` adds the minimal activity fields below, omitting area and other domain FKs until their tables exist. Require valid privacy and event types, bounded metadata, explicit non-null IDs and an index on occurrence time. Default to private. Use an injected clock and UUID generator in fixtures.
- `003_tasks.sql` (M1 slice 1) adds `areas`, `task_lists`, `tasks` and `task_transitions`. It seeds one structural area (Personal) and list (Tasks) with fixed IDs as the default destination for quick creation; these are containers, not illustrative data. Tasks carry a revision and a status/completed_at consistency check. Local dates are checked with `date(x) IS x` because a NULL comparison would pass a CHECK. Archive is a soft delete that keeps transitions. Tags, subtasks, dependencies, Someday, FTS and activity area FKs arrive in later slices.
- M1 migrations 004–008 (2026-12-16, unreleased). `004_shared.sql`: `tags` (normalized unique name; Rust normalizes Unicode case and whitespace) and `activity_events.area_id`. `005_task_details.sql`: area color and revisions, list revisions; tasks gain `parent_task_id` (one level, same list, enforced by triggers and Rust), `estimate_minutes`, `someday` (excludes a planned date) and Kanban `stage` (todo/doing); `task_tags`, `task_dependencies` (no self links; Rust rejects longer cycles) and `task_tombstones` for permanent deletes. Columns were added with ALTER TABLE because rebuilding `tasks` would cascade-delete transitions. `006_capture.sql`: `attachments` (opaque id = relative path, sniffed MIME, size cap 25 MiB, sha256), `notes` (private or standard), `inbox_items` (immutable raw text/URL/file, source, state, duplicate key), `inbox_item_tags`, single-use `inbox_conversions` with typed nullable task/note targets (`ON DELETE SET NULL` keeps provenance), `task_attachments`, `note_attachments` and `shortcuts`. `007_layout.sql`: `dashboard_layouts` (revision), `widget_instances` (bounded JSON config, unknown types kept), `widget_placements` (`wide` 12 and `compact` 6 columns) and `navigation_items`. `008_search.sql`: the `search_entity_types` registry, `search_documents`, the external-content FTS5 `search_index` and the `search_sources` view as the one domain-to-projection mapping. Tasks, notes and open captures are indexed. Private rows index a neutral title and no body. A cheap drift check on open triggers a rebuild.
- M2 migrations (2026-12-16, unreleased). `009_schedule.sql` (lead): `time_blocks`. Each block stores UTC `start_ms`/`end_ms` plus local intent (`local_date`, `start_time`, `duration_minutes`, `time_zone`), its kind and status, an optional `task_id` and `area_id` (both ON DELETE SET NULL, so the block survives), and a revision. `011_planner.sql` (F): `daily_plans`, `daily_plan_priorities`, `daily_reviews` with `daily_review_items` (kept as history), `focus_sessions` (at most one active, by partial unique index) and `focus_session_events`. `012_reminders.sql` (G): `recurrence_series` (template, rule, anchor, zone, materialized-through date, state), `recurrence_occurrences` (primary key series and date; `task_id` unique, ON DELETE SET NULL; states active/skipped/cancelled; a detached flag), `reminders` (local fire intent plus resolved instants, one optional typed link, state CHECKs), `reminder_deliveries` (unique per reminder and due instant) and `reminder_preferences`. `010_calendar.sql` (E): `calendar_events` (timed rows: local dates, times, zone and resolved `start_ms`/`end_ms`; all-day rows: dates only, exclusive end; canonical `rrule` and `series_end_date`; unique `ics_uid` and `imported_at`; `area_id` and `task_id` ON DELETE SET NULL; revision) and `calendar_event_exceptions` (series and original local date; cancel or override; cascade with the series). Events are indexed in search as `calendar_event`. `reminders.calendar_event_id` references `calendar_events` (ON DELETE SET NULL).
- Keep migrations immutable after release. Apply the pending batch and version marker in one transaction, verifying integrity and FKs before commit. Reject newer versions, invalid existing files and unrecognized nonempty version-zero schemas without rewriting. See [recovery tests](M0_PLAN.md).
- The remaining tables describe the target model. Introduce a relationship only once both endpoints exist. Validate typed targets and keep their FK constraints when extending one-of checks.

## 1. Responsibilities and scheduling

| Table | Core fields (besides common fields) | Constraints / relationships |
|---|---|---|
| areas | name, color, icon, sort_order | User-defined; archive keeps history |
| task_lists | area_id, name, sort_order | FK areas; unique name within area if useful |
| tasks | list_id, parent_task_id?, project_id?, milestone_id?, learning_topic_id?, title, description, status, priority?, due_date?, due_at?, planned_date?, estimate_minutes?, completed_at?, sort_order | FK list; no parent cycles; one deadline representation; milestone must belong to project; status/completion consistent |
| task_transitions | task_id, occurrence_id?, from_status, to_status, changed_at, operation_id | Unique operation ID. Preserve completion/reopen history independently of optional timeline entries. Validate occurrence belongs to task when recurrence arrives. |
| task_dependencies | task_id, depends_on_task_id | Composite PK; no self-links/cycles |
| task_recurrences | task_id, rule, timezone?, anchor_date/time, end condition | One recurrence definition per template; rule validated |
| task_occurrences | template_task_id, occurrence_key, scheduled_date, due_date?, status, completed_at?, override fields | Unique template + occurrence_key; completion not overwritten by next occurrence |
| daily_plans | local_date, timezone, notes?, finalized_at? | One plan per date/timezone policy |
| daily_plan_priorities | daily_plan_id, task_id or occurrence_id, rank | One target per row, unique target per plan |
| calendar_events | title, description?, start_at/end_at or all_day_start/end, timezone, category?, recurrence?, source?, external_id? | Exactly one interval form; end exclusive; provider identity unique per calendar |
| time_blocks | task_id? or occurrence_id?, learning_topic_id?, project_id?, title?, start_at, end_at, timezone, actual_start/end?, status | Supports multiple blocks per task; freeform block allowed; title fallback; conflicts warned rather than globally forbidden |
| reminders | target FK(s) or custom message, fire_at, status, delivered_at?, snoozed_until? | Distinguish pending/delivered/dismissed; idempotent delivery |
| focus_sessions | task_id?, project_id?, learning_topic_id?, planned_minutes?, started_at, ended_at?, state | At most one active session if UX requires; interruption recovery |

Tasks without deadlines are valid. A task can be completed in any view, with one authoritative mutation, transition history and an activity event when permitted. Today means explicitly selected/planned today or due today according to documented filter; overdue obligations may appear separately. Actual elapsed work can be derived from sessions/blocks. Recurring task display must use occurrence state, not template completion; design unified task/occurrence DTO before recurrence UI. Recurrence materializes a bounded horizon and is idempotent; preserve history across rule edits. No automatic forced rollover.

## 2. Projects, learning and boards

| Table | Core fields | Relationships / invariants |
|---|---|---|
| projects | area_id?, title, summary, status, cover_attachment_id?, goal, success_criteria, progress_mode, manual_progress? | Status active/planned/on_hold/someday/completed/archived; manual progress 0–100 |
| project_topics | project_id, topic_id | Unique pair when learning arrives |
| milestones | project_id, title, status, target_date?, completed_at?, sort_order | Belongs to one project |
| project_decisions | project_id, title, context, decision, alternatives, status, decided_at | Historical decisions retained |
| learning_topics | title, description, motivation?, category?, state, next_step?, understanding?, estimated_minutes? | Optional progress; no compulsory deadlines |
| topic_questions | topic_id, question, state, sort_order | Keep unanswered questions across sessions |
| learning_topic_links | from_topic_id, to_topic_id, relation_type | Related/prerequisite; reject prerequisite cycles |
| learning_paths | title, description | Ordered collection |
| learning_path_topics | path_id, topic_id, position | Unique path/topic and position |
| learning_sessions | topic_id, started_at, ended_at?, notes, insights?, questions?, next_step? | Duration derived; session close updates topic resume point transactionally |
| session_topics | session_id, topic_id | Additional topics covered, unique pair. Primary topic owns the resume point. |
| learning_exercises | topic_id, title, prompt, status?, solution_notes? | Optional practice; not necessarily a task |
| learning_milestones | topic_id, title, status, sort_order | Optional |
| boards | title, parent_board_id?, owning_project_id?, owning_topic_id?, layout_mode, archived_at | Root has at most one owner. Unique non-null owner per project or topic. Children inherit via parent only. Reject cycles. Allow custom roots. |
| notes | title?, markdown_body, privacy | Reusable standalone note; private visibility respected |
| board_items | board_id, kind, x, y, width, height, z_index, config_json, config_version, typed target FK columns | Exactly appropriate target for kind; dimensions > 0; board links cannot introduce ancestry cycles |
| board_connectors | board_id, source_item_id, target_item_id, label?, style_json | Both endpoints in same board; cascade when placement removed |

**As built in M5 (migrations 022–026; ADR-050 to ADR-054).**
- **Core (022).** `journal_entries` (private by default, rediscovery opt-in per entry), `goals`, `habits`, `weekly_reviews` (one per week; a completed review must hold a snapshot). Global search sees journal entries only as "Journal entry · <date>" (or a standard entry's title) and never their bodies; only completed reviews are searchable.
- **Journal (023).** Templates, entry tags, ordered attachments (RESTRICT; owned in orphan cleanup) and typed links to a task, project, milestone, topic, resource, event or goal (a deleted target removes only the link).
- **Timeline (024).** A single policy revision row, per-kind recording overrides (on unless turned off) and private-by-default manual entries. Activity titles are resolved at read time, never stored.
- **Weekly Reset (025).** Typed priorities with title snapshots and `done_at`, highlights, default skipped sections, and freeze triggers on completed reviews.
- **Goals and habits (026).** Goal links to projects, tasks, milestones and habits; one occurrence row per habit and local day; a pause history that is never deleted; habit reminder records so roll-forward never duplicates.

**As built in M4 (migrations 017–021; ADR-045 to ADR-049).**
- **Core (017).** `learning_topics` (states curious → revisit later, next step, interest, estimated minutes, queue position, last session, optional knowledge board UNIQUE), `project_topics`, `topic_resources`, `explore_items` (15 categories; setting, medium, energy, cost, location, optional Library resource and image; saved or experienced; no due dates), `resource_collections` and `collection_resources`. `board_items` gains `learning_topic_id`, `explore_item_id` and `collection_id`.
- **Learning (018).** `learning_items` (question, exercise or milestone), prerequisites (cycles refused) and related topics, paths with ordered topics, topic notes, sessions (one open at a time; resumed-from, starting point, next step, covered topics, resources used), `learning_settings` (progress display opt-in) and Inbox provenance.
- **Explore (019).** `bookmarked_at`, tags, `explore_experiences` (every time an item was experienced), `explore_conversions` (task or project, confirmed), Inbox provenance, and a trigger that refuses to delete an image attachment an item still shows.
- **Recommendations (020).** Preferences (on/off, frequency, cooldown days), excluded categories and a feedback log of shown, started, saved for later, experienced, hidden, snoozed and no-longer-relevant actions.
- **Library (021).** On `resources`: estimated minutes, resume position and `details_revision`. Annotations, note ↔ resource references and dismissed duplicate hints.

**As built in M3 (migrations 013–016; ADR-041 to ADR-043).**
- **Boards.** `boards` holds the tree through `parent_board_id`, with kind `project` or `space`, a pinned flag and the viewport. A project points at its root board through `projects.board_id` (UNIQUE), not through an owner column on the board.
- **Projects.** `projects` (name, description, status, area, cover attachment, progress mode, manual progress, `pinned_task_id`, `last_worked_at`) and `milestones` (due date, open/done). 014 adds `project_objectives` (objectives and success criteria), `project_phases` (roadmap), `project_decisions` (superseded, never deleted) and `project_notes`.
- **Tasks.** `tasks.project_id` and `tasks.milestone_id` (ON DELETE SET NULL).
- **Placements.** `board_items` has one typed nullable FK per reference kind (task, note, milestone, resource, attachment, child board, project, Inbox item). It allows at most one reference, and a reference kind must match its column. A deleted target sets the FK to NULL and the card shows as missing. Content kinds keep JSON ≤ 64 KiB. `board_connectors` join two placements on the same board; 015 adds triggers that enforce same-board containers and endpoints, plus `pin_order` and `board_template_runs`.
- **Resources.** `resources` (link with UNIQUE `normalized_url`, or file with an attachment), `project_resources`, and from 016 `resource_tags`, `resource_inbox_conversions` and the columns `content_type`, `favorite`, `reading_status`, `last_opened_at`, `link_broken_at`.

Use explicit board target references for task, project, milestone, decision, topic, resource, collection, note, image/attachment and sub-board; non-reference widgets use type/config. Board items are placements only. Removing a placement cannot delete an underlying task or resource. Root board creation and project/topic creation are atomic. Derive project/topic root from boards. Enforce both connector endpoints via composite references to (board_id, item_id) on placements, using a matching unique key. Project progress calculated from completed milestones or tasks under a declared mode; zero denominator displays “not started” rather than fake percentage.

## 3. Capture, resources and discovery

| Table | Core fields | Relationships / invariants |
|---|---|---|
| inbox_items | raw_text?, original_url?, attachment_id?, source, captured_at, state, privacy | At least one payload; raw capture immutable or retain original; convert exactly once per operation |
| inbox_conversions | inbox_item_id, target_type, typed target FK, converted_at, operation_id | Unique operation ID; preserve provenance; validate one target |
| resources | title, resource_type, original_url?, normalized_url?, attachment_id?, note_id?, description?, thumbnail_attachment_id?, duration_minutes?, consumption_state, saved_at, last_opened_at?, consumed_at?, metadata_status, metadata_fetched_at?, favorite | Keep original URL; canonicalize conservatively; permit explicit separate records where needed |
| resource_collections | name, description? | User-defined |
| collection_resources | collection_id, resource_id, position | Unique pair |
| project_resources | project_id, resource_id | Unique pair |
| topic_resources | topic_id, resource_id, position? | Unique pair |
| session_resources | session_id, resource_id | Unique pair |
| resource_annotations | resource_id, note, position_hint? | No promise of exact resume if external provider unsupported |
| explore_items | title, category, description?, resource_id?, image_attachment_id?, duration_minutes?, cost_minor?, currency?, location_text?, context_json, interest_level?, state, saved_at, last_viewed_at?, experienced_at? | No mandatory due date; state saved/experienced/archived; optional explicit conversion to action |
| explore_conversions | explore_item_id, task_id? / project_id?, operation_id | One target, explicit action, preserve source |
| recommendation_history | resource_id? / explore_item_id? / topic_id? / project_id? / journal_entry_id? / shopping_item_id?, shown_at, context_json, outcome, score_version | Exactly one candidate; journal eligible only with explicit opt-in; no repeated dismissed item |
| recommendation_controls | Same typed candidate FKs as history, snoozed_until?, dismissed_at? | One row per canonical candidate, independent of exposure history |
| recommendation_preferences | category, enabled, cooldown, optional weight settings | Per-category overrides. Global enable and frequency live in settings. |
| tags | name, color? | Case-insensitive normalized unique name |
| *_tags | entity-specific FK + tag_id | Use join tables rather than unchecked generic IDs |
| attachments | relative_path, original_name, mime_type, byte_size, checksum?, created_at | Managed files; safe path; lifecycle tracked |

Use typed joins for attachments on tasks, projects and journal entries, and for references to shared notes from projects and topics. Retain managed files until no references remain. Convert Inbox items atomically, retaining the original under at least the destination privacy restrictions. Enforce one successful conversion per single-use capture, independently of retries. Separate placement and linking actions can reuse its target.

Resource and explore entries can link to each other without duplication of resource metadata. Store normalized URL for dedup suggestions; preserve meaningful query parameters and do not collapse different videos/articles. Fetch metadata asynchronously only when enabled; capture first. Dismissal/snooze applies across recommendation surfaces using one candidate identity for aliases of the same saved item. Keep permanent dismissals separate from exposure history. Clearing history preserves explicit exclusions, dismissals and consent unless specifically changed. Journal eligibility requires per-entry opt-in. Wishlist eligibility begins with shopping.

## 4. Reflection, history, personal growth

| Table | Core fields | Relationships / invariants |
|---|---|---|
| journal_entries | local_date, entry_type, title?, body_markdown, mood?, energy?, visibility, allow_rediscovery | Default private; multiple entries/day allowed |
| journal_templates | name, body_markdown | User-defined, private by default |
| journal_links | journal_entry_id, typed target FKs | User-controlled; avoid exposing contents via generic previews |
| activity_events | id, event_type, occurred_at, entity_type, entity_id?, area_id?, privacy, metadata_json, hidden_at?, operation_id? | Append meaningful events; minimal immutable metadata; intentionally allow tombstoned target IDs; unique operation/type where needed |
| weekly_reviews | week_start_date, timezone, state, started_at, completed_at?, summary_json, reflection_entry_id? | Draft vs completed snapshot; one completed review per week or explicit version policy |
| weekly_review_priorities | review_id, task_id?/project_id?/topic_id?/goal_id?, rank, note? | Typed targets; historical snapshot title if allowed |
| goals | title, area_id?, description?, target_date?, state, progress_mode, target_value?, unit? | Optional target and manual progress |
| goal_projects/tasks/milestones/habits | goal_id, appropriate target_id | Separate relational joins |
| habits | name, area_id?, frequency_rule, timezone, target_count, state, reminder_config? | Flexible frequency, pause support |
| habit_occurrences | habit_id, local_date, occurrence_key, count, recorded_at | Unique appropriate key; missed days do not erase records |

Typed context links for project, topic and area filters arrive with their modules. Before resolving any link, validate the target and current visibility. A historical subject ID may survive deletion as a tombstone and cannot authorize a live action. Respect recording policy independently of completion history, deduplication and cache invalidation. Activity events are not a substitute for domain tables. Capture `task.completed`, `resource.saved`, `learning.session_completed`, milestone changes, etc. in the same transaction as authoritative writes. Do not log every keystroke/layout mutation. Do not store private journal text or financial amounts in general metadata. Deletion/privacy changes must redact or remove affected history, indexes and review snapshots according to user-visible policy. Timeline links degrade gracefully after entity deletion. Completed review is a snapshot, not a query that changes every week.

## 5. Finances, shopping and utility data

| Table | Core fields | Relationships / invariants |
|---|---|---|
| finance_categories | name, direction, color? | User-defined income/expense categories |
| financial_transactions | direction, amount_minor, currency, local_date, category_id?, merchant?, description?, source?, import_key? | Positive magnitude, direction explicit; dedup import keys; manual only initially |
| budgets | period_start, period_end, currency, category_id?, limit_minor | Positive/zero limits, end exclusive; no overlapping same-scope budgets unless supported |
| subscriptions | title, amount_minor, currency, recurrence, next_due_date, state | Forecast separate from actual transactions; cancellation retained |
| savings_goals | title, currency, target_minor, saved_minor, target_date? | Nonnegative amounts; do not imply bank balances |
| shopping_lists | name, kind, sort_order | Grocery/essentials/wishlist etc. |
| shopping_items | list_id, name, quantity?, estimate_minor?, currency?, url?, category?, store?, notes?, priority?, state, purchased_at?, transaction_id? | Optional transaction created only on confirmation; unique transaction association |
| weather_cache | location_key, payload_json, fetched_at, expires_at, provider | Cached read model, not fabricated live data |
| utility_items | type, title, config_json, config_version | Clocks, links, countdowns, optional custom images |

Use currency-aware totals, explicit budget periods, and separate forecasts from realized spend. Never treat a wishlist estimate as an expense. CSV import previews mapping and duplicate detection before committing.

### As built in M6

The following SQLite tables supersede the planning names above. Migrations 027–031 are additive to M5. Migration 032 finalizes the placeholder checkpoints as described in ADR-056. The normal upgrade backup and staged restore both cover those profiles.

| Migration | Tables and ownership | Persistence rules |
|---|---|---|
| 027 | `finance_settings`, `finance_categories`, `transactions`, `budgets`, `bills`, `shopping_items` | One preference row. Expense and income names are unique per kind while active. Each amount carries a currency. Budgets are unique per month, category or whole month, and currency. Recurring bills include subscriptions. Shopping has seven collection keys and an optional confirmed transaction FK. A partial unique index limits shopping transactions to one per source item. |
| 028 | `finance_state`, `bill_anchors`, `bill_payments`, `savings_goals`, `savings_contributions`, `purchase_plans`, `finance_import_batches`, `finance_import_rows` | Seed categories once. Bill payment, advancement and expense commit together. Signed contributions determine savings. A plan may reference a shopping item by ID. CSV batches hold counts and row links, with fingerprints on transactions. |
| 029 | `shopping_purchases`, `shopping_inbox_conversions`, `shopping_rediscovery` | Purchase history holds optional actual prices and undo timestamps. Confirmation links the purchase and item to the same expense. Conversion is single-use and retryable by operation ID. Rediscovery records keep, snooze and dismissal independently of history. |
| 030 | `weather_settings`, `weather_cache` | Default disabled. One selected place, coordinates, unit preference and revision. One metric JSON cache with coordinates, source, fetch and attempt times, and a bounded error code. A failed refresh preserves data. |
| 031 | `countdowns`, `utility_photos`, `quick_links` | Events, travel and birthdays retain local date, optional wall time and IANA zone. Ordered photos reference managed attachments with ON DELETE RESTRICT and orphan protection. Links are ordered HTTP(S) destinations. |
| 032 | Checkpoint compatibility and shopping needs index | Install wholly missing reserved slots transactionally. Validate present slices and require the entire schema after upgrade. |

Search projects transaction descriptions only, bill names and notes, and shopping names, stores, categories and notes. No amount columns are indexed. The two new activity kinds carry IDs only. Weekly Reset shows the selected week's spending, balances for intersecting months, bills overdue or due within seven days, and unarchived needed items. Skipped sections contribute no snapshot data.

Layout instances keep configurations and references. Shared quick links use version 2 with a legacy list until explicit import. Other M6 widgets use version 1. Photos never embed files into layout JSON.

### M7 compatibility and integration data

Migration 033 expands the recommendation category and feedback type allowlists while preserving existing rows. Journal eligibility is still the per-entry flag. Journal deletion or opt-out removes its recommendation feedback. Discovery reads the date label, revision and creation time.

Migration 034 adds `external_calendar_sources` and `external_calendar_events`. A source has its own display name, zone, enabled flag, revision and last successful refresh. Each cached event belongs to one source and retains a stable local ID keyed by the provider UID. A refresh replaces that source's snapshot transactionally. These rows never become local editable events.

The menu bar preference lives in existing SQLite settings. Capture handoff and AI consent are session state. Neither is backed up.

## 6. Dashboard, settings and search

| Table | Core fields | Relationships / invariants |
|---|---|---|
| custom_spaces | name, root_board_id? | Typed board reference, validate navigation |
| navigation_items | destination_key?, space_id?, board_id?, position, pinned | Exactly one destination. Built-in route keys allowlisted. |
| dashboard_layouts | name, revision, is_active | Preserve default and custom layouts |
| widget_instances | layout_id, type_id, config_json, config_version, pinned, collapsed, sort_order | One config across widths. Preserve unknown types. |
| widget_placements | instance_id, breakpoint_key, grid_x/y/w/h | Unique instance and breakpoint. Validate size, bounds and non-overlap for the full draft. |
| settings | key, value_json, schema_version, revision | Validated typed settings; no credentials |
| integration_accounts | provider, external_account_id, state, cursor?, last_sync_at? | Secrets in OS keychain, not SQLite |
| external_calendars | integration_account_id, external_calendar_id, title, sync_policy | Unique provider calendar identity |
| search_documents | rowid (integer PK), entity_type, entity_id, title, body, visibility, updated_at | Unique typed key; FTS5 index; privacy filter before result/snippet |

Proposed M1 search uses an external-content FTS5 index on search_documents. Update the projection in the domain transaction. Maintain the index with insert/update/delete triggers, backfill existing rows and test rebuild from domain tables. Exclude private bodies by default. Enforce visibility before counts, snippets or suggestions and provide scoped private search inside authorized workspaces. Rebuildable index, not source of truth. Private data indexing/visibility must follow explicit search preferences; prevent leakage into global previews. Prefix/text normalization tested. Use indexes for actual queries: task list/status/planned date/due date; events/time blocks start/end; resources saved/last opened; activity occurred_at/type; reviews week; finance date/category; board item board_id. Add performance indexes after measuring. Migration tests must assert FK checks and FTS consistency.

## 7. Key relationship overview

```mermaid
erDiagram
  AREA ||--o{ TASK_LIST : contains
  TASK_LIST ||--o{ TASK : groups
  PROJECT o|--o{ TASK : owns
  PROJECT ||--o{ MILESTONE : defines
  TASK ||--o{ TASK_OCCURRENCE : repeats
  TASK o|--o{ TIME_BLOCK : scheduled_as
  PROJECT ||--o{ PROJECT_RESOURCE : links
  RESOURCE ||--o{ PROJECT_RESOURCE : linked
  LEARNING_TOPIC ||--o{ TOPIC_RESOURCE : links
  RESOURCE ||--o{ TOPIC_RESOURCE : linked
  LEARNING_TOPIC ||--o{ LEARNING_SESSION : records
  BOARD ||--o{ BOARD_ITEM : places
  BOARD o|--o{ BOARD : nests
  DASHBOARD_LAYOUT ||--o{ WIDGET_INSTANCE : configures
  WIDGET_INSTANCE ||--o{ WIDGET_PLACEMENT : positions
  SHOPPING_LIST ||--o{ SHOPPING_ITEM : contains
```

## 8. Transaction scenarios

1. Complete task: verify current state; update status/time; append transition and one permitted activity event; update FTS; commit; invalidate task, project, dashboard, planner, timeline and review queries. Reopen is explicit and may emit separate event. Repeated completion doesn't duplicate.
2. Convert inbox: validate still eligible; create/link target; record conversion with unique operation ID; mark converted; commit. If network metadata fails, raw item/target remains. Retry returns same target or a clear conflict.
3. Schedule work: create/update time block, check interval, return overlap warnings, keep task deadline unchanged; update all schedule surfaces. Explicit override of conflict is allowed.
4. Finish learning session: persist end, notes, next step and linked resources; update topic resume info; record event once if enabled.
5. Delete board item: remove placement/incident connectors, retain canonical target. Archive entity separately; display missing/archived state as designed.
6. Confirm shopping expense: create transaction and link purchased item atomically; retry does not create duplicates.
7. Complete weekly reset: persist dated snapshot and priorities; optional journal link; record review event if enabled. Later mutations do not silently rewrite prior snapshot.

## 9. Migration sequencing

| Milestone | First migrations and deferred relationships |
|---|---|
| M0 | Settings and activity as above. Widget contracts use development fixtures. |
| M1 | Areas, lists, tasks, transitions, tags, standalone notes, Inbox, conversions, navigation order, layout, widget placements, FTS and activity area FK. Include managed attachments and backup coverage with first file support. |
| M2 | Plans, recurrence and occurrences, blocks, calendars, reminders, focus and occurrence links on transitions. |
| M3 | Projects, milestones, boards, spaces, pins, decisions, basic resources and project links. Extend tasks, placements, conversions, calendar and activity with project context. |
| M4 | Resource enrichment, collections, learning, Explore, recommendation state and remaining project/topic links. |
| M5 | Journal, review snapshots, goals, habits, timeline context, selected journal eligibility and private conversion links. |
| M6 | Finance, shopping, confirmed expense links, wishlist eligibility and utilities/weather. |
| M7 | Provider identities, sync state and hardening. Credentials stay in the OS keychain. |

Test upgrade from populated earlier schemas, preservation of links and restore with synthetic fixtures at every stage.

# Homebase — Data model

Status: proposed relational design for review, not an applied schema. Build migrations in vertical slices rather than creating every table upfront. `PRODUCT_BRIEF.md` governs scope; this document establishes cross-module invariants. Exact SQL, naming, indexes and migration IDs should be updated alongside implementation.

## Conventions

- SQLite tables use snake_case; IDs are stable application-generated UUID strings (choose generation library in implementation). FK enforcement enabled on every connection. Use `NOT NULL`, `CHECK`, `UNIQUE` and FKs as appropriate. Avoid SQLite implicit coercion in financial/date operations.
- Mutable entities normally have `id`, `created_at`, `updated_at`, and optional `archived_at`. Add revision/version when conflict detection is needed. Event and join tables need only relevant timestamps.
- Instants use UTC ISO-8601 consistently or integer epoch (choose one before migration); date-only values are `YYYY-MM-DD`; timezone uses IANA identifiers. Do not turn all-day deadlines into UTC midnight. Time intervals use half-open `[start,end)` with end > start. Recurrence stores local wall time and TZ where applicable.
- Money uses signed/unsigned integer minor units with explicit ISO currency and direction; never floating point. Do not sum different currencies without explicit conversion.
- Use JSON only for bounded heterogeneous config (widgets, recurrence rules, event metadata), validate schemas and versions. Avoid a generic entity-attribute-value model. Keep relationships relational; do not use unchecked `type/id` pairs for important links. Where polymorphism is essential, use typed nullable FKs with one-target checks or a validated registry. Choose deletion behavior explicitly.

## 1. Responsibilities and scheduling

| Table | Core fields (besides common fields) | Constraints / relationships |
|---|---|---|
| areas | name, color, icon, sort_order | User-defined; archive keeps history |
| task_lists | area_id, name, sort_order | FK areas; unique name within area if useful |
| tasks | list_id, parent_task_id?, project_id?, milestone_id?, learning_topic_id?, title, description, status, priority?, due_date?, due_at?, planned_date?, estimate_minutes?, completed_at?, sort_order | FK list; no parent cycles; one deadline representation; milestone must belong to project; status/completion consistent |
| task_dependencies | task_id, depends_on_task_id | Composite PK; no self-links/cycles |
| task_recurrences | task_id, rule, timezone?, anchor_date/time, end condition | One recurrence definition per template; rule validated |
| task_occurrences | template_task_id, occurrence_key, scheduled_date, due_date?, status, completed_at?, override fields | Unique template + occurrence_key; completion not overwritten by next occurrence |
| daily_plans | local_date, timezone, notes?, finalized_at? | One plan per date/timezone policy |
| daily_plan_priorities | daily_plan_id, task_id or occurrence_id, rank | One target per row, unique target per plan |
| calendar_events | title, description?, start_at/end_at or all_day_start/end, timezone, category?, recurrence?, source?, external_id? | Exactly one interval form; end exclusive; provider identity unique per calendar |
| time_blocks | task_id? or occurrence_id?, learning_topic_id?, project_id?, title?, start_at, end_at, timezone, actual_start/end?, status | Supports multiple blocks per task; freeform block allowed; title fallback; conflicts warned rather than globally forbidden |
| reminders | target FK(s) or custom message, fire_at, status, delivered_at?, snoozed_until? | Distinguish pending/delivered/dismissed; idempotent delivery |
| focus_sessions | task_id?, project_id?, learning_topic_id?, planned_minutes?, started_at, ended_at?, state | At most one active session if UX requires; interruption recovery |

Tasks without deadlines are valid. A task can be completed in any view, with one authoritative mutation and activity event. Today means explicitly selected/planned today or due today according to documented filter; overdue obligations may appear separately. Actual elapsed work can be derived from sessions/blocks. Recurring task display must use occurrence state, not template completion; design unified task/occurrence DTO before recurrence UI. Recurrence materializes a bounded horizon and is idempotent; preserve history across rule edits. No automatic forced rollover.

## 2. Projects, learning and boards

| Table | Core fields | Relationships / invariants |
|---|---|---|
| projects | area_id?, title, summary, status, cover_attachment_id?, goal, success_criteria, progress_mode, manual_progress?, root_board_id? | Status active/planned/on_hold/someday/completed/archived; manual progress 0–100 |
| milestones | project_id, title, status, target_date?, completed_at?, sort_order | Belongs to one project |
| project_decisions | project_id, title, context, decision, alternatives, status, decided_at | Historical decisions retained |
| learning_topics | title, description, motivation?, category?, state, next_step?, understanding?, estimated_minutes?, root_board_id? | Optional progress; no compulsory deadlines |
| learning_topic_links | from_topic_id, to_topic_id, relation_type | Related/prerequisite; reject prerequisite cycles |
| learning_paths | title, description | Ordered collection |
| learning_path_topics | path_id, topic_id, position | Unique path/topic and position |
| learning_sessions | topic_id, started_at, ended_at?, notes, insights?, questions?, next_step? | Duration derived; session close updates topic resume point transactionally |
| learning_exercises | topic_id, title, prompt, status?, solution_notes? | Optional practice; not necessarily a task |
| learning_milestones | topic_id, title, status, sort_order | Optional |
| boards | title, parent_board_id?, owning_project_id?, owning_topic_id?, layout_mode, archived_at | No parent cycles; define ownership inheritance; generic custom boards allowed |
| notes | title?, markdown_body, privacy | Reusable standalone note; private visibility respected |
| board_items | board_id, kind, x, y, width, height, z_index, config_json, config_version, typed target FK columns | Exactly appropriate target for kind; dimensions > 0; board links cannot introduce ancestry cycles |
| board_connectors | board_id, source_item_id, target_item_id, label?, style_json | Both endpoints in same board; cascade when placement removed |

Use explicit board target references for task, project, topic, resource, note, image/attachment and sub-board; non-reference widgets use type/config. Board items are placements only. Removing a placement cannot delete an underlying task or resource. Root board creation and project/topic creation are atomic. Avoid circular FK creation pain by choosing one owning relationship with a unique root marker, or create staged nullable references in a transaction. Project progress calculated from completed milestones or tasks under a declared mode; zero denominator displays “not started” rather than fake percentage.

## 3. Capture, resources and discovery

| Table | Core fields | Relationships / invariants |
|---|---|---|
| inbox_items | raw_text?, original_url?, attachment_id?, source, captured_at, state, conversion_operation_id? | At least one payload; raw capture immutable or retain original; convert exactly once per operation |
| inbox_conversions | inbox_item_id, target_type, typed target FK, converted_at, operation_id | Unique operation ID; preserve provenance; validate one target |
| resources | title, resource_type, original_url?, normalized_url?, attachment_id?, description?, thumbnail_attachment_id?, duration_minutes?, consumption_state, saved_at, last_opened_at?, consumed_at?, metadata_status, metadata_fetched_at?, favorite | Keep original URL; canonicalize conservatively; permit explicit separate records where needed |
| resource_collections | name, description? | User-defined |
| collection_resources | collection_id, resource_id, position | Unique pair |
| project_resources | project_id, resource_id | Unique pair |
| topic_resources | topic_id, resource_id, position? | Unique pair |
| session_resources | session_id, resource_id | Unique pair |
| resource_annotations | resource_id, note, position_hint? | No promise of exact resume if external provider unsupported |
| explore_items | title, category, description?, resource_id?, image_attachment_id?, duration_minutes?, cost_minor?, currency?, location_text?, context_json, interest_level?, state, saved_at, last_viewed_at?, experienced_at? | No mandatory due date; state saved/experienced/archived; optional explicit conversion to action |
| recommendation_history | resource_id? / explore_item_id? / topic_id? / project_id? / journal_entry_id?, shown_at, context_json, outcome, snoozed_until?, dismissed_at?, score_version | Exactly one candidate; journal eligible only with explicit opt-in; no repeated dismissed item |
| recommendation_preferences | category, enabled, cooldown, optional weight settings | Per user/device settings |
| tags | name, color? | Case-insensitive normalized unique name |
| *_tags | entity-specific FK + tag_id | Use join tables rather than unchecked generic IDs |
| attachments | relative_path, original_name, mime_type, byte_size, checksum?, created_at | Managed files; safe path; lifecycle tracked |

Resource and explore entries can link to each other without duplication of resource metadata. Store normalized URL for dedup suggestions; preserve meaningful query parameters and do not collapse different videos/articles. Fetch metadata asynchronously only when enabled; capture first. Dismissal/snooze applies across recommendation surfaces unless user resets it.

## 4. Reflection, history, personal growth

| Table | Core fields | Relationships / invariants |
|---|---|---|
| journal_entries | local_date, entry_type, title?, body_markdown, mood?, energy?, visibility | Default private; multiple entries/day allowed |
| journal_links | journal_entry_id, typed target FKs | User-controlled; avoid exposing contents via generic previews |
| activity_events | id, event_type, occurred_at, entity_type, entity_id?, area_id?, privacy, metadata_json, hidden_at?, operation_id? | Append meaningful events; minimal immutable metadata; intentionally allow tombstoned target IDs; unique operation/type where needed |
| weekly_reviews | week_start_date, timezone, state, started_at, completed_at?, summary_json, reflection_entry_id? | Draft vs completed snapshot; one completed review per week or explicit version policy |
| weekly_review_priorities | review_id, task_id?/project_id?/topic_id?/goal_id?, rank, note? | Typed targets; historical snapshot title if allowed |
| goals | title, area_id?, description?, target_date?, state, progress_mode, target_value?, unit? | Optional target and manual progress |
| goal_projects/tasks/milestones/habits | goal_id, appropriate target_id | Separate relational joins |
| habits | name, area_id?, frequency_rule, timezone, target_count, state, reminder_config? | Flexible frequency, pause support |
| habit_occurrences | habit_id, local_date, occurrence_key, count, recorded_at | Unique appropriate key; missed days do not erase records |

Activity events are not a substitute for domain tables. Capture `task.completed`, `resource.saved`, `learning.session_completed`, milestone changes, etc. in the same transaction as authoritative writes. Do not log every keystroke/layout mutation. Do not store private journal text or financial amounts in general metadata. Deletion/privacy changes must redact or remove affected history, indexes and review snapshots according to user-visible policy. Timeline links degrade gracefully after entity deletion. Completed review is a snapshot, not a query that changes every week.

## 5. Finances, shopping and utility data

| Table | Core fields | Relationships / invariants |
|---|---|---|
| finance_categories | name, direction, color? | User-defined income/expense categories |
| financial_transactions | direction, amount_minor, currency, local_date, category_id?, merchant?, description?, source?, import_key? | Positive magnitude, direction explicit; dedup import keys; manual only initially |
| budgets | period_start, period_end, currency, category_id?, limit_minor | Positive/zero limits, end exclusive; no overlapping same-scope budgets unless supported |
| subscriptions | title, amount_minor, currency, recurrence, next_due_date, state | Forecast separate from actual transactions; cancellation retained |
| savings_goals | title, currency, target_minor, saved_minor, target_date? | Nonnegative amounts; do not imply bank balances |
| shopping_lists | name, kind, sort_order | Grocery/essentials/wishlist etc. |
| shopping_items | list_id, name, quantity?, estimate_minor?, currency?, url?, store?, priority?, state, purchased_at?, transaction_id? | Optional transaction created only on confirmation; unique transaction association |
| weather_cache | location_key, payload_json, fetched_at, expires_at, provider | Cached read model, not fabricated live data |
| utility_items | type, title, config_json, config_version | Clocks, links, countdowns, optional custom images |

Use currency-aware totals, explicit budget periods, and separate forecasts from realized spend. Never treat a wishlist estimate as an expense. CSV import previews mapping and duplicate detection before committing.

## 6. Dashboard, settings and search

| Table | Core fields | Relationships / invariants |
|---|---|---|
| dashboard_layouts | name, breakpoint_key, version, is_active | Preserve default and custom layouts |
| widget_instances | layout_id, type_id, config_json, config_version, grid_x/y/w/h, collapsed, sort_order | Positive size; bounds validated against layout rules; unknown types preserved gracefully |
| settings | key, value_json, version | Validated typed settings; no credentials |
| integration_accounts | provider, external_account_id, state, cursor?, last_sync_at? | Secrets in OS keychain, not SQLite |
| external_calendars | integration_account_id, external_calendar_id, title, sync_policy | Unique provider calendar identity |
| search_documents | entity_type, entity_id, title, body, visibility, updated_at | Unique typed key; FTS5 index; privacy filter before result/snippet |

FTS index can be external-content or managed within same write transactions; choose and document one approach. Rebuildable index, not source of truth. Private data indexing/visibility must follow explicit search preferences; prevent leakage into global previews. Prefix/text normalization tested. Use indexes for actual queries: task list/status/planned date/due date; events/time blocks start/end; resources saved/last opened; activity occurred_at/type; reviews week; finance date/category; board item board_id. Add performance indexes after measuring. Migration tests must assert FK checks and FTS consistency.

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
  SHOPPING_LIST ||--o{ SHOPPING_ITEM : contains
```

## 8. Transaction scenarios

1. Complete task: verify current state; update status/time; insert one activity event; update FTS; commit; invalidate task, project, dashboard, planner, timeline and review queries. Reopen is explicit and may emit separate event. Repeated completion doesn't duplicate.
2. Convert inbox: validate still eligible; create/link target; record conversion with unique operation ID; mark converted; commit. If network metadata fails, raw item/target remains. Retry returns same target or a clear conflict.
3. Schedule work: create/update time block, check interval, return overlap warnings, keep task deadline unchanged; update all schedule surfaces. Explicit override of conflict is allowed.
4. Finish learning session: persist end, notes, next step and linked resources; update topic resume info; record event once.
5. Delete board item: remove placement/incident connectors, retain canonical target. Archive entity separately; display missing/archived state as designed.
6. Confirm shopping expense: create transaction and link purchased item atomically; retry does not create duplicates.
7. Complete weekly reset: persist dated snapshot and priorities; optional journal link; record review event. Later mutations do not silently rewrite prior snapshot.

## 9. Migration sequencing

M0: schema metadata, settings, activity event foundation. M1: areas/lists/tasks, layouts, inbox/conversions, search. M2: planner, calendar, recurrence, notifications. M3: projects/milestones/boards/notes/attachments and links. M4: resources, learning, explore/recommendations. M5: journal, reviews, goals/habits, privacy/history. M6: finances, shopping, utility/weather. M7: integrations and hardening. Implement only fields/relations needed now, using additive migrations when future dependencies arrive. Test old-to-new migrations and backup/restore with synthetic fixtures.

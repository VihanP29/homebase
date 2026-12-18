# M4 execution plan: Learning, library, Explore and Free-Time Mode

Status: in progress (2026-12-17). Lead: integration owner. Baseline: the commit that adds this file.

Scope: ROADMAP M4; PROJECT_BRIEF §10 (Learning), §11 (Explore), §12 (Free-Time Mode), §13 (resurfacing), §14 (Library enrichment), §29 (recommendation engine), §24 (cross-module). Visual references: `docs/references/learning_workspace_mock_image.png`, `learning_topic_detail_mock_image.png`, `learning_topic_concept_mock_image.png`, `explore_workspace_mock_image.png`, `free_time_mode_mock_image.png`, `free_time_mode_detail_mock_image.png`, `forgotten_item_rediscovery_mock_image.png`, `library_resources_mock_image.png`.

## Shared contracts (lead-owned; agents do not edit)

| Contract | Files |
|---|---|
| Core rows (ADR-045):<br>- `learning_topics`: six states, understanding, next step, interest, estimated minutes, an optional knowledge board (`board_id`, a `space` root board), queue position, last session.<br>- `project_topics` and `topic_resources`.<br>- `explore_items`: 15 categories, optional link/resource/image, duration, cost level, location, interest, setting, medium, energy, `saved`/`experienced`, last viewed. No deadlines anywhere.<br>- `resource_collections` and `collection_resources`.<br>- `board_items` rebuilt with `learning_topic`, `explore_item` and `collection` reference kinds (connectors and containers preserved, upgrade-tested).<br>- Search arms for `learning_topic`, `explore_item`, `collection`. | `migrations/017_m4_core.sql` |
| `workspace::EntityType` gains `LearningTopic`, `ExploreItem`, `Collection` (existence checks, placement columns); `boards::placeable` searches them. Board cards for the new kinds are wired by the lead at integration. | `src-tauri/src/workspace.rs`, `src-tauri/src/boards/items.rs` |
| Routes `learning` (`#learning/<topicId>`), `explore` (`#explore/<itemId>`), `free-time`; Library keeps `#library/<resourceId>` and adds `#library/collection/<id>` (N). Sidebar keys, change scopes `learning`, `explore`, `recommendations` (N reuses `resources`), widget workspaces, palette routes. | `src/app/routes.ts`, `src/lib/native.ts`, `layout::NAVIGATION_KEYS`, `src/widgets/registry.ts`, `src/features/search/palette.ts` |
| Migration slots: 018 learning (K), 019 explore (L), 020 recommendations (M), 021 library (N). Each owner replaces its placeholder (adding only; it never alters 013–017) and adds its `validate_schema` hook in `db.rs` in the marked block. | `src-tauri/migrations/018–021`, `src-tauri/src/db.rs` |

Shared files where each owner edits only its marked block: `src-tauri/src/main.rs` (handler list and setup), `src-tauri/build.rs` and `capabilities/main.json` (append commands), `src-tauri/src/lib.rs` (one `pub mod` line), `src-tauri/src/db.rs` (one validate hook), `src/app/App.tsx` (one listener hook), `src/widgets/catalog.tsx` (register lines), `src-tauri/src/activity.rs` (new kinds, append only). Anything else outside the owner's files goes to the lead.

## Ownership

| Agent | Branch | Owns |
|---|---|---|
| K Learning | `m4/learning` | `migrations/018_learning.sql`: questions (open/answered), prerequisite and related topic links with prerequisite-cycle refusal, paths and ordered path topics, exercises, optional topic milestones, sessions (start, finish, notes, insights, questions remaining, next step, topics covered, resources used). One open session at a time. Finishing a session updates the topic's next step and last session in the same transaction.<br>`src-tauri/src/learning/` (topic CRUD, state changes, queue ordering, topic ↔ project and topic ↔ resource links on 017 tables, knowledge board creation through `workspace::insert_board` as a `space` root linked by `learning_topics.board_id`, sessions with resume from the previous stopping point, activity `learning.session_completed`), and an Inbox conversion function `learning::convert_inbox_item` for the lead to wire; `commands/learning.rs`.<br>`src/features/learning/*`: Learning page with Topic library, Queue, Continue learning and Paths views; topic detail with every §10 property; a session panel with start/finish/resume and a timer. No completion percentages or streaks unless the user opts in.<br>Home widgets `learning-queue` and `continue-learning`. |
| L Explore | `m4/explore` | `migrations/019_explore.sql`: tags, and conversion records to a task or project. Converting is always intentional and keeps the item.<br>`src-tauri/src/explore/`: CRUD; bookmark, experienced, revisit, archive and restore; last viewed; image through managed attachments; optional link to a Library resource (reuse `resources::create` for duplicate-safe links); intentional conversion to a task (`tasks::insert_detailed`) or a project (`projects::create`); an Inbox conversion function `explore::convert_inbox_item` for the lead to wire.<br>`commands/explore.rs`.<br>`src/features/explore/*`: Explore page with category tabs and cards per the mock, item detail with every §11 property, quick add, filters (category, duration, cost, setting, medium, interest). There are no due dates and no overdue or failure language.<br>Home widget `saved-places` (places, restaurants and travel). |
| M Recommendations | `m4/recommendations` | `migrations/020_recommendations.sql`: a feedback log (shown, started, saved for later, experienced, hidden, snoozed until, no longer relevant) keyed by `(entity_type, entity_id)` for every source; settings (enabled, resurfacing frequency, excluded categories, cooldown days); history reset that keeps hides unless the user also clears them.<br>`src-tauri/src/recommend/`:<br>- Candidate gathering with plain SQL on 017 core columns: Explore items, unread or in-progress video and article resources, learning topics in curious/queued/revisit-later, dormant Someday or On hold projects.<br>- Deterministic weighted scoring with a human-readable explanation per suggestion: fits time, energy, setting, medium, budget, interest, days since saved or seen, previous exposure.<br>- Filtering out hidden, snoozed, cooling-down and excluded items.<br>- A seeded "another suggestion" that never repeats within a session.<br>- Random and related discovery, and a public `recommend::weekly_review_candidates` for M5.<br>`commands/recommendations.rs`.<br>`src/features/freetime/*`: Free-Time page (context chooser with 5–15, 15–30, 30–60 and 60–120 minutes and an afternoon, plus energy, activity, setting, medium, budget and optional location; a suggestion card with Why, Start, Another, Save for later, Experienced, Snooze and Hide; change time). It never frames unused leisure as failure.<br>Settings card "Recommendations".<br>Home widget `rediscovery` (forgotten items with snooze, dismiss and archive). Dismissal must persist across restart and every surface. |
| N Library | `m4/library` | `migrations/021_library.sql`: annotations (notes on a resource, optional position label), resume position (text such as `12:30` or `page 42`) and estimated minutes on resources, note ↔ resource references.<br>`src-tauri/src/library/`: collections CRUD and ordering on 017 tables; annotations; resume; recently accessed; conservative duplicate hints (same normalized URL is already blocked; same title and host is a hint only); resource ↔ topic links through `topic_resources` (shared with K: N owns the Library-side controls, K the topic-side ones).<br>`commands/library.rs`.<br>`src/features/library/*`: extends the Library with collections (`#library/collection/<id>`), annotations, "Continue" for resources with a resume position, a topic link control, and a `CollectionPicker` for boards.<br>Home widget `recently-accessed`.<br>Do **not** edit Agent J's merged files under `src/features/resources/`; add components there only through a one-line mount listed for the lead. Metadata retrieval stays local (URL- and file-derived title and type): fetching pages needs a network dependency that is not approved; leave a documented hook. |

No agent edits another agent's files. Cross-agent needs go through public Rust functions or TS clients written against this plan and the 017 columns. The lead wires them at integration if the other branch is not merged yet.

## Rules

- Synthetic data only. Isolated temporary profiles in tests.
- Revision checks on every edit. Client-generated ids for creates. Transactions for related changes.
- Change events go out after commit through `emit_changed`.
- Every surface has empty, loading and error states. Follow DESIGN_SYSTEM tokens and the reference mocks.
- No new dependencies. No network access. No external AI.
- Do not edit merged M1–M3 feature files; ask the lead for any hook you need.

## Per-agent checks (run in the worktree before reporting)

```
npm run typecheck && npm run test -- --run && npm run build
cd src-tauri && cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features
```

## M4 acceptance gate (ROADMAP)

1. Save one video; link it to a project and a topic without duplicates.
2. Record a learning session and resume it.
3. A 30-minute free-time recommendation respects duration and dismissal across restart.
4. Explore imposes no obligation or deadline.

The lead writes `src-tauri/tests/m4_gate.rs` at integration and extends `docs/MANUAL_VERIFICATION.md` with M4 checks.

# M4 Agent K (Learning) status

Branch `m4/learning`, baseline 698e34e. Scope complete; awaiting lead review and integration.

## Done
- Migration 018 (adds only): `learning_items` (questions open/answered, exercises, optional milestones), `learning_prerequisites` (cycle refusal in Rust, self-link CHECK), `learning_related` (one row per pair), `learning_paths` + `learning_path_topics`, `learning_topic_notes`, `learning_sessions` (one open session by partial unique index; `resumed_from_id`, `starting_point`), `learning_session_topics`, `learning_session_resources`, `learning_settings` (opt-in progress), `learning_inbox_conversions`.
- `src-tauri/src/learning/` (mod, rules, read, topics, paths, sessions, inbox, tests) and `commands/learning.rs` (27 commands, `setup` kept). Registered in the marked blocks of main.rs, build.rs, capabilities/main.json; `pub mod learning` in lib.rs; db.rs hook for version >= 18; activity kinds `learning.session_completed`, `learning.topic_completed` (append-only).
- `src/features/learning/`: contracts (exact-shape runtime guards), client, query (`useLearningEvents`, `useProjectTopics`), rules, parts, `LearningPage` (Topic library with state filters, Queue with keyboard up/down reorder and queued-topic resources, Continue learning, Paths), `TopicView` (Overview with continue card, questions, exercises, milestones, about, resources, prerequisites/related/leads-to, session history, projects, preferences; Resources, Notes, Sessions, Knowledge board tabs), `SessionPanel` (start, resume, live timer, save, finish, discard, edit finished sessions), `PathsView`, `widgets.tsx`, `wiring.tsx`, `learning.css` (base tokens; DESIGN_SYSTEM learning tint).
- Home widgets `learning-queue` and `continue-learning` registered in `src/widgets/catalog.tsx`; `useLearningEvents()` mounted in the App.tsx M4 block.
- Routes used: `#learning`, `#learning/queue|continue|paths`, `#learning/<topicId>[/resources|notes|sessions|board]`.

## Test results (final run)
- `npm run typecheck`: clean. `npm run test -- --run`: 22 files, 193 tests pass (learning: 9 guard and rule tests, 6 render smoke tests). `npm run build`: ok.
- `cargo fmt --check`: clean. `cargo clippy --offline --all-features --all-targets -D warnings`: clean. `cargo test --offline --all-features`: 204 lib tests pass (20 learning) plus all integration suites.

## Wiring needed from the lead
1. Inbox conversion grid (`src/features/inbox/InboxInspector.tsx`): `<ConvertToTopicButton item={item} />` from `features/learning/wiring` (command `convert_inbox_to_topic` is registered). Rust in-transaction variant: `learning::convert_inbox_item_in`; where a capture went: `learning::topic_for_item(conn, item_id)` (006 `inbox_conversions` holds tasks and notes only, so the Inbox should treat state `converted` without `conversion` as "converted elsewhere").
2. Project page (e.g. `src/features/projects/OverviewTab.tsx` or PlanningTabs Resources tab): `<ProjectTopics projectId={project.id} archived={project.archivedAt !== null} />` from `features/learning/wiring`.
3. Board cards for `learning_topic` placements: title from the topic, link `href('learning', topicId)`; missing target when the FK is null.
4. Search palette: `learning_topic` results open `#learning/<id>`.
5. Portable export/backup: include the 018 tables if export lists tables explicitly.

## Proposed ADR (ADR-046, Learning)
- Status: proposed by Agent K.
- Decision: Questions, exercises and optional milestones share one `learning_items` table keyed by `kind`, since they have the same shape (text, details, done time) and no deadlines. Prerequisites are a directed table where cycles are refused in Rust (`rules::reaches`), and related topics are a symmetric table with one row per ordered pair. Queue membership is `learning_topics.queue_position` and is independent of state: setting `queued` joins the end of the queue, while completing or archiving a topic leaves it. Position changes never bump the revision; a reorder must name exactly the current queue or it is a conflict. Only one session is open at a time (partial unique index). Resume links the topic's latest finished session and copies its next step into `starting_point`, so history stays stable when an earlier session is edited. Finishing a session ends it, writes its fields, sets the topic's next step (with a revision bump, because the next step is an edited field), advances `last_session_at` for the topic and covered topics (without a revision bump) and records `learning.session_completed`, all in one transaction. A knowledge board is a `space` root board created through `workspace::insert_board`; it is archived and restored with its topic and renamed with it unless the user renamed it. Progress display is a single opt-in setting (`learning_settings.show_progress`, off by default) computed from milestones and exercises. There are no streaks.
- Alternatives considered: separate tables for questions, exercises and milestones (three copies of the same code paths); deriving the queue from state only (a topic in progress could not also be "up next"); storing progress (it would drift from the items).

## Remaining
- None in scope. Manual desktop verification of the session timer and the knowledge board link is still to do at integration.

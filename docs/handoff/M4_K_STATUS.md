# M4 Agent K (Learning) status

Branch `m4/learning`, baseline 698e34e. Stopped at the user's request (WIP).

## Done (backend complete, tested)
- Migration 018: `learning_items` (questions/exercises/milestones), `learning_prerequisites`, `learning_related`, `learning_paths`, `learning_path_topics`, `learning_topic_notes`, `learning_sessions` (one-open partial unique index), `learning_session_topics`, `learning_session_resources`, `learning_settings` (opt-in progress), `learning_inbox_conversions`.
- `src-tauri/src/learning/` (mod, rules, read, topics, paths, sessions, inbox, tests) and `commands/learning.rs` (27 commands, registered in main.rs, build.rs, capabilities/main.json).
- Activity kinds `learning.session_completed`, `learning.topic_completed`; db.rs validate hook for version >= 18; lib.rs `pub mod learning`.
- Public functions for the lead: `learning::convert_inbox_item[_in]`, `learning::topic_for_item`, `learning::project_topics`.

## In progress (frontend, uncommitted pieces now committed as WIP, not yet typechecked)
- Done: `src/features/learning/contracts.ts` (guards), `client.ts`, `query.ts` (incl. `useLearningEvents`, `useProjectTopics`), `rules.ts`, `learning.css`, `parts.tsx`, `SessionPanel.tsx`.
- Not written yet: `TopicView.tsx` (topic detail: overview cards, resources, notes, sessions, knowledge board tabs; a full draft existed but was not saved), new `LearningPage.tsx` (placeholder still in place: library/queue/continue/paths views, new-topic dialog), paths view, `widgets.tsx` (learning-queue, continue-learning), wiring components (project topic picker, Inbox "Topic" button).

## Remaining
- Write the files above; Vitest tests (`src/test/learning.test.ts` guards/rules, `learning-render.test.tsx` smoke); register widgets in `src/widgets/catalog.tsx`; mount `useLearningEvents()` in App.tsx marked block; run full checks; ADR note in DECISIONS (queue membership independent of state; progress opt-in global setting).

## Wiring needed from lead (once frontend lands)
- App.tsx M4 block: `useLearningEvents()` from `features/learning/query`.
- catalog.tsx: `register(learningQueueWidget)`, `register(continueLearningWidget)`.
- Inbox: call `convert_inbox_to_topic` (command exists) from an Inbox "Topic" action.
- Board cards for `learning_topic` kind and a project-page topic picker (`get_project_topics`, `link_learning_topic_project`).

## Last check results
- After backend commit eebec8d: `cargo fmt --check`, `cargo clippy --all-targets -D warnings` clean; `cargo test --offline --all-features`: 204 lib tests pass (20 learning) plus integration suites pass.
- Frontend: typecheck/test/build not run on the new TS files.

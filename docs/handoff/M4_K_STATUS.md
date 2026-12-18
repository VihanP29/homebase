# M4 Agent K (Learning) status

Branch `m4/learning`, baseline 698e34e.

## Done
- Migration 018 (`learning_items` questions/exercises/milestones, prerequisites, related, paths, path topics, topic notes, sessions with one-open index, session topics/resources, settings, Inbox conversions).
- `src-tauri/src/learning/` (mod, rules, read, topics, paths, sessions, inbox, tests) and `commands/learning.rs` (27 commands, registered in main.rs, build.rs, capabilities).
- Activity kinds `learning.session_completed`, `learning.topic_completed` (append-only).
- db.rs validate hook for version >= 18.

## In progress
- Frontend `src/features/learning/*`, Home widgets.

## Test results
- cargo test: 204 lib tests pass (20 learning).

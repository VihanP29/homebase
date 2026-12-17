# M3 Agent I (Boards) status

Branch `m3/boards`, baseline 4636e2c.

## Done
- Migration 015 (`pin_order`, `board_template_runs`, lookup indexes, container/connector same-board triggers); `db.rs` validate hook for version >= 15.
- `src-tauri/src/boards/` (mod, items, content, connectors, templates, tests): spaces and sub-boards via `workspace::insert_board`, rename, pin, reorder, reparent (cycle/depth/project-root checks, cards follow), archive/restore subtree, viewport, placements of every kind (reference via `workspace::require`, task/note cards create canonical entities, task gets `project_of_board`), content JSON validation, batched move/resize/z/membership with revision checks, removal (entity kept, members ungrouped), connectors, templates (blank, software project, architecture), Inbox placement and conversion into a task/note card, picker search, missing/archived target states, card counts.
- `commands/boards.rs` + handler list, build.rs, capabilities.

## In progress
- Frontend `src/features/boards/*`.

## Tests
- `cargo test --offline --lib boards`: 23 passed.

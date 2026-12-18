# M3 Agent I (Boards) status

Branch `m3/boards`, baseline 4636e2c. main is not merged in.

## Done
- **Migration 015**: `boards.pin_order`, `board_template_runs` (operation-id idempotency), lookup indexes for every reference column and connector endpoint, and triggers: a container must be a group or column on the same board, and both connector endpoints must be on the connector's board. `db.rs` validate hook for version >= 15 (`boards::validate_schema`).
- **`src-tauri/src/boards/`** (mod, items, content, connectors, templates, tests):
  - Boards: custom spaces and sub-boards through `workspace::insert_board`; a sub-board's card goes on its parent in the same transaction. Rename, pin and unpin with their own pin order, reorder spaces or pinned, reparent (refuses cycles via `would_cycle`, depth over 32, and moving project roots; the subtree takes the new root's kind; the board's card follows it or is removed when it becomes a space), archive and restore of the whole subtree (project roots refused), viewport save (view state: no revision change, no event).
  - Placements: reference cards for task, note, milestone, resource, attachment, board, project and inbox_item, checked with `workspace::require`. A task card created on a board is a canonical task with `project_id = workspace::project_of_board`; a note card creates a canonical note. Content cards (code, table, shape, label, column, group, decision_log) store typed JSON (unknown fields refused, bounded, canonical). Client ids, so an identical retry is a no-op and a different one is a conflict. Batched move, resize, z and membership in one transaction with a revision check per item: any conflict or invalid value rolls back the whole batch. Containers never nest. Removing a placement never deletes the entity; members of a removed container are ungrouped, and connectors go with their placement. Deleted targets show as `missing`, archived ones as `archived`. Sub-board cards carry a card count.
  - Completing a task from a card goes through `tasks::set_status` and emits `tasks` and `boards`.
  - Inbox: place a capture as a card, or convert it into a task or note card (in place, through `capture::convert::convert_in`; the capture is kept as provenance).
  - Templates: blank, software project (overview, To do/Doing/Done columns, decision log, a nested-boards group holding four sub-boards; the architecture sub-board gets the architecture template), and architecture (grouped, connected shapes). They create placements and boards only, never tasks.
  - Picker search (`placeable`) over active tasks, notes, milestones, resources, boards, projects and Inbox captures. Private notes and captures match by title only.
- **`commands/boards.rs`**: 20 commands, main window only. They emit `boards`, `tasks` and `capture` after commit. Registered in the `main.rs` handler block, `build.rs` and `capabilities/main.json`.
- **`src/features/boards/`**:
  - `contracts.ts` (runtime guards and content decoders), `client.ts`, `query.ts` (optimistic batched moves with rollback, task status shown on every cached board, `useBoardEvents` refreshing on boards, tasks, capture, projects and resources), `geometry.ts` (pure), `labels.ts`.
  - `BoardCanvas.tsx`: React Flow with pointer drag, resize, pan and zoom, a 16 px snap toggle, multi-select (Cmd/Ctrl-click, Shift-drag box), connectors (Connect mode or the list), and edge label and style editing. Gestures stay local and are committed as one batch when they end. Commits are serialized and re-based on confirmed revisions (`useCommitQueue`).
  - `cards.tsx`: custom DOM nodes for every kind, including a live task checkbox and a missing/archived state. `ExpandedCard.tsx`: expanded view with editors for every content kind, a caption for files and links, z-order, take out of container, and remove. Removing a content card asks for confirmation, because its content exists only on the board.
  - `ItemList.tsx`: list and keyboard alternative with move, resize, container, front, open and remove for every card, plus connector add, style and delete.
  - `BoardScreen.tsx`: breadcrumbs from `ancestors` (plus a project link), a toolbar (+ Add card, Pin, Rename, Move, Archive, Canvas/List, Snap, Connect, zoom − % + Fit), empty-board templates, selection actions (Group, Bring to front, Send to back, Open, Remove), and loading, error, not-found and archived read-only states.
  - `AddCard.tsx`: every kind. New task, note or sub-board, or "Place existing" through the fallback picker. Files are uploaded with capture's managed attachments.
  - `BoardsList.tsx` (`#boards`): pinned boards (reorder, unpin), custom spaces (create with a template, reorder, pin), project boards, and archived boards (restore). `BoardsPage.tsx` routes `#boards/<boardId>`.
  - `widgets.tsx`: Home widget `pinned-boards`.
  - `PerfCheck.tsx`: dev-only `#boards/perf`. The real canvas with 50 or 500 synthetic in-memory cards and a 10 s p95 frame sample.
- Shared marked blocks: `App.tsx` (`useBoardEvents()`), `widgets/catalog.tsx` (`register(pinnedBoardsWidget)`), `lib.rs` (`pub mod boards;`).

## Tests (all run in the worktree, 2026-12-17)
- `npm run typecheck`: clean. `npm run test -- --run`: 150 passed (15 files; `src/test/boards.test.tsx` adds 14). `npm run build`: ok (the warning about SettingsPage being both a dynamic and a static import was there before this work).
- `cargo fmt --check`: clean. `cargo clippy --offline --all-features --all-targets -- -D warnings`: clean.
- `cargo test --offline --all-features`: lib 153 passed (23 boards tests), foundation 10, the other suites (3, 1, 1) also pass, 0 failed.
- The 23 boards tests cover: placements of every kind, missing and archived targets, a task placed twice and completed once, retries, cycles, depth, project roots, batched moves with rollback, revision conflicts, idempotent creates, templates, Inbox placement and conversion, card counts, containers, connectors, archive/restore, picker, viewport, persistence across a reopen, and 500-item batches.

## Not yet verified
- No run in the Tauri webview yet: drag, resize, connect, keyboard arrow moves through React Flow, and the p95 frame sample at 500 cards (`#boards/perf`) still need a manual check. Arrow-key moves rely on React Flow emitting a `position` change with `dragging: false`, which is treated as the end of a gesture.

## Wiring needed from the lead
1. **ResourcePicker swap**: in `src/features/boards/AddCard.tsx`, the `kind === 'resource'` branch uses the fallback `<Picker entityType="resource">`. Replace it with J's `<ResourcePicker onPick={setTarget} />` (`src/features/resources/ResourcePicker.tsx`).
2. **Milestone completion**: milestone cards are read-only (they show status and link to the project). Optionally add a toggle that calls H's `set_milestone_status` and emits `projects`; boards already refresh on `projects`.
3. **ADR**: please record the board decisions as the next ADR (proposed ADR-042, cited in `boards/mod.rs`):
   - Coordinates are absolute (no React Flow `parentId`).
   - Containers (group, column) never nest, so membership cannot form a cycle.
   - The viewport is per-device view state with no revision.
   - Template runs are keyed by operation id.
   - Reparenting moves the board's card to the new parent.
   - Project root boards are moved and archived only through their project.
4. **Docs**: add M3 manual checks to `MANUAL_VERIFICATION.md` (drag a card, restart, confirm the coordinates; complete a task placed twice) and add the `m3_gate.rs` scenarios. The use cases are public in `homebase::boards`.
5. **Kanban stage**: columns are spatial containers only and do not change a task's Kanban stage.
6. **Error message map**: the `get_placeable` error field `entityType` (for attachments, which are uploaded rather than picked) may need an entry in the shared error message map, if it has one.

# M3 Agent J (Resources) status

Branch `m3/resources`, baseline `4636e2c`.

## Done
- `migrations/016_resources.sql`: resource content type, favorite, reading status, last opened, user-set broken-link time; `resource_tags`; `resource_inbox_conversions` (provenance for Inbox to resource, since 006's `inbox_conversions` allows only task/note).
- `src-tauri/src/resources/` (mod, inbox, tests): create from URL (normalized via `capture::url::parse`, duplicate returns existing) or managed file (same attachment or identical sha256 returns existing), idempotent client ids, edit with revision checks (URL change refuses another resource's URL with `conflict` on `url`), flags, archive/restore, record opened, link/unlink projects, list by project, library overview, Inbox conversion.
- `commands/resources.rs` with 10 commands, registered in main.rs, build.rs, capabilities.
- TS contracts, client, logic, query hooks.

## In progress
- UI: Library page, detail, ResourcePicker, project linker, Inbox conversion button.

## Remaining
- Vitest tests, docs (ADR, DATA_MODEL notes), full checks.

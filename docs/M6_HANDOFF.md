# M6 handoff: everyday life and utility widgets

**2026-12-20 · Integrated on main at `004079c`, partial pending user approval.** All four branch merges were pushed. The automated gate and targeted desktop checks passed. The current verification record is in [PROGRESS](PROGRESS.md). Continue only with outstanding [6.x verification](MANUAL_VERIFICATION.md) or M6 corrections. Keep ROADMAP boxes open until approved.

## Historical checkpoint and resume instructions

The instructions below describe the original pause. The branch work, merges and lead wiring are already integrated.

**Paused 2026-12-19 for a usage limit.** All work is committed and pushed. Nothing is uncommitted anywhere, and **no M6 branch is merged into `main` yet**.

Read first: `AGENTS.md`, then [M6_PLAN](M6_PLAN.md) (the contract: ownership, privacy rules, gate), [DECISIONS](DECISIONS.md) ADR-055, `src-tauri/migrations/027_m6_core.sql`, `src-tauri/src/money.rs` and `src/lib/money.ts`.

## Where everything is

| What | Ref | State |
|---|---|---|
| `main` | the commit that adds this file | M6 groundwork (`8a8d8e5`): core migration 027, money helpers, `ureq` (Open-Meteo weather, opt-in, **user-approved**), routes `finances`/`shopping`, scopes, command stubs, migration slots 028–031, placeholder pages. 313 Vitest + 325 Rust tests pass. |
| `m6/finance` (S) | `2499c67` | **Back end only, not wired, never compiled.** Migration 028 and `src-tauri/src/finance/{mod,bills,read,write}.rs` (≈1,970 lines). `lib.rs` has no `pub mod finance;` yet, so this code has **never been compiled**. No commands, no UI, no tests, no fixture. |
| `m6/shopping` (T) | `c1443bb` | **Back end wired.** Migration 029, `src-tauri/src/shopping/{mod,write,inbox,rediscover}.rs`, `commands/shopping.rs`, plus registration in `main.rs`, `build.rs`, `capabilities/main.json`, `lib.rs`, `db.rs` and `activity.rs` (`shopping.purchased`). The library compiles. `shopping/tests.rs` is an empty stub. No UI, no fixture. |
| `m6/weather` (U) | `6303b91` | **Domain and tests; no commands or UI.** Migration 030, `src-tauri/src/weather/{mod,provider,open_meteo,tests}.rs`, `contracts/fixtures/weather.json`, `lib.rs` and the `db.rs` hook. The library compiles; the tests have not been run. Still to do: `commands/weather.rs` (including the 30-minute refresh thread in `setup`), registration, UI widget and Settings card. |
| `m6/utilities` (V) | `0773a5f` | **Domain only.** Migration 031, `src-tauri/src/utilities/{mod,countdowns,links,photos}.rs`, `contracts/fixtures/utilities.json`, `lib.rs` and the `db.rs` hook. The library compiles. `utilities/tests.rs` is an empty stub. No commands, no widgets, no tests. |

The last four commits on the branches (`2499c67`, `6303b91`, `0773a5f`, and the uncommitted files in finance) are **lead checkpoints of unreviewed agent work**. Review them before trusting them. None of the agents wrote a `docs/handoff/M6_*_STATUS.md`, so this file is the only status record.

Note: `cargo build` of the desktop binary fails in a fresh worktree with "proc macro panicked … generate_context!" until `npm run build` has created `dist/`. That's expected; run `npm run build` first.

## How to resume each branch

Work in a worktree per branch, starting from that branch, not from `main`:

```
git fetch origin
git worktree add .claude/worktrees/m6-<name> m6/<name>     # or reuse the existing one
ln -s "$PWD/node_modules" .claude/worktrees/m6-<name>/node_modules
cd .claude/worktrees/m6-<name> && npm run build            # creates dist/ for the Tauri build
```

For each branch, finish its row in M6_PLAN, then run the per-agent checks:

```
npm run typecheck && npm run test -- --run && npm run build
cd src-tauri && cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features
```

### S Finance (`m6/finance`): most work left
1. Add `pub mod finance;` to `src-tauri/src/lib.rs`, then fix the compile errors. This code has never been compiled.
2. Add the `if expected_version >= 28 { crate::finance::validate_schema(connection)?; }` hook in the M6 block of `db.rs`, after the 27 hook and in version order.
3. Write `commands/finance.rs` and register it in the `main.rs` block "// M6 Agent S (finance)", in `build.rs` and in `capabilities/main.json` (`allow-<cmd>`).
4. Add the activity kind `finance.savings_reached` (no text, no amounts).
5. Rust tests, as listed in M6_PLAN:
   - exact totals in minor units, including JPY;
   - paying a bill twice gives one transaction;
   - CSV dedup and preview;
   - export quoting;
   - no amounts in activity or search;
   - backup and restore.
6. `contracts/fixtures/finance.json`.
7. UI in `src/features/finance/*`:
   - the Finances page, replacing the placeholder;
   - CSV import and export dialogs;
   - six Home widgets with hide-amounts;
   - a `FinanceSettings` card.
8. Vitest tests.

### T Shopping (`m6/shopping`)
1. Write the Rust tests in `shopping/tests.rs`:
   - CRUD and field errors;
   - **purchase → confirm expense once, even on a retry with a new id**;
   - no expense created automatically;
   - idempotent Inbox conversion;
   - wishlist rediscovery;
   - no amounts in activity;
   - backup and restore.
2. `contracts/fixtures/shopping.json`.
3. UI in `src/features/shopping/*`:
   - the Shopping page per the mock, replacing the placeholder;
   - the purchase dialog with an optional "Record expense" confirmation;
   - a `ConvertToShoppingButton` for the Inbox;
   - the `shopping-list` widget.
4. Vitest tests, and an App.tsx listener in the M6 block.

### U Weather (`m6/weather`)
1. Run `cargo test --offline --all-features --lib weather::` and fix any failures. The tests must use the fake provider and never touch the network.
2. Write `commands/weather.rs`:
   - get and update settings, revision-checked;
   - search places, refresh now, get the forecast with its freshness;
   - `setup` starts a refresh thread every 30 minutes, only while weather is enabled.

   Never hold a database transaction across a network call. Register the commands in `main.rs`, `build.rs` and `capabilities`.
3. UI in `src/features/weather/*`:
   - the widget, with an "Updated" time, a stale marker, and offline, error, disabled and not-configured states;
   - the attribution "Weather data by Open-Meteo.com";
   - a `WeatherSettings` card. Weather is off by default, and the card explains that it sends only the typed location.
4. Vitest tests.

### V Utilities (`m6/utilities`)
1. Rust tests in `utilities/tests.rs`:
   - CRUD and field errors;
   - URL validation (http and https only);
   - birthdays, including Feb 29, and time zones;
   - photo attachments use RESTRICT;
   - backup and restore.
2. Write `commands/utilities.rs` and register it.
3. Widgets in `src/features/utilities/*`:
   - `world-clocks`, `countdowns`, `birthdays`, `photos`, `quick-links`;
   - `note`, which shows one existing note by id and respects private notes;
   - `custom-list`, a filtered task list;
   - `board-shortcuts`.

   Each needs a settings form, a config schema and version, and empty, loading and error states. Add a small management UI for countdowns, photos and links.
4. Vitest config, logic and render tests.

## Merge and integration (lead, after the four branches pass)

- Merge each branch with `git merge --no-ff m6/<name>`. Conflicts appear only in marked blocks. Keep both sides, and keep the `db.rs` checks in version order 27, 28, 29, 30, 31. `capabilities/main.json` must stay valid JSON.
- Lead wiring:
  - Mount `FinanceSettings` and `WeatherSettings` in `src/features/settings/SettingsPage.tsx`.
  - Mount `ConvertToShoppingButton` in the Inbox inspector.
  - In `src-tauri/src/capture/attachments.rs` `cleanup_orphans`, add `AND NOT EXISTS (SELECT 1 FROM utility_photos p WHERE p.attachment_id = a.id)`. Check the column name in 031.
  - Add timeline `KINDS` rows (and `RESOLVERS` in `timeline/query.rs`) for `finance.savings_reached` and `shopping.purchased`.
  - Weekly Reset (`src-tauri/src/reviews/`): replace the "arrives in M6" finance and shopping sections with budget, spending, upcoming bills and needed shopping items, read from the 027 core tables.
- Write `src-tauri/tests/m6_gate.rs` (pattern: `tests/m5_gate.rs`):
  - a budget plus expenses gives exact totals;
  - a shopping item purchased, its expense confirmed and the confirmation retried gives exactly one expense;
  - offline cached weather is marked stale, using the fake provider;
  - widget config round trips.
- Docs:
  - ADRs 056 and later from each slice;
  - DATA_MODEL "As built in M6";
  - MANUAL_VERIFICATION M6 checks (6.x);
  - PROGRESS and ROADMAP: M6 stays partial until the user approves.

  Then stop at the M6 boundary.

## Rules that still apply

- Synthetic data only.
- Never delete `.homebase-dev` or `~/Library/Application Support/app.homebase.verify*`.
- No new dependencies; only weather uses the network, and only while enabled.
- Testers must not approve macOS permission prompts.
- ROADMAP boxes are ticked only after the user approves.
- Checkpoint (commit and push) after each merge and whenever usage runs low.

## Open follow-ups from earlier milestones

- M5:
  - desktop checks 5.1–5.31 not yet run;
  - rediscovery does not offer journal entries (the consent flag is stored).
- M4: retest 4.5, 4.14 and 4.15.
- M3: the retest section, and dragging a board card with a physical mouse.
- M2: checks 2.17, 1.14, 2.21 and 1.2.

# M6 execution plan: Everyday life and utility widgets

Status as of 2026-12-20 · Accepted by user with desktop verification follow-ups. See [PROGRESS](PROGRESS.md) for evidence. Lead: integration owner. Baseline: the commit that adds this file.

Scope: ROADMAP M6 and PROJECT_BRIEF §19 (Finances), §20 (Shopping and wishlists), §21 (Weather and contextual widgets), and the widget list in §5 ("Personal life" and "Customization"). Visual references: `docs/references/finances_workspace_mock_image.png`, `shopping_workspace_mock_image.png`, `home_dashboard_mock_image.png`, `dashboard_customization_mock_image.png`.

## Decisions already made

- **Money (ADR-055):** amounts are integers in the currency's minor unit, never floats. Use `homebase::money` in Rust and `src/lib/money.ts` in the UI. Each amount carries its currency, and totals are only summed within one currency.
- **Weather (user-approved 2026-12-19):** Open-Meteo, **off until the user turns it on** in Settings. The user types the location (a place search via Open-Meteo geocoding, or latitude and longitude). The Rust client is `ureq` 3 with the system TLS stack; it is already in `Cargo.toml`, and no other networking dependency may be added. Show the attribution "Weather data by Open-Meteo.com" (CC BY 4.0). Free tier: non-commercial use only.
- **No live bank connections.** Finance is manual entry and CSV only.

## Shared contracts (lead-owned; agents do not edit)

| Contract | Files |
|---|---|
| Core rows (ADR-055):<br>- `finance_settings` (one row): default currency, `hide_amounts_on_home`, revision.<br>- `finance_categories`: expense or income, name unique per kind.<br>- `transactions`: expense or income, `amount_minor > 0`, currency, local date, category, description, notes, source (manual, csv, shopping, bill) with `source_id`, `import_fingerprint`. **One transaction per shopping item.**<br>- `budgets`: per month (`YYYY-MM`), whole month or one category, one per month, category and currency.<br>- `bills`: bill or subscription, amount, cadence (weekly, monthly, quarterly, yearly), next due date, active.<br>- `shopping_items`: seven collections (groceries, household, clothing, technology, gifts, wishlist, future), quantity and unit, estimated price and currency, URL, category, priority 1–3, store, status (needed, purchased, skipped), purchased date, and an `expense_transaction_id` set **only after the user confirms**.<br>- Search: transactions by description only (title-only, never amounts), bills by name and notes, shopping items by name, store, category and notes. | `migrations/027_m6_core.sql`, `workspace::validate_m6_schema` |
| `homebase::money`: `currency`, `exponent`, `parse`, `to_decimal`, and `insert_transaction`, which is idempotent by id and, for shopping, by item. Shopping (T) creates its confirmed expense **only** through `insert_transaction`; finance (S) uses it for every create. | `src-tauri/src/money.rs`, `src/lib/money.ts` |
| Routes `finances` (`#finances/<tab>`, `#finances/transaction/<id>`, `#finances/bill/<id>`) and `shopping` (`#shopping/<collection>`, `#shopping/item/<id>`). Change scopes `finance`, `shopping`, `weather` and `utilities`; widget workspaces; palette routes for `transaction`, `bill` and `shopping_item`. | `src/app/routes.ts`, `src/lib/native.ts`, `layout::NAVIGATION_KEYS`, `src/widgets/registry.ts`, `src/features/search/palette.ts` |
| Migration slots: 028 finance (S), 029 shopping (T), 030 weather (U), 031 utilities (V). Each owner replaces its placeholder, adding only (it never alters 001–027), and adds its `validate_schema` hook in `db.rs` in the marked block, in version order. | `src-tauri/migrations/028–031`, `src-tauri/src/db.rs` |

Shared files where each owner edits only its marked block:
- `src-tauri/src/main.rs` (handler list and setup);
- `src-tauri/build.rs` and `capabilities/main.json` (append commands);
- `src-tauri/src/lib.rs` (one `pub mod` line);
- `src-tauri/src/db.rs` (one validate hook);
- `src/app/App.tsx` (one listener hook);
- `src/widgets/catalog.tsx` (register lines);
- `src-tauri/src/activity.rs` (new kinds, append only).

Anything else outside the owner's files goes to the lead. That includes the Weekly Reset finance and shopping sections, timeline titles for new kinds, Inbox routing buttons, Settings cards and attachment cleanup.

## Privacy rules (all agents)

- Amounts never appear in global search, activity metadata, the timeline or notifications. Activity events carry no text and no amounts.
- Home widgets that show money respect `hide_amounts_on_home` ("•••", with a reveal control on the widget).
- Exports (CSV) need an explicit confirmation step in the UI.
- Weather sends only the coordinates or the place name the user typed, and only while weather is on. Never send anything else, and no identifiers.

## Ownership

| Agent | Branch | Owns |
|---|---|---|
| S Finance | `m6/finance` | `migrations/028_finance.sql`: savings goals (target and saved amounts, currency, target date, contributions history), purchase plans (planned purchases with an estimated cost and a target month, optionally linked to a shopping item by plain id), bill payments (a bill, the due date paid, a transaction; unique per bill and due date), CSV import batches.<br>`src-tauri/src/finance/`:<br>- CRUD with revision checks and client ids for categories (default set seeded on first use), transactions, budgets, bills and subscriptions, savings goals and contributions, and purchase plans.<br>- "Mark bill paid": creates a transaction through `money::insert_transaction` with source `bill`, then rolls `next_due_date` forward by cadence. Retries are safe.<br>- Weekly and monthly summaries: spending by category, income, net and budget remaining, per currency.<br>- Upcoming bills; a subscription overview with the monthly equivalent.<br>- **CSV import:** parse the user's file text, a column-mapping preview, dedup by `import_fingerprint` (date, amount, description) against earlier rows and within the file, then a confirmed import. **CSV export** of a date range.<br>- Settings: default currency and hide amounts.<br>- Activity: `finance.savings_reached` (no text, no amounts).<br>`commands/finance.rs`.<br>`src/features/finance/*`: Finances page per the mock (overview, transactions, budgets, bills and subscriptions, savings, purchase planning, CSV import and export dialogs).<br>Home widgets `spending-month`, `budget-remaining`, `upcoming-bills`, `savings-progress`, `category-breakdown` and `subscriptions`, all respecting the hide-amounts setting.<br>A `FinanceSettings` card for the lead to mount. |
| T Shopping | `m6/shopping` | `migrations/029_shopping.sql`: shopping tags or links as needed, Inbox conversions to shopping items (`shopping_inbox_conversions`, like `resource_inbox_conversions`), wishlist rediscovery state (`last_surfaced_at`, snoozed until).<br>`src-tauri/src/shopping/`:<br>- CRUD on `shopping_items` with revision checks and client ids; move between collections; reorder; archive.<br>- Mark purchased or needed again, with a purchased date and optional actual price.<br>- **Confirmed expense conversion** (`confirm_shopping_expense`) through `money::insert_transaction` with source `shopping`, setting `expense_transaction_id`. It never runs automatically, and a retry never creates a second expense.<br>- Purchase history.<br>- Wishlist rediscovery: older wishlist and future items to resurface, with snooze and dismiss.<br>- Inbox → shopping item conversion: a public function plus a button component for the lead to mount in the Inbox.<br>- Activity: `shopping.purchased` (no text, no amounts).<br>`commands/shopping.rs`.<br>`src/features/shopping/*`: Shopping page per the mock (collection tabs, a list with quantity, price, store and link, quick add, a purchased section and history, and a purchase dialog with an optional "Record expense" confirmation).<br>Home widget `shopping-list` (check off items). |
| U Weather | `m6/weather` | `migrations/030_weather.sql`: weather settings (enabled **default off**, place name, latitude and longitude, units metric or imperial, revision) and a forecast cache (fetched at, JSON payload of current, hourly-today and 7-day daily data, the provider's source attribution, last error).<br>`src-tauri/src/weather/`:<br>- A provider trait with an Open-Meteo implementation using `ureq`:<br>  - https only, and only to `api.open-meteo.com` and `geocoding-api.open-meteo.com`;<br>  - a 10 s timeout and a 1 MB response cap;<br>  - no redirects to other hosts.<br>- Place search (geocoding).<br>- Refresh on demand and in the background every 30 minutes while enabled. Nothing happens while disabled, and turning weather off stops pending refreshes.<br>- Read the cached forecast with a freshness state (fresh under 1 h, stale, or never fetched) and the last error, shown without losing the cache.<br>- **Tests use a fake provider and fixture JSON. No test touches the network.**<br>`commands/weather.rs`.<br>`src/features/weather/*`: the weather widget (current conditions, today, the week, "Updated <time>", a stale marker, offline and error states, attribution) and a `WeatherSettings` card (turn on, location search, units) for the lead to mount. |
| V Utilities | `m6/utilities` | `migrations/031_utilities.sql`: countdowns (title, date and optional time, time zone, kind event, birthday or travel, yearly repeat for birthdays, notes), utility photos (managed `attachments` with RESTRICT, caption, order) and quick links (title, http(s) URL, order).<br>`src-tauri/src/utilities/` with CRUD and revision checks.<br>`commands/utilities.rs`.<br>`src/features/utilities/*` widgets:<br>- `world-clocks`: IANA zones in the widget config, rendered with `Intl`.<br>- `countdowns`: events and travel.<br>- `birthdays`: upcoming, next 60 days.<br>- `photos`: rotating or grid.<br>- `quick-links`: opened externally through the existing opener.<br>- `note`: shows one existing note by id, edit in place through the notes module's public commands, private notes respected.<br>- `custom-list`: a filtered task list by area, list, tag, due window and priority, reading existing task commands.<br>- `board-shortcuts`: chosen boards, opening `#boards/<id>`.<br>Each has a settings form, empty, loading and error states, and configuration and layout tests. Also a small management surface in the widget settings for countdowns, photos and links. |

No agent edits another agent's files. Cross-agent needs go through the 027 core rows with plain SQL, through `homebase::money`, or through public functions listed for the lead to wire.

## Rules

- Synthetic data only, and isolated temporary profiles in tests.
- Revision checks on every edit, client-generated ids for creates, and transactions for related changes.
- Change events go out after commit through `emit_changed`.
- Every surface has empty, loading and error states. Follow the DESIGN_SYSTEM tokens and the reference mocks.
- Refused fields report their `field`.
- **No new dependencies.** Only U uses the network, only through `ureq`, and only while weather is on. No external AI.
- Do not edit merged M1–M5 feature files; ask the lead for any hook you need.

## Per-agent checks (run in the worktree before reporting)

```
npm run typecheck && npm run test -- --run && npm run build
cd src-tauri && cargo fmt --check && cargo clippy --offline --all-features --all-targets -- -D warnings && cargo test --offline --all-features
```

## M6 acceptance gate (ROADMAP)

- Add a budget and expenses, and the totals are correct, including in integer minor units.
- Mark a shopping item purchased, confirm one expense, and repeat the confirmation: still exactly one expense.
- Offline, the cached weather shows and is marked stale.
- All core daily-life widgets are usable.

The lead writes `tests/m6_gate.rs`, wires the Weekly Reset finance and shopping sections, the timeline titles, the Inbox → shopping button, the Settings cards and search, and updates the docs.

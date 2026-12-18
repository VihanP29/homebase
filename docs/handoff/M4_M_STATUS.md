# M4 Agent M (Recommendations) status

Branch `m4/recommendations`, baseline 698e34e. Stopped on request (WIP).

## Done
- `migrations/020_recommendations.sql`: settings row (enabled, frequency rarely/sometimes/often, cooldown days), excluded categories, feedback log (shown, started, saved_for_later, experienced, hidden, snoozed+until, no_longer_relevant) keyed by (entity_type, entity_id), client ids for idempotency.
- `src-tauri/src/recommend/` (mod, candidates, score, feedback, tests): plain-SQL candidates on 013–017 columns (saved Explore items; unread/in-progress video+article resources, deduped against Explore links; curious/queued/revisit_later topics; someday/on_hold projects); deterministic integer scoring, FNV seeded tie-breaks, reasons + `why`; hide/snooze/cooldown/exclusion filters on every surface; stateless session skip list; surprise mode; related discovery; rediscovery by frequency; `recommend::weekly_review_candidates`; settings with revision check; history reset keeping dismissals unless asked; undo; hidden list; restore.
- 24 Rust tests in `recommend::tests`, all passing (last run).
- `commands/recommendations.rs` (10 commands, `setup` kept), registered in main.rs block, build.rs and capabilities/main.json (appended after boards). `cargo build --all-features` succeeded.
- `db.rs` validate hook (`>= 20`), `lib.rs` `pub mod recommend;`.
- Frontend `src/features/freetime/*`: contracts+guards, client, query (+ `useRecommendationEvents`), rules, actions (feedback, undo, snooze/more menus, archive via Library/Projects clients), ContextChooser, SuggestionCard, FreeTimePage (`#free-time`, `#free-time/rediscover`), RediscoverView, Disabled, RecommendationSettings card, rediscovery widget, freetime.css.
- App.tsx listener hook and widgets/catalog.tsx register line added.
- Vitest: `src/test/freetime.test.ts`, `freetime-render.test.tsx`, `freetime-fixtures.ts`. Full suite last run: 22 files, 192 tests passed.

## In progress / known issue
- `npm run typecheck` fails in `src/test/freetime-render.test.tsx` only: `seedQuery` needs typing. Fix: import `SuggestQuery, TimeWindow` and declare
  `const seedQuery = (window: TimeWindow = 'short'): SuggestQuery => ({ context: { window }, seed: 99, skipped: [], mode: 'best' })`.

## Remaining
- Apply the fix above; run `npm run build`, `cargo fmt --check`, `cargo clippy ... -D warnings`, full `cargo test` (not yet run after frontend work).
- ADR for recommendation feedback semantics (cooldown on shown/saved_for_later, started not a decline, reset keeps dismissals) for the lead to add to DECISIONS.md.

## Wiring needed from the lead
- SettingsPage: `import RecommendationSettings from '../freetime/RecommendationSettings'` and mount `<RecommendationSettings />` (e.g. after `<NotificationSettings />`).
- "Experienced" and archive for Explore items and learning topics only write the recommendation log; when K/L merge, call their experienced/archive functions (Explore experienced via L; archive menu items gated by `canArchive` in `rules.ts`).
- M5 Weekly Reset: use `recommend::weekly_review_candidates(conn, now)`.
- Resolve append conflicts in build.rs / capabilities/main.json (M block appended after boards).

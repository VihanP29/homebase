# Homebase M7 acceptance

This ledger separates automated coverage, observed desktop behavior, and release prerequisites. The [product brief](PROJECT_BRIEF.md) defines the requirements.

| Brief sections | Evidence and acceptance focus |
|---|---|
| 1–4 · Product, design, navigation and Home | The local-first shell runs without a service. Layout tests exercise keyboard movement, resize, configuration versions and registered defaults. The M6 desktop run preserved Home widgets across restart. |
| 5–7 · Tasks, daily planning and capture | M1, M2 and M7 gates cover canonical tasks, idempotent Inbox conversion, saved planning placements, completion and history. Native shortcut and inter-app capture have separate desktop checks. |
| 8–9 · Projects and nesting | M3 gate covers nested boards, shared card state, attachment and resource references, restart and restore. Native drag and large-board responsiveness are separate checks. |
| 10–14 · Learning, Explore, Free Time, rediscovery and Library | M4 gate covers learning links, deduplication and recommendations. Domain tests cover duration, preferences, exclusions, snooze and history. M7 adds explicitly selected journal entries with date-only labels. Shopping resurfaces wishlist and future items in its own workspace. |
| 15–18 · Calendar, Journal, Weekly Reset and Timeline | M2, M5 and M7 gates cover recurrence and planning, private journal data, frozen weekly snapshots and timeline events. External calendar policy and native reminders are separate checks. |
| 19–22 · Finances, shopping, weather, utilities, goals and habits | M5 and M6 gates cover history, exact money, purchase confirmation, stale cached weather and widget persistence. Weather tests use synthetic fixtures. |
| 23–24 · Search, palette and relationships | Search tests exercise projection repair, privacy rules and result routes. Domain gates cover conversion provenance, canonical shared records and attachment links. M7 export only includes relationships whose endpoints are selected. |
| 25–28 · Stack, architecture, data and activity | Rust commands, Tauri capabilities, SQLite schemas and revisioned transactions back the application. Versioned migrations, activity settings and kind filters are verified by the native suite. |
| 29–30 · Recommendations, reliability and privacy | Deterministic recommendations work offline. M7 AI is an optional, session-scoped tagging aid. Recovery tests cover damaged manifests, interrupted replacement and migration. Sensitive exports require explicit approval. |
| 31–33 · Testing, roadmap and product acceptance | Run all milestone gates, the complete offline Rust and frontend tests, and the desktop matrix. |
| 34–35 · Non-goals and lifecycle | The offline M7 gate follows capture, organize, plan, act and reflect through restart and restore. M4 and M6 exercise explore and rediscover. Local use has no mandatory account, telemetry, paid integration or hosted model. |

## Verification

Run the frontend production build before native checks. Use temporary profiles and synthetic records.

    npm run typecheck
    npm run test -- --run
    npm run build
    cd src-tauri
    cargo fmt --check
    cargo clippy --offline --all-features --all-targets -- -D warnings
    cargo test --offline --all-features

Use a uniquely identified Verify bundle for desktop work. Verify its signature with codesign. Confirm a bundle can be removed or replaced independently of its Application Support profile. Preserve the profile during verification. See [the desktop checklist](MANUAL_VERIFICATION.md).

## Distribution and live integration evidence

A locally ad hoc signed bundle supports desktop testing. Public macOS distribution also requires a Developer ID identity and Apple notarization credentials. Record when those are available and when the distributable build passes validation. Mac Share installation, browser external-protocol handoff, native notification banners and global shortcut access have their own OS or browser presentation checks.

## Initial benchmark

On Apple Silicon macOS, the native gate ran 30 searches at a 30-result limit over 10,000 synthetic tasks. The debug-build median was 51.0 ms and p95 was 93.7 ms. These measurements cover SQLite and result construction, with no WebView or IPC round trip. Reproduce with the ignored `search_latency_on_ten_thousand_tasks` case in `tests/m7_gate.rs`.

    cd src-tauri
    cargo test --offline --all-features --test m7_gate search_latency -- --ignored --nocapture

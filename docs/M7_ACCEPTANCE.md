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

## Combined run · 2026-12-22

- Passed TypeScript, production build, rustfmt, strict offline Clippy, 396 Vitest tests and 380 Rust tests. The ignored 10,000-task measurement passed separately. All 42 widget defaults rendered with their configuration views. All 342 registered commands have matching build entries and main-window permissions. The Chrome sender passed three standalone checks. The offline M7 gate passed on a fresh synthetic profile, and populated M6 backups migrated and restored with feedback preserved.
- The final frontend preloads 11 JavaScript and 2 CSS assets. Their combined gzip size was 230,930 bytes, compared with 249,112 bytes at the M7 starting checkpoint. These figures measure first-load asset size. The desktop worktree's 500-card seed, move and readback test passed in 0.65 seconds, including setup. Continuous native drag frame timing is still open.
- The isolated ad hoc signed bundle and its embedded Share extension passed strict signature verification. PlugInKit listed the installed Share provider. A separate copy of the app opened the same Verify profile with its original captures and dark preference. The duplicate-instance lock refused simultaneous access. After the competing instance quit, Retry reopened the data.
- On the packaged app, a cold synthetic browser launch URL opened an unsaved review. Save created one Inbox capture. A warm Share-style launch reopened the review, and Discard added no capture. Explicit clipboard paste and a separately selected 30-byte file both saved to Inbox.
- Menu bar preference began off. After enabling it, closing left the process running and the warm launch URL reopened the app. After disabling it, ordinary close quit. Tray menu item selection itself remains an OS presentation check.
- A read-only calendar source applied one event, marked the Agenda entry read-only, and refreshed the same UID with one update and no duplicate. Disabling retained the snapshot. Malformed refresh and last-good recovery are covered in native tests.
- Keyboard-opened command palette, Escape, skip-to-workspace focus and lazy route heading focus were observed in the macOS accessibility tree. Dark mode remained readable at about 762 × 561 points and Settings stayed reachable with either sidebar state. This is an accessibility-tree smoke test. VoiceOver narration and the full interaction matrix remain open.
- The Library showed repository, issues and pull request actions for a synthetic GitHub link. The native tag assistant produced on-device suggestions after enabling it. Choosing a suggestion populated the tag draft, and Add saved the tag. Disabling and restart reset consent. Native tests cover provider failure. Journal rediscovery and privacy are covered by regression tests.

## Remaining release gates

| Gate | State |
|---|---|
| Public Developer ID signing and notarization | Blocked in this environment. Keychain reports zero valid signing identities and notarization credentials were absent. The ad hoc signed build is available for local verification. |
| Browser popup to app and Share-sheet provider click-through | The sender checks, registered extension, OS launch URL and review flow passed. Full sender presentation still needs an isolated browser with the extension loaded and the Share provider enabled by the OS user. |
| Device-specific interaction checks | Physical global shortcut, OS notification banner, inter-app drag-and-drop, menu bar item selection, continuous board frame timing and VoiceOver narration remain open. No system permissions were approved in verification. |
| External calendar coverage | File-based read-only snapshot refresh is implemented. Live feed polling, OAuth and upstream writes are outside this release scope. |

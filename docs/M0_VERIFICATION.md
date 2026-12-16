# M0 implementation and verification

**Status · Partial · 2026-12-15**

Both lockfiles are present. Frontend and Rust checks, the native release build, standard Tauri bundle and desktop smoke checks passed. Physical offline use and the remaining manual acceptance are open. [Approved plan](M0_PLAN.md)

## Local setup

Verified on Apple Silicon with Rust and Cargo 1.100.1, rustfmt 1.11.0, Clippy 0.1.100, Node 26.13.1 and npm 12.2.3. The active Command Line Tools provide SDK 26.5. Xcode 27.2 is installed at `/Applications/Xcode.app`. The npm lock pins the install, including the Tauri CLI 2.13.1 and API 2.13.0.

The dependency cache was populated in regular Terminal. Use the existing lockfiles for subsequent installs and builds. The following commands run from the repository root.

```sh
npm ci
cargo fetch --manifest-path src-tauri/Cargo.toml --locked
npm run tauri -- info
npm run typecheck
npm run test -- --run
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --all-features
npm run tauri -- dev
```

If Tauri needs the full developer directory, prefix the Tauri command with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`. If the CLI cannot watch Cargo.toml or Vite cannot bind port 1420 inside an automation session, run the Tauri commands in regular Terminal.

For an exact-width gallery run, close the current dev window before running the command below. Set `width` to 1024 or 1440. The native window still goes through Homebase’s guarded window builder.

```sh
npm run tauri -- dev --config '{"app":{"windows":[{"label":"main","create":false,"title":"Homebase","width":1024,"height":810,"minWidth":760,"minHeight":560}]}}'
```

## Manual workflow

1. Start `npm run tauri -- dev`. Open **Settings**, choose **Dark**, and select **Save settings**. Quit with Command+Q and run the same dev command again. Confirm Dark is still selected. Choose System and change macOS Appearance. Homebase should follow. Enable **Record activity**, save, quit and confirm the switch persists after restart.
2. Open **Development gallery**. Set Light or Dark using one theme widget. Confirm the other widget reports the same preference immediately and the application theme changes. Repeat from the other widget, then return to Settings and confirm the saved radio selection. Remove one widget, use **Reset widgets**, and confirm both display the saved theme. Use **Try unknown configuration** to check the unavailable widget message.
3. Open **Dashboard grid**. At 1024 and 1440 logical pixels with the sidebar expanded and collapsed, select each engine in turn. Choose **Customize → Reset draft** to start with the same layout. On the last row, drag Card 12 down and resize it with the corner grip. With **Move** focused, press an arrow key to move and Shift+arrow to resize. Try to move into another card and confirm the cards stay separate. Choose **Done**, quit and reopen. Repeat an edit and choose **Cancel**. Shrink through the compact preview and widen again. The saved wide arrangement and Settings theme should be unchanged by the resize.
4. Open **Spatial board**. For each engine select 50, then 500 root cards. Use **Reset trial board** before switching engines to start with identical geometry. Start a timer at engine or size selection and record time to the first usable canvas. Start **Sample frame intervals** and pan for ten seconds. Record p95 and repeat three times at each size. Drag and resize a card, then move and resize it with the named controls below the canvas. Group placements 1 and 2 and move either card. Both should move together. Select a resource inside a card and confirm the board and card stay in place. Pan or zoom Root, open **Details**, then select **Root** and check that its viewport returns. Remove placement 1 and confirm placement 16 still references Resource 1. Save and relaunch to verify geometry and viewport.
5. Run the snapshot and restore exercise below. In the dev window, use Tab and Shift+Tab to navigate Settings and the trial controls. Check visible focus, 1024 and 1440 widths, increased text size, reduced motion and VoiceOver. Record any clipping, traps or unlabeled controls.
6. Build the separate smoke bundle below. Quit the dev app and stop Vite. Disconnect Wi-Fi and any Ethernet connection. Launch the smoke bundle, save Dark in Settings, quit and reopen while offline. Confirm Dark persists. Reconnect after the check.

For each trial report the engine, window size, card count, first usable render, three frame samples and observed interaction failures. Keep a separate grid and board recommendation. The trials use synthetic data in the development webview.

## Snapshot and restore exercise

Use the synthetic development profile. Close Homebase before each recovery command so the harness can hold the profile lock. Save System in Settings and quit before taking the initial snapshot.

```sh
cargo run --manifest-path src-tauri/Cargo.toml --locked --no-default-features --features recovery-harness --bin recovery -- snapshot .homebase-dev
```

Record the snapshot directory printed by the command. Launch the app again, save Dark and quit. Replace the example backup path with that directory.

```sh
cargo run --manifest-path src-tauri/Cargo.toml --locked --no-default-features --features recovery-harness --bin recovery -- restore .homebase-dev '.homebase-dev/backups/snapshot-UUID' --confirm
```

Reopen Settings and check that System returns. The harness retains the previous generation in a `previous-*.sqlite3` file inside the development profile. The restore stages a single SQLite database and accepts supported older schema versions by migrating the staged copy before replacement. This milestone has no managed attachments.

## Packaged offline launch

Use a distinct app identifier for synthetic smoke data. Launch after the build exits and verify the signature first.

```sh
npm run tauri -- build --bundles app --config '{"identifier":"app.homebase.m0-smoke"}'
codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Homebase.app
open -n src-tauri/target/release/bundle/macos/Homebase.app
```

## Current evidence

| Check | Result |
|---|---|
| Dependency advisories and licenses | 2026-12-15, registry reachable. `npm audit` against the live registry: 0 vulnerabilities across 40 production and 119 development packages. Cargo: all 396 `Cargo.lock` packages compared with a shallow clone of the RustSec advisory database (head 2026-12-15) by a version-range script; 0 matching advisories, including informational and unmaintained entries. The script flagged known-vulnerable control versions (smallvec 1.6.0, time 0.2.20). cargo-audit was not installed. Licenses from the npm lock and the Cargo registry cache are all permissive: MIT, Apache-2.0, ISC, BSD, 0BSD, Zlib, Unicode-3.0, BlueOak and MPL-2.0 (weak file-level copyleft; used unmodified). LGPL appears only as an OR alternative. |
| Toolchains | Rust, Cargo, rustfmt, Clippy, Node, npm, the arm64 Tauri CLI and macOS developer tools are accessible. |
| npm dependency install | `npm ci --offline --no-audit --no-fund` installed 106 packages in an isolated checkout with the existing lock and a copy of the npm cache. npm 12 blocked the optional fsevents lifecycle script. Tests and the production frontend build passed with real packages. The workspace has no temporary dependency aliases or substitute declarations. |
| Full frontend | `npm run typecheck`, `npm run test -- --run` and `npm run build` passed. Twelve tests cover wire contracts, layout geometry, frame sample calculation, offline Query reads and writes, and synchronization across widget observers. Two independent clients exercise a lost write reply and missed change notification. The saved revision confirms the matching draft, a genuinely different draft remains visible as a conflict, and no second write is issued. The Settings view now exposes a failed refresh separately and keeps unsaved edits. A freshly assembled signed smoke app saved Dark through native IPC. The release assets exclude grid and board trial code and fixture keys. Scoping Tailwind to application source produced identical artifacts in the workspace and the isolated directory. |
| SQLite scripts | Prior SQLite 3.54.1 probes passed fresh setup, populated upgrade, failed upgrade rollback, revision constraints, private event rollback, integrity, foreign keys, FTS5 and snapshot creation. The native checks below also exercise persistence and recovery. |
| Cargo dependencies | Cargo.lock validates with `CARGO_NET_OFFLINE=true cargo fetch --manifest-path src-tauri/Cargo.toml --locked`. Resolved rusqlite 0.44.0, Tauri 2.13.1, tauri-build 2.8.1 and Wry 0.58.2. |
| Rust verification | Formatting and strict Clippy passed. `cargo test --manifest-path src-tauri/Cargo.toml --locked --all-features` passed all 15 tests. The native compile exposed integer bindings rejected by rusqlite. Settings now read/write SQL revisions as signed integers while preserving the validated unsigned wire contract. Migration version is assigned once within the same transaction. |
| Native release build | `cargo build --manifest-path src-tauri/Cargo.toml --locked --release --features custom-protocol --bin homebase` succeeded with networking disabled for Cargo. The user ran the standard `npm run tauri -- build --bundles app --config '{"identifier":"app.homebase.m0-smoke"}'` in Terminal successfully. `codesign --verify --deep --strict --verbose=2` passed for the resulting app. It is ad hoc signed and was not notarized. |
| Native launch and persistence | The standard Tauri smoke bundle with distinct synthetic app ID launched, saved Dark, and displayed Dark after quit and relaunch. Earlier, a separately assembled smoke bundle also passed the restart check; its SQLite profile reported schema 2, integrity ok, no FK violations and Dark at revision 1. Physical network disconnect remains to be exercised. |
| Recovery executable | Exercised the Rust CLI in a separate temporary profile. Snapshot captured System at revision 0. After setting Dark at revision 1 in the fixture, restore returned System at revision 0. The retained previous database contained Dark at revision 1. Integrity was OK. Native tests also passed failed upgrade rollback, corrupt snapshot refusal, abrupt write recovery, and a forced SQLite capacity limit that rolled back a settings change and allowed retry. A subprocess exited before and after the atomic restore rename. The active and retained profiles both reopened as complete generations. The harness now copies the previous generation into its own synced file before replacing the active database. A subsequent write after an interruption leaves that previous copy at the original revision. These are process interruption tests. |
| Native widget synchronization | A separate signed gallery build embedded development assets. Changed theme in both directions through the two widgets. Both views updated after each commit. Removing/resetting widgets retained the saved theme, and a future config displayed its fallback. The earlier gallery DB was valid and stored Light at revision 2. The final 1440 px fixture also saved Light from Settings, showed Light in both widgets, then applied Dark from one widget to both. |
| Grid trial | At 1220 logical pixels, React Grid Layout accepted pointer movement and resizing of Card 12 and saved the result. CSS Grid displayed the saved geometry, accepted pointer edits, and restored the saved position and width on Cancel. Keyboard focus reached Card 12 at 1220 px. Follow-up signed WebKit fixtures rendered both engines at 1024 and 1440 logical px with the sidebar expanded and collapsed. The new placement readback shows saved and draft coordinates and size. At 1440 px the first-frame estimates were 40 ms for the initial React Grid Layout view and 19 ms for the switch to CSS Grid. These are different entry paths and a single sample each. Keyboard edits at the exact widths and restart readback from a newly saved placement remain open. |
| Board trial | Fixed a blank nested React Flow board by giving placements known dimensions and endpoints, avoiding node rebuilds on zoom, and mounting only the active trial. Both engines then rendered Details immediately and loaded the 500-card Root. React Flow's embedded resource control changed independently of the placement. One 10-second repeated zoom-button sample at 500 cards, 1220 logical px, signed development WKWebView, measured p95 18.0 ms over 570 intervals for React Flow and 19.0 ms over 583 intervals for Transformed DOM. These are smoke measurements. In a follow-up on the same build and width, repeated horizontal native pointer drags measured p95 at 50 cards of 18/18/18 ms for both engines. At 500 cards, React Flow measured 25/24/23 ms and Transformed DOM measured 19/18/26 ms. Two interrupted DOM attempts are excluded. These results compare panning at one width. In the 1440 px fixture React Flow reported first-frame estimates of 62 ms at 50 cards on opening the board and 197 ms on the switch to 500 cards. This timing covers through the second animation callback and includes scheduling. Comparable DOM timing, the wider interaction matrix and accessibility acceptance remain open. |

## Resume here

1. Use the packaged synthetic profile for the physical offline save and relaunch check. Stop Vite before disconnecting the Mac. Match the saved value after restart and reconnect when the check is done.
2. Finish the gallery interaction and accessibility checklist at both widths. In **Inspect card**, select Card 12 after each save, cancel, or relaunch. Compare the column, row and span to the recorded saved values. If Tab skips buttons, enable macOS Keyboard navigation for this check and restore the setting afterward. Use the labeled **Spatial board canvas** and placement controls to check focus order and VoiceOver. Save grid geometry before switching trials.
3. Record equivalent first-frame estimates for Transformed DOM and review the pan and pointer results when choosing the engines. The recorded sample requires the native window to be visible. A cancelled or backgrounded sample does not count.
4. Dependency advisory and license checks passed on 2026-12-15 (see evidence). Repeat before each release.
5. Approve or amend the proposed engine decisions ADR-024 and ADR-025 in [DECISIONS](DECISIONS.md) after steps 2–3.
6. Keep M0 partial until the remaining acceptance checks are recorded. [Portable export design](PORTABLE_EXPORT.md)

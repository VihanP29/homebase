# M0 · Architecture and foundation

**Approved · 2026-12-15 · baseline `369eb10`**

[Implementation status and manual verification](M0_VERIFICATION.md)

[Master specification v2.0](PROJECT_BRIEF.md) §§1–4, 25–32 govern M0. [Roadmap](ROADMAP.md) M0–M7 correspond to phases 1–8. Section 33 applies to the whole product. All scope, including functionality omitted from individual milestone summaries, remains in the brief.

**Proof of completion** — Launch a packaged Mac app offline, change the theme in Settings, quit and reopen with the choice intact. With the app closed, restore an earlier synthetic snapshot using the isolated recovery harness. Reopen and verify the earlier choice returns. In the development gallery, two interactive widgets and Settings share the same preference through one native command path. Resizing a card never changes that setting.

This proves the desktop, widget, persistence and recovery boundaries before M1 adds tasks, capture, real Home layouts and search. No task tables, live integrations, production canvas or personal imports in M0.

## 1. Evidence and prerequisites

The repository contains guidance, the specification, planning documents and 32 visuals (31 PNGs and the Milanote WebP). There is no scaffold, dependency manifest, lockfile, database, migration, CI or test suite. The root guidance is tracked as `AGENTS.MD`. The supplied file is `PROJECT_BRIEF.md`. The [path used by the guidance](PRODUCT_BRIEF.md) now points to it.

| Local inspection | Result and consequence |
|---|---|
| `uname -ms`, `sw_vers`, `xcode-select -p`, `clang --version`, `xcrun --sdk macosx --show-sdk-version` | Apple Silicon, macOS 26.6.2, active Command Line Tools, Apple clang 21, SDK 26.5. Default `xcodebuild -version` fails under that selection. Scoping `DEVELOPER_DIR` to Xcode.app returned Xcode 27.2 and SDK 27.2. [Tauri desktop prerequisites](https://v2.tauri.app/start/prerequisites/) allow Command Line Tools. Try those first, without changing the system selection. |
| `command -v rustup rustc cargo`, `node -v`, `npm -v` | Rust tools absent from PATH. Node 26.13.1 and npm 12.2.3 present. Use npm. After approval obtain stable Rust with rustfmt and Clippy, verify Apple Silicon target and record exact toolchain versions. |
| `sqlite3 -version` and `sqlite_compileoption_used('ENABLE_FTS5')` | System SQLite 3.51.0 reports FTS5. Repeat feature and version probes against the actual Rust build, including creating, populating and querying a temporary FTS5 table. |
| HTTPS HEAD probes to registry.npmjs.org and index.crates.io | Both failed DNS resolution in this sandbox. Upstream documentation was accessible separately. Confirm registry access or complete trusted caches before resolution. Build-time access and offline runtime are separate requirements. |

### Dependency assessment

Upstream APIs and constraints reviewed below. No packages resolved or installed. Exact patch versions, transitive licenses, advisories, Cocoa build and WebKit behavior remain verification work.

| Proposed choice | Evidence and release check |
|---|---|
| Tauri 2, `tauri-build`, project-local `@tauri-apps/cli` and `@tauri-apps/api` 2 | [Tauri Vite setup](https://v2.tauri.app/start/frontend/vite/) covers Vite 8. Check compatible crate and JS releases together via `npm run tauri -- info`. Use bundled assets for release. Review [MIT/Apache licensing](https://github.com/tauri-apps/tauri#licenses). |
| React and React DOM 19, strict TypeScript, Vite 8 and compatible React plugin, Vitest, jsdom, Testing Library | Local Node meets the published [Vite](https://vite.dev/guide/) and [Vitest](https://vitest.dev/guide/) minimums. Verify actual engines and peers including [Testing Library DOM and type packages](https://testing-library.com/docs/react-testing-library/intro/). Test production WebKit separately. |
| CSS variables, Tailwind 4 with Vite plugin, selected accessible primitives | [shadcn/ui supports React 19 with Tailwind 4](https://ui.shadcn.com/docs/tailwind-v4). [Tailwind targets Safari 16.4+](https://tailwindcss.com/docs/compatibility). Check effective WebKit floor across all assets before declaring minimum macOS. Prefer token CSS for unsupported utilities. |
| TanStack React Query 5 and local React state | [React peer range](https://github.com/TanStack/query/blob/main/packages/react-query/package.json) includes 19. Set [network mode](https://tanstack.com/query/latest/docs/framework/react/guides/network-mode) explicitly for offline IPC. |
| Rust stable, serde/serde_json, UUID v4, rusqlite 0.44 candidate | [Features](https://docs.rs/crate/rusqlite/0.44.0/features) include `bundled` and `backup`. [MIT bindings](https://github.com/rusqlite/rusqlite#license) add a C build. Check the minimum supported Rust version, SQLite source ID and [backup behavior](https://www.sqlite.org/backup.html). Start with rollback journaling and FULL synchronization. Require 3.51.3+ or a verified [WAL fix](https://www.sqlite.org/wal.html#the_wal_reset_bug) before enabling WAL. |
| Prototype only · React Grid Layout 2 and React Flow (`@xyflow/react`) | [Grid](https://github.com/react-grid-layout/react-grid-layout) documents React 18+, measured width and MIT licensing. [Flow](https://github.com/xyflow/xyflow) is MIT with [React 18+ peers](https://github.com/xyflow/xyflow/blob/main/packages/react/package.json). Validate resolved packages, notices, attribution and WebKit interactions. Use freely available features. |
| Later candidates | Add [Zustand](https://github.com/pmndrs/zustand) only for shared transient UI needs. Evaluate [dnd-kit React](https://github.com/clauderic/dnd-kit) for lists and scheduling outside grid/board gestures. Match [Recharts and react-is](https://github.com/recharts/recharts) to React for charts. Evaluate Markdown editors with sanitized rendering and attachment tests. Recheck shortcuts, notifications and providers with their milestones. |

## 2. Architecture and ownership

One Tauri process owns local application services. React views and widget adapters use the same typed client and query keys. Rust authorizes callers, validates requests, runs each use case on a serialized SQLite worker and returns a typed result. Successful commits precede invalidation. Views reload from SQLite and managed files after cache loss. Optional network adapters arrive behind individual opt-ins. See [architecture](ARCHITECTURE.md), [schema](DATA_MODEL.md) and [tradeoffs](DECISIONS.md).

Proposed files after approval, created as needed:

```text
package.json  package-lock.json  tsconfig.json  vite.config.ts  index.html
src/
  app/                 shell, navigation, query provider, error boundary
  components/          buttons, fields, card, status and dialog primitives
  styles/              semantic tokens, themes, focus, reduced motion
  features/settings/   preference screen, query and mutation bindings
  lib/                 typed invoke client, event listener, error mapping
  widgets/             type registry, host, configuration validation
  dev/                 gallery, synthetic grid and board trials
  test/                DOM test setup, offline simulation
contracts/fixtures/    shared JSON success, conflict and invalid-input cases
src-tauri/
  Cargo.toml  Cargo.lock  build.rs  tauri.conf.json
  capabilities/  permissions/
  src/
    main.rs  lib.rs    lifecycle, path selection and command registration
    commands/          IPC types, caller checks and error mapping
    services/          preferences, recording policy and recovery
    db/                worker, migrations, repositories and transactions
  migrations/          001_settings.sql, 002_activity.sql
  tests/               file-backed upgrade, transaction and restore tests
```

The integration lead owns migrations and schema, public Rust/TypeScript contracts, tokens, lockfiles, ADRs and progress. Agree a baseline commit first. Independent implementation work uses isolated worktrees, scoped file ownership and synthetic databases. Integrate in dependency order and rerun the complete gate before updating verified status.

## 3. Shared contracts

| Boundary | Proposed contract and invariants |
|---|---|
| Settings | `get_settings() → Settings`, `update_settings({theme, recordActivity, expectedRevision}) → Settings`. One aggregate `Settings {theme: system / light / dark, recordActivity: boolean, revision: integer}`. Initialize system theme and recording off at revision 0. Make the recording choice visible and explain that enabling it affects future activity. Reject unknown fields, invalid enums and unsafe revisions. Apply compare-and-swap, increment only on change. A stale edit returns conflict, preserves the draft and offers reload. Recording only controls eligible timeline events. |
| Wire format | Rust serde DTOs with camelCase fields and matching strict TS types. [Tauri Result](https://v2.tauri.app/develop/calling-rust/) resolves with the DTO or rejects with `{code, field?, retryable}`. Codes are `validation`, `not_found`, `conflict`, `permission`, `unavailable`, `unexpected`. Map error codes to actionable UI messages. No SQL, paths or payloads in logs/errors. Both suites consume the same fixtures. |
| Local synchronization | Query key `['settings']`. Use `networkMode: 'always'` for both local queries and mutations, writes `retry: false`. Apply returned revision in issuing window. Emit `homebase://changed` with scope only after commit, invalidate scoped reads in authorized windows. Refetch on focus, remount and reconnect. Ignore older responses. After restore discard all cached revisions and reload. Missed notification or response triggers reread before retry. |
| History | Rust service appends an eligible event inside the caller's transaction. UUID, type, UTC epoch milliseconds, target identity, visibility, allowlisted metadata and optional operation ID. No public append command. Use test-only fixture tables for a synthetic domain mutation with recording on, off, repeated and rolled back. Theme, geometry and privacy changes never enter the timeline. |
| Widget | Stable type ID, dimensions, configuration version, validator/migrator, privacy default, render/settings adapters. Instance has its own ID, filters and target references. Host supplies state and actions through shared queries. Preserve unknown config, isolate widget failure and offer recovery. Layout changes affect placements only. |
| Recovery | Rust-only snapshot and staged restore invoked by an isolated test harness in M0. No webview-supplied paths or production restore UI. Manifest includes format, schema, UTC creation time and file lengths/checksums. Exports for sharing are separate and require explicit approval for sensitive content. |

## 4. Risks and decisions at the gate

| Risk | Evidence needed to proceed |
|---|---|
| Toolchain and package resolution fail locally | Confirm Rust, registry or trusted cache access, compatible engines and clean locked builds before adopting dependencies. |
| Offline actions silently pause or appear twice | Exercise disconnected reads and writes, a lost reply and a stale revision. A committed change advances exactly one revision. |
| Long operations block the single database worker | Measure queue delay during snapshot and contention. Surface busy state, bound waits and keep the webview interactive. Revisit concurrency only with measurements. |
| A crash or low disk space damages a profile | Reopen the prior or fully validated replacement generation at each failure point. Block further writes when recovery is ambiguous. |
| Private data escapes through logs, events, IPC or search | Test with a distinctive synthetic private string, denied callers and recording disabled. Verify no private payload reaches an unauthorized surface. Extend tests as each surface arrives. |
| A spatial library interferes with controls or access | Require keyboard parity and native webview interaction measurements. Select the grid and canvas separately. |

## 5. Ordered work and pass criteria

1. **Establish a reproducible desktop build.** Resolve prerequisites, record target and dependency choices, commit npm and Cargo locks and audit direct/transitive licenses and advisories. Launch the local bundle with networking disabled and the Vite server stopped. Use explicit [per-window capabilities and app command permissions](https://v2.tauri.app/security/capabilities/), a [production CSP](https://v2.tauri.app/security/csp/) allowing bundled assets and necessary IPC, and native caller checks. Deny unknown callers, external navigation and arbitrary SQL/filesystem access. Check the release excludes gallery fixtures and test commands.
2. **Open and recover the database.** Separate release, development and temporary test roots. Enforce one owner per profile, a bounded queue and busy timeout. Enable and read back foreign keys on every connection. Apply embedded ordered migrations with [user_version](https://www.sqlite.org/pragma.html#pragma_user_version) updated in the same transaction. Test fresh 0→2, populated 1→2, reopening 2, a failed migration and refusal of a newer schema. Take a consistent snapshot before upgrading an existing database. Never reset on failure. Test locked, read-only and storage exhaustion paths. Drain accepted writes on close or surface failure.
3. **Deliver one real settings workflow.** Wire Settings and a working Home shell with an empty state linking to Settings. Add the dev gallery, semantic tokens, keyboard navigation and light/dark/system. Change theme offline, inspect the persisted revision, relaunch and verify. Test conflicts, saving, malformed input, denied calls, lost replies, rollback and retained drafts. Verify activity policy and private defaults independent of synchronization. Simulate two clients with a dropped event.
4. **Prove recovery.** Snapshot the synthetic profile using SQLite backup into a separate destination. Change the theme, close the profile and restore the earlier revision into staging. Verify manifest, safe relative paths, bounds, checksums, schema, [integrity_check and foreign_key_check](https://www.sqlite.org/pragma.html#pragma_integrity_check) (one `ok`, zero violations). Require confirmation before replacement. Quiesce writers, close connections, keep the previous generation and record swap progress durably. Reopen and verify restored values before success. Define a versioned portable JSON export format with stable IDs, schema and time metadata, typed relationships and a separate attachment manifest. Inject crashes mid-write, upgrade and swap, corrupt/truncated/newer backups and cancellation. Relaunch must recover a complete old or new generation. Include attachments from their first supported write, with missing-file tests and a matched database/file snapshot.
5. **Exercise the widget host and compare engines.** Use the same two settings widgets with distinct configs in the gallery. Both update through the shared key. Test unknown and old configs, empty/loading/error, removing one view, keyboard move/resize and nested controls. Use the experiments below to record separate engine decisions or explicit blockers before dependent work.
6. **Run the integrated gate.** Repeat in a clean checkout. Capture command output, environment, screenshots, measured results, failures and open risks in [progress](PROGRESS.md). Review decisions before M1. No automatic advance.

### Interaction experiments

| Trial | Comparison and pass conditions |
|---|---|
| Dashboard | React Grid Layout 2 vs CSS Grid with explicit placement controls. Compare at 1024 and 1440 logical pixels, sidebar expanded and collapsed. Move and resize 12 synthetic cards by pointer and keyboard. No overlap, lost focus or accidental activation. Done saves the staged layout to a test fixture, Cancel restores the starting state, failed saves preserve the draft. Round-trip geometry without overwriting wide positions on narrow resize. |
| Board | React Flow custom DOM nodes vs transformed DOM with SVG edges. Test 50 and 500 seeded cards, links, repeated references, group/resize, cursor zoom, trackpad pan, nested navigation with restored viewport and keyboard/list access. [Isolate embedded inputs and scrolling](https://reactflow.dev/learn/customization/utility-classes). Validate world coordinates after reload and deletion of a placement without losing its target. |

Measure in the Mac webview using identical fixtures and window sizes. Record device, build mode, first render, p95 frame interval over three 10-second drag/pan runs and input failures. Favor smooth 60 fps at typical size. Treat this as a target pending measurement. Reject a candidate with broken keyboard access, data loss, unsafe interactions or required paid dependencies. Compare remaining options on performance and maintenance cost. If neither passes, record the failure and retest an alternative before adoption.

### Planned verification commands

Run from the repository root once scripts and locks exist.

```sh
npm ci
npm run tauri -- info
npm run typecheck
npm run test -- --run
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run tauri -- build --bundles app
```

Check that the shipped application does not depend on development-only servers or fixtures. Use local or ad hoc signing for development verification as appropriate. Distribution signing and notarization remain M7. Perform a real macOS smoke test in addition to DOM tests. Exercise VoiceOver, visible focus, text scaling, reduced motion and both window sizes. [Tauri WebDriver guidance](https://v2.tauri.app/develop/tests/webdriver/) distinguishes the embedded test service on Mac from the standalone driver on Linux/Windows. No driver or automation server in the shipping bundle.

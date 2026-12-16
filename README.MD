# Homebase

Homebase is a local-first desktop workspace for planning, projects, learning and everyday life. The master specification defines the complete product. [Product brief](docs/PROJECT_BRIEF.md)

## M0 development

Use Apple Silicon macOS with Command Line Tools or Xcode, Node 22.12 or newer, npm, and stable Rust 1.89 or newer with Cargo, rustfmt and Clippy. The resolved dependencies may require a newer Rust release.

Install dependencies with `npm install` and run `npm run tauri -- dev`. The development profile is `.homebase-dev` at the repository root. It is separate from packaged app data. See the manual verification steps and current build blockers. [M0 implementation and verification](docs/M0_VERIFICATION.md)

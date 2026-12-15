# Homebase — Engineering decision record

This log records product constraints, proposed technical baselines and unresolved decisions. Proposed entries require validation in the actual repository; update status, date, evidence and consequences when accepted or superseded. Do not silently change the product scope.

| ID | Decision | Status | Rationale / tradeoff |
|---|---|---|---|
| ADR-001 | Local-first single desktop app; no mandatory server/account | Product requirement | Privacy/offline simplicity; cross-device sync not core |
| ADR-002 | macOS-first, portable modular core | Proposed | Matches primary usage; platform-specific behavior needs testing |
| ADR-003 | Tauri + React/TypeScript + Rust + SQLite | Proposed | Compact native shell, typed UI, relational local persistence; verify toolchain |
| ADR-004 | SQLite authoritative; widgets/boards reference entities | Product requirement | Consistent task state, no duplicate records; relationships require deliberate schema |
| ADR-005 | Rust use-case commands, no arbitrary frontend SQL | Proposed | Enforce invariants and capabilities; typed boundary adds mapping cost |
| ADR-006 | Meaningful domain events stored from M0, not event sourcing | Proposed | Later timeline/review need history; minimal transactional event log avoids broker complexity |
| ADR-007 | Dashboard snapping grid vs flexible nested spatial boards | Product requirement | Daily overview and deep work have different spatial needs |
| ADR-008 | Independent due date, planned date and time block | Product requirement | Realistic planning without changing obligations |
| ADR-009 | Learning/Explore distinct from tasks, optional progress | Product requirement | Curiosity not forced obligation |
| ADR-010 | Deterministic local recommendations, explicit dismissal/cooldown | Proposed | Explainable and offline; avoid AI dependency |
| ADR-011 | Private journal/finance default; no passive tracking | Product requirement | Meaningful history without surveillance |
| ADR-012 | Vertical slice delivery and milestone gates | Proposed | Prevents static-only implementation and disconnected data |
| ADR-013 | Managed attachments + consistent backup/restore | Proposed | Portability and reliable recovery; file lifecycle complexity |
| ADR-014 | External integrations optional and isolated | Product requirement | Network failure must not block local app |
| ADR-015 | Shared design tokens and reusable interactive widgets | Product requirement | Visual cohesion and accessible interaction |

## Decisions to resolve during M0

| Topic | Candidates / validation |
|---|---|
| Rust SQLite crate | rusqlite vs SQLx; compare transaction/migration ergonomics, build/FTS/backup support; choose one |
| Dashboard engine | React Grid Layout or equivalent; test resizing, persistence, nested controls, keyboard alternatives, responsive width |
| Spatial board engine | React Flow vs custom DOM/canvas vs suitable alternative; test interactive cards, nested boards, connectors, accessible fallback, scale, license |
| Typed command contracts | Handwritten shared DTOs vs generated types; ensure Rust/TS schema consistency without overengineering |
| Date/time storage | UTC ISO text vs integer instants; separate local dates and TZ; test DST |
| Recurrence | Supported rule subset / library; materialization horizon, series edit and occurrence override behavior |
| Search | FTS5 availability; external-content vs maintained search table; privacy policy, rebuild, tokenizer |
| Attachment/backup strategy | Managed storage, consistency mechanism, manifest, restore validation, migration backup and orphan cleanup |
| Widget config migration | Schema validation/versioning, unknown type behavior, layout breakpoint strategy |
| Native lifecycle | Capture shortcut conflicts, main window close vs quit, tray opt-in, notification limitations, keychain |
| Security/privacy | Tauri capabilities, safe markdown/links, remote metadata SSRF protections, OS permissions, optional encryption |
| Package/test tooling | Package manager, lockfile, CI and desktop smoke tests, release/signing approach |

## ADR template

### ADR-XXX — Title
- Status: Proposed / Accepted / Rejected / Superseded
- Date:
- Context and requirements:
- Options considered:
- Decision and rationale:
- Consequences and tradeoffs:
- Verification or prototype evidence:
- Migration/compatibility implications:
- Supersedes / related ADRs:

## Change control

Product changes require explicit user approval; implementation changes should be justified and recorded. Update corresponding architecture, schema, design or roadmap docs when accepted. Never invent test results or imply a proposed dependency was installed. Keep historical decisions when superseding them.

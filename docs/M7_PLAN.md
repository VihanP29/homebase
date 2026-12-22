# M7 execution plan

Integrated 2026-12-22. Platform release verification remains open in [the acceptance ledger](M7_ACCEPTANCE.md). The milestone started after M6 approval. Use synthetic profiles and the local-first architecture. The [roadmap](ROADMAP.md) defines the full acceptance gate.

| Order | Work | Verification |
|---|---|---|
| 1 | Recovery and portable export. Audit backup consistency, close integrity gaps and rehearse migrations from populated profiles. Build export in a separate slice using the [portable format](PORTABLE_EXPORT.md) and explicit approval for sensitive records. | Restore a complete profile with attachments, reject inconsistent backups, verify rollback and confirm exported content matches the user's selection. |
| 2 | Desktop and accessibility. Cover offline daily workflows, keyboard navigation, resizing, screen readers, dark theme, performance, shortcuts, tray, reminders and packaging. | Use a separate signed Verify profile and representative synthetic data. Record install, relaunch and recovery behavior. |
| 3 | Optional integrations. Use separate vertical slices for calendar sync, GitHub links, browser extension, sharing and external capture, and opt-in AI. | Test offline and denied access, explicit opt-in, conflicts, disabling and provider failure. |
| 4 | Release acceptance. Audit committed product requirements and rerun the cross-feature gates. | Record test evidence, outstanding milestones and integration status in release notes. |

## First recovery change

The existing restore path validates the SQLite file and each file listed in the manifest. Add a comparison against the staged database's attachment records before installing any bytes. Keep the current recovery behavior for explicitly declared missing files. Use the existing checksum to verify the bytes staged for installation. The scope is `src-tauri/src/recovery.rs`, with no schema or native command changes. Verify using temporary profiles and the full offline suite.


## Portable export slice

Add a main-window Settings flow that previews counts, confirms sensitive scopes and writes the approved export locally. The first projection covers active tasks, journal entries and transactions. Native tests use temporary profiles and exercise preview, consent, changed counts, record selection and both JSON files. The follow-up preserves task hierarchy, task dependencies, links between journal entries and tasks, and attachments on selected tasks and entries. Additional record types and import remain separate work. See [the format](PORTABLE_EXPORT.md).

## Final implementation and integration

The lead owns the offline release gate, GitHub links, local tag suggestions, journal rediscovery and final acceptance. The calendar worktree owns the read-only calendar source and occurrence cache. The capture worktree owns browser and macOS share handoff. The desktop worktree owns the tray, lifecycle and accessibility pass. Each starts from 15761bc. The lead resolves shared registration and migration order, validates combined behavior and records platform limits in the [acceptance ledger](M7_ACCEPTANCE.md).

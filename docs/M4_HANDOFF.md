# M4 handoff — closed 2026-12-18

All four branches are merged and integrated on `main`; see the 2026-12-18 M4 integration entry in [PROGRESS](PROGRESS.md). The history below is kept for reference.

# M4 handoff

> **Status 2026-12-18 (resumed).** Library (N), Recommendations (M) and Explore (L) are **merged into main** with lead fixes:
> - M's test typing and rediscovery tie order;
> - L's render-test label;
> - the attachment cleanup now keeps Explore images;
> - Library duplicate hints are ordered deterministically.
>
> On main: 223 Vitest, 249 Rust, typecheck, build, fmt and clippy all pass.
>
> Lead wiring done: Library mounts (collection route, Continue shelf, collections, resource enrichment, note resources), Explore Inbox conversion, and the Recommendations Settings card.
>
> **Still open:**
> - Learning (K) is finishing its frontend on `m4/learning` from `a8572f6`.
> - After it reports: merge it, then wire the Learning Inbox conversion, the project topic picker and the board cards for topic, Explore item and collection.
> - ADRs for L, M and N, then the `m4_gate.rs`, MANUAL_VERIFICATION M4 checks and the docs.


> **Latest pause.** The user asked every agent to stop. All four committed and stopped; branches are pushed.
>
> | Agent | Branch head | State |
> |---|---|---|
> | K Learning | `a8572f6` | Backend done (204 Rust tests passed). The frontend is partial and was **never typechecked**. Still missing: TopicView, the real LearningPage, the paths view, both widgets, the Inbox and project wiring components, Vitest, the ADR and the full checks. |
> | L Explore | `4e06f0a` | Backend done (14 tests). The frontend typechecks. One render test is wrong: in `explore-render.test.tsx` the expectation should be `'Kept in your'`, not `'Keep in Library'`. The full checks were not rerun. |
> | M Recommendations | `ad3be41` | Backend done (24 tests). The frontend is done, but typecheck fails on `seedQuery`'s type in `freetime-render.test.tsx` (the fix is in its status file). The build and Rust checks were not rerun. |
> | N Library | `fa5d3af` | **Complete. Every check passes** (193 Vitest, 195 lib Rust tests). It needs the lead's mounts in J's files. |
>
> Lead must-dos found in the reports:
> - Add `AND NOT EXISTS (SELECT 1 FROM explore_items e WHERE e.image_attachment_id = a.id)` to `cleanup_orphans` in `capture/attachments.rs`. Without it, attachment cleanup aborts once an Explore image exists.
> - Mount M's `<RecommendationSettings />` in SettingsPage.
> - Make N's mounts (LibraryPage collection route, ContinueShelf, LibraryCollections, ResourceRowMeta; ResourceEnrichment in ResourceDetail; NoteResources in Notes).
> - Add L's and K's Inbox conversion buttons, and the board cards for the new kinds.
> - Add ADRs for M's feedback rules (a pass or save-for-later starts the cooldown, starting does not, and a reset keeps hides), L's and K's.
> - Expect `build.rs` and `capabilities/main.json` conflicts at every merge; keep all the blocks.
>
> Suggested order when resuming: merge N first, since it is complete. Then finish and merge M and L (small fixes). Then resume K (the most frontend left).

---

Earlier checkpoint (kept for history):

Resume with: "resume M4 from docs/M4_HANDOFF.md".

## main
- Baseline `698e34e`: migration 017, the `board_items` rebuild, the EntityType extension, routes, [M4_PLAN](M4_PLAN.md) and ADR-045. Every check passed: 200 Rust tests, 178 frontend tests, typecheck, build, fmt and clippy.

## Agents
All four stopped at the usage limit. The lead committed each one's uncommitted files as an unreviewed WIP checkpoint that may not build.

| Agent | Branch | Agent commits | Checkpoint | State |
|---|---|---|---|---|
| K Learning | `m4/learning` | `eebec8d` (migration 018, learning module, commands) | `e0a6c3d` | Backend done; frontend started (contracts) |
| L Explore | `m4/explore` | `b611d41`, `c3315dd` (migration 019, domain, commands, tests, status file) | `b38de6b` | Backend done; frontend in progress (logic module) |
| M Recommendations | `m4/recommendations` | `25abcfa`, `1963c12`, `a24b1ba` (migration 020, engine, tests, commands) | `e0463ed` | Backend done; frontend in progress (Rediscover view) |
| N Library | `m4/library` | `bb5ec64` (migration 021, module, commands, tests) | `0cf98d3` | Backend done; frontend in progress (collections components) |

Worktrees are at `.claude/worktrees/m4-<name>`, and each agent's notes are in `docs/handoff/M4_<K|L|M|N>_STATUS.md` on its branch (where one was written).

## To resume
1. Resume each agent if this session is still open, or start a new agent with the same M4_PLAN row and a note to continue from its checkpoint. Each must run the full checks and report.
2. Review every branch for scope and risky patterns. Merge each one, resolving marked-block conflicts by union; keep the db.rs hooks in version order 18, 19, 20, 21.
3. Lead integration:
   - Inbox conversions to topic and Explore item (K's and L's functions).
   - Board cards for the `learning_topic`, `explore_item` and `collection` kinds (`boards::ItemKind`, entity views, AddCard).
   - N's mounts in LibraryPage and ResourceDetail, including the `collection/<id>` route.
   - M's Settings card in SettingsPage.
   - A topic picker on project pages.
4. Write `tests/m4_gate.rs`:
   - one video linked to a project and a topic without duplicates;
   - a learning session recorded and resumed;
   - a 30-minute recommendation that respects duration and a dismissal across restart;
   - Explore with no deadlines.
5. Add the M4 checks to MANUAL_VERIFICATION, update PROGRESS and ROADMAP (partial until the user verifies), then stop at the M4 boundary.

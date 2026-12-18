# M4 handoff (checkpoint 2026-12-18, usage limit)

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

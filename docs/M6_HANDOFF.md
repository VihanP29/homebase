# M6 handoff

Resume with: "resume M6 from docs/M6_HANDOFF.md".

## main
- Baseline `8a8d8e5`:
  - migration 027 (finance and shopping core, privacy-safe search);
  - `homebase::money` and `src/lib/money.ts`;
  - `ureq` for opt-in Open-Meteo weather (user-approved 2026-12-19);
  - routes `finances` and `shopping`, scopes, stubs, [M6_PLAN](M6_PLAN.md), ADR-055.
- Checks: 313 Vitest, 325 Rust, all passing.

## Agents (started 2026-12-19 from `8a8d8e5`)
| Agent | Branch | Worktree |
|---|---|---|
| S Finance | `m6/finance` | `.claude/worktrees/m6-finance` |
| T Shopping | `m6/shopping` | `.claude/worktrees/m6-shopping` |
| U Weather | `m6/weather` | `.claude/worktrees/m6-weather` |
| V Utilities | `m6/utilities` | `.claude/worktrees/m6-utilities` |

Each agent keeps `docs/handoff/M6_<S|T|U|V>_STATUS.md` on its branch.

## To resume
1. For each branch, commit any uncommitted files as a WIP checkpoint, then resume its agent from its status file.
2. Review and merge each branch, resolving marked-block conflicts by union. Keep the db.rs hooks in version order 28, 29, 30, 31.
3. Lead integration:
   - Settings cards (finance, weather);
   - Inbox → shopping button;
   - attachment cleanup for utility photos;
   - timeline titles for `finance.savings_reached` and `shopping.purchased`;
   - Weekly Reset finance and shopping sections, replacing "arrives in M6".
4. Write `tests/m6_gate.rs`, add the M6 manual checks, update the docs, and stop at the M6 boundary.

# Codex handoff — start here

These documents supplement your existing root AGENTS.MD and docs/PROJECT_BRIEF.md. Do not replace those files. All core requirements remain in scope; reference mockups are visual inspiration and may contain illustrative or inconsistent text.

The [M0 plan](M0_PLAN.md) records the initial review and proposed verification commands. Check [progress](PROGRESS.md) for the current approval and build status.

## First session prompt

Read AGENTS.MD, docs/PROJECT_BRIEF.md, ARCHITECTURE.md, DATA_MODEL.md, DESIGN_SYSTEM.md, ROADMAP.md, PROGRESS.md, DECISIONS.md and references/README.md (the latter files are under docs/). Inspect the actual repository and toolchain. Treat proposed choices as a baseline, not verified implementation. Validate constraints, dependency compatibility, migration strategy, interaction libraries, and visual direction; flag discrepancies with the existing brief. Update docs with evidence-based corrections. Present an M0 plan, technical tradeoffs, unresolved decisions and acceptance tests. Do not begin implementation until I approve the plan. Do not cut core scope.

## Subsequent milestone prompt

Read AGENTS.MD and current docs, inspect git status/code and progress. Implement the next approved milestone/slice end to end using shared data and real interactions. Plan changes and tests, then implement, run relevant tests/type checks/builds and manually verify actual desktop workflow when possible. Report exact results and limitations, update ROADMAP/PROGRESS/DECISIONS and affected technical docs. Stop at the approved boundary. Never mark visual placeholders complete or silently discard requirements. Use synthetic development data.

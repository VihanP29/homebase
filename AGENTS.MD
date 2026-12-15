# Homebase — Agent Development Instructions

## Source of truth

Before implementing features, consult:

- `docs/PRODUCT_BRIEF.md`
- `docs/ARCHITECTURE.md`
- `docs/DESIGN_SYSTEM.md`
- `docs/ROADMAP.md`
- `docs/DATA_MODEL.md`
- `docs/PROGRESS.md`
- `docs/DECISIONS.md`

All features in the product brief are committed product requirements. Development phases determine implementation order, not whether features should ultimately be included.

## Development principles

- Build incrementally in functional, testable vertical slices.
- Prioritize maintainability, modularity, reliability and extensibility.
- Preserve the local-first architecture.
- SQLite is the authoritative source of application data.
- Widgets must reference shared application data rather than maintain independent copies.
- Avoid unnecessary abstractions, services and dependencies.
- Do not introduce mandatory cloud infrastructure.
- Do not silently remove or simplify product requirements.

## UI requirements

- Follow the provided visual references.
- Maintain a minimalist, widget-based, Milanote-inspired design.
- Prioritize interactive components over static information displays.
- Maintain a consistent design system across workspaces.
- Build reusable components.
- Support realistic empty, loading and error states.
- Do not introduce placeholder controls without explicitly identifying them.

## Implementation workflow

For each development task:

1. Review the relevant requirements and existing architecture.
2. Create an implementation plan.
3. Identify affected modules, schemas and interfaces.
4. Implement the feature.
5. Run relevant tests, type checks and builds.
6. Verify the actual user workflow.
7. Document architectural decisions.
8. Update the progress tracker.

## Data and reliability

- Use versioned database migrations.
- Enforce relational integrity.
- Use transactions for related state changes.
- Preserve historical activity where appropriate.
- Handle offline operation and external integration failures.
- Never destroy existing user data to simplify implementation.

## Completion criteria

A feature is not complete merely because its interface exists.

It must have:

- Functional interactions.
- Persistent data where applicable.
- Appropriate validation.
- Error handling.
- Relevant tests.
- Integration with associated modules.
- Updated documentation.

## Scope management

Do not implement unrelated features during a development task.

If a fundamental architectural decision is required, document the available approaches and tradeoffs before proceeding.

Maintain a clear distinction between completed, partially implemented, planned and blocked features.

## Multi-Agent Development Protocol

- The lead agent owns architecture, integration and shared interfaces.
- Delegate independent tasks to specialized subagents where appropriate.
- Use isolated Git worktrees for concurrent implementation involving repository modifications.
- Every implementation agent must have a clearly defined scope and file ownership.
- Shared database schemas, migrations, native command contracts and design tokens must have a designated owner.
- Agents must not independently introduce conflicting architectural patterns or dependencies.
- Read-only reviewers must not modify implementation files.
- Parallel work must start from an agreed baseline commit.
- Each implementation agent must run relevant tests and report results before integration.
- The integration owner must review changes and run full application tests after merging.
- Only the integration owner updates the authoritative PROGRESS.md after verifying the combined implementation.
- Never mark a milestone complete until all associated workflows function together.
- Avoid spawning additional agents when work is sequential or tightly coupled.
- Use synthetic test data and isolated development databases during concurrent testing.
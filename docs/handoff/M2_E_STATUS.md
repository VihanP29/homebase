# M2 Agent E (Calendar) status

Branch `m2/calendar`, baseline `a6654e3`. Updated as work lands.

## Done (committed)

- `src-tauri/migrations/010_calendar.sql`: `calendar_events` (timed: local date/time + IANA zone + start_ms/end_ms; all-day: dates, end exclusive; canonical `rrule`, `series_end_date`, `ics_uid` UNIQUE + `imported_at`, area/task FKs ON DELETE SET NULL, revision), `calendar_event_exceptions` (cancel or override per original occurrence date, cascade with the series). Search: registry row `calendar_event`, `search_sources` recreated with all existing arms + calendar arm, 3 triggers (`search_calendar_after_insert/update/delete`), listed in `search.rs` `TRIGGERS`. `db.rs` validate hook added.
- `src-tauri/src/calendar/rule.rs`: RRULE subset (DAILY/WEEKLY+BYDAY/MONTHLY by monthday/YEARLY, INTERVAL, COUNT, UNTIL), bounded expansion with arithmetic skipping, unit tests (pass).
- `src-tauri/src/calendar/mod.rs`: create (idempotent client id), edit / move / delete with scope series | occurrence | following (split with new client id, COUNT carried over, exceptions re-keyed), range query (62-day bound, 2000 occurrence cap, wall-clock recurrence across DST via `time.rs`), `for_task`, `validate_schema`.
- `src-tauri/src/calendar/ics.rs`: handwritten parser (unfold, params with quotes, unescape, VALUE=DATE, TZID, UTC, floating, DURATION, RRULE subset, EXDATE, RECURRENCE-ID, STATUS:CANCELLED, CATEGORIES→area by name, 2 MiB / 5000 component bounds, notes for unsupported rules etc.) and exporter (VTIMEZONE from jiff transitions, RRULE/EXDATE/RECURRENCE-ID, task deadlines as VEVENT or VTODO, folding/escaping). Codec unit tests pass.


- `src-tauri/src/calendar/tests.rs`: DB-level tests (DST series, overrides/cancel/restore, following split, series move, all-day, task/area links + search, ICS import report + idempotent re-import, export→import→export round trip). All pass.
- `src-tauri/src/commands/calendar.rs`: 9 commands registered in `main.rs`, `build.rs`, `capabilities/main.json`.

Last Rust check: fmt clean, clippy -D warnings clean, `cargo test --offline --all-features` all pass (lib 92).

## In progress

- Frontend `src/features/calendar/*`.

## Remaining


- Frontend `src/features/calendar/*` (Day/Week/Month/Agenda/Deadlines views, layers, detail panel, create dialog, drag, ICS import via `<input type=file>` and export via blob download), App.tsx listener, Home widgets `itinerary` and `upcoming-events`, Vitest tests.

## Contract requests for the lead

- `src/features/search/palette.ts` `entityRoutes`: add `calendar_event: { route: 'calendar', label: 'Event' }` (the calendar page will accept `#calendar/<eventId>` as well as `#calendar/<date>`).
- `src/widgets/registry.ts` `WidgetWorkspace`: add `'calendar'` (and `'planner'`) so widgets can offer "Open in Calendar".
- `src-tauri/src/commands/data.rs` `ALL_SCOPES`: add `calendar` (and the other M2 scopes) so a restore invalidates calendar caches.

# M2 Agent E (Calendar) status

Branch `m2/calendar`, baseline `a6654e3`. Scope complete; awaiting integration.

## Done (committed, tested)

Native:
- `src-tauri/migrations/010_calendar.sql`: `calendar_events` (STRICT; timed = local start/end date + `HH:MM` + IANA zone + resolved `start_ms`/`end_ms`; all-day = dates only, end exclusive, no instants; canonical `rrule` + `series_end_date` for range filtering; `ics_uid` UNIQUE + `imported_at`; `area_id`/`task_id` FKs ON DELETE SET NULL; revision; shape CHECKs) and `calendar_event_exceptions` (WITHOUT ROWID, PK `(event_id, occurrence_date)`, cancelled = EXDATE or full override text + timing; ON DELETE CASCADE with the series). Search: registry row `calendar_event`, `search_sources` recreated with all existing arms unchanged + calendar arm (title; body = location + notes), triggers `search_calendar_after_insert/update/delete`; `search.rs` `TRIGGERS` extended; `db.rs` validate hook (version ≥ 10).
- `src-tauri/src/calendar/rule.rs`: RRULE subset (DAILY, WEEKLY+BYDAY, MONTHLY by start monthday, YEARLY; INTERVAL ≤ 365, COUNT ≤ 1000, UNTIL as inclusive local date), arithmetic skipping for old unbounded series, 50k iteration cap.
- `src-tauri/src/calendar/mod.rs`: create (client id, idempotent, conflict on different content), edit / move / delete with scope `series | occurrence | following` (split uses a client `newId`; retry returns the created series; COUNT carried over as remaining; exceptions re-keyed or dropped), series edits from an occurrence take occurrence-relative timing, range query (≤ 62 local days, ≤ 2000 occurrences with `truncated`), wall-clock recurrence across DST via `time.rs`, `for_task`, `validate_schema`.
- `src-tauri/src/calendar/ics.rs`: handwritten import (unfold, quoted params, unescape, VALUE=DATE, TZID incl. unknown zones → import zone + note, UTC, floating, DURATION, RRULE subset incl. BYMONTHDAY/BYMONTH equal to start and WKST, EXDATE, RECURRENCE-ID overrides, STATUS:CANCELLED, CATEGORIES → area by name, VALARM ignored, VTODO skipped; 2 MiB, 5000 components, 64 KiB lines; unsupported rules import the first occurrence with a note; one transaction; idempotent by UID, own `<id>@homebase.local` UIDs map back to ids) and export (VTIMEZONE built from jiff transitions for the years used, RRULE with UTC UNTIL for timed series, EXDATE, RECURRENCE-ID VEVENTs, CATEGORIES, optional task deadlines as all-day VEVENT or VTODO, CRLF, 75-octet folding, escaping).
- `src-tauri/src/commands/calendar.rs`: `get_calendar_occurrences`, `get_calendar_event`, `get_task_calendar_events`, `create_calendar_event`, `edit_calendar_event`, `move_calendar_event`, `delete_calendar_event`, `import_calendar_ics`, `export_calendar_ics`; main window only; `emit_changed("calendar")` after commit (import also emits `search`). Registered in `main.rs` (Agent E block), `build.rs`, `capabilities/main.json`.

Frontend (`src/features/calendar/`):
- `contracts.ts`, `client.ts`, `query.ts` (keys under `['calendar']`, optimistic move, `useCalendarEvents` listener mounted in `App.tsx`).
- `grid.ts` pure logic; `ics.ts` file helpers.
- `CalendarPage.tsx`: Day, Week, Month (default, Sunday-first as in the mock), Agenda (30 days), Upcoming deadlines; layer toggles Events / Deadlines / Tasks (planned tasks + time blocks), persisted with the view in localStorage; prev / next / Today and date label; `#calendar/<date>` and `#calendar/<eventId>` deep links; loading, error-with-retry, empty and truncated states; status live region.
- `TimeGrid.tsx`: all-day row, hour grid, lanes for overlaps, now line, pointer drag to move (across days) and bottom-edge resize for events and blocks (blocks via the shared `rescheduleBlockOptions`), HTML5 drop of tasks onto a time to create a task block (shared `createBlockOptions`), click an empty slot to create; keyboard: Alt+↑/↓ 15 min, Alt+←/→ a day, Alt+Shift+↑/↓ resize, Enter selects.
- `ListViews.tsx`: Month grid (drag events between days, drop tasks to schedule at 09:00, "+N more" opens the day), Agenda, Deadlines.
- `EventPanel.tsx`: detail side panel as in the mock (date, time, zone note, location, category chip, repeat summary, notes, related task with completion checkbox, Edit / Duplicate / Link / Delete with scope choice); block panel (Open in Planner, Remove); task panel with a keyboard "Schedule time block" form.
- `EventDialog.tsx`: create / edit / duplicate with all-day, times, location, category, related task, notes, repeat (frequency, interval, weekdays, ends never/on date/after N) and "apply to" scope; `ScopeDialog` for drag and delete of repeating events.
- ICS import: hidden `<input type=file accept=.ics>` reads text in the webview (2 MiB bound) and sends it; report dialog lists per-event notes. Export: dialog (task deadlines none / events / todos), saves via a blob download link, with a read-only text area and Copy as fallback. No new capabilities or plugins; CSP unchanged.
- `widgets.tsx` registered in `src/widgets/catalog.tsx`: `itinerary` (today: all-day, then events and blocks in time order, now marker, links to Planner and Calendar) and `upcoming-events` (next 1–30 days, limit, settings form). Both read `useOccurrences` + `useTimeBlocks`, never copies.
- `calendar.css`: tokens only; area tints from `tasks.css`; panel becomes an overlay below 1180 px.

Tests: Rust `calendar::rule` (4), `calendar::ics` (5), `calendar::tests` (10, temp profiles: idempotent create/revisions, validation and range bound, DST weekly + gap, overrides/cancel/restore, following split, series move, occurrence-relative series edit, all-day across zones, task/area links + search verify, ICS import report + idempotent re-import + update, export→import→export round trip). Vitest `src/test/calendar.test.ts` (13) and `src/test/calendar-render.test.tsx` (4).

## Last check results

See the final report (all per-agent checks run after the last commit).

## Known limitations

- Blob download in WKWebView is not verified in the running app (GUI not run); the export dialog keeps a copyable text fallback. A native save dialog would need `tauri-plugin-dialog` (lead decision).
- Drag previews for timed events assume the system zone; a multi-day timed event drags by its first-day segment.
- Month view drops a task at 09:00 (no time in that view); Day/Week drop at the pointer time.
- Overridden occurrences offer only "This event" for edit and move.
- Changing a series' start date or rule keeps exceptions only if they still name occurrences.
- Reminders on events are Agent G's (link by event id via their API).

## Contract requests for the lead (handled at integration)

- `src/features/search/palette.ts` `entityRoutes`: `calendar_event: { route: 'calendar', label: 'Event' }` (the page accepts `#calendar/<eventId>`).
- `src/widgets/registry.ts` `WidgetWorkspace`: add `'calendar'` (and `'planner'`).
- `src-tauri/src/commands/data.rs` `ALL_SCOPES`: add `calendar` and the other M2 scopes.
- Proposed ADR (lead to record): calendar events store local intent + instants (timed) or floating dates (all-day); recurrence is a canonical RRULE subset with per-occurrence exception rows keyed by original local date; one series revision guards exceptions; ICS import is file-text from the webview, export is text saved by the webview.

# Manual verification checklist (M1 and M2)

For a human or a screen-reading agent checking the desktop app. The automated tests (`npm run test -- --run`, `cargo test --all-features`, and the gate tests `src-tauri/tests/m1_gate.rs` and `m2_gate.rs`) already pass. This list covers what they cannot see: the real UI, windows, drag, keyboard, native notifications and restarts.

## Setup

1. Requirements: macOS, Node and npm, a Rust toolchain. Then `git pull` and `npm install`.
2. Build a packaged test app. Screen-reading tools attach to a `.app` bundle; they cannot attach to the bare executable that `tauri dev` runs.
   ```
   npm run tauri -- build --bundles app --config '{"identifier":"app.homebase.verify","productName":"Homebase Verify"}'
   open "src-tauri/target/release/bundle/macos/Homebase Verify.app"
   ```
   The app identifier is `app.homebase.verify` and the window title is **Homebase**. Use only this bundle. Other `.app` files in that folder may be stale.
3. Data location: this build keeps its own profile in `~/Library/Application Support/app.homebase.verify/`, apart from the user's data. **Use synthetic data only** (made-up tasks such as "Finish HW6"). For a clean start, quit the app and rename that folder; do not delete it. To restart for the persistence checks, quit with ⌘Q and run the `open` command again.
4. Run only one copy of Homebase at a time. Do not run `npm run tauri -- dev` alongside the bundle, and quit any running Homebase Verify (⌘Q) before opening a newly built one. A second copy cannot open the locked profile and shows "Homebase is busy or already open".
5. macOS may ask for notification permission the first time a reminder fires. The user must approve that prompt; an agent must not approve it on the user's behalf.
6. Record each result as **Pass**, **Fail** (what you saw and a screenshot) or **Blocked** (why), using the report template at the end.

Shortcuts: ⌘K opens the search palette; ⌘⇧Space opens Quick Capture (global, changeable in Settings).

## M1 — Capture, tasks and home

| # | Steps | Expected |
|---|---|---|
| 1.1 | Settings → Quick Capture | The shortcut is shown (default ⌘⇧Space) and can be changed and saved. |
| 1.2 | Switch to another app and press the shortcut. Type "Finish HW6 design", choose **Task**, pick a list, add the tag "homework", press Enter. | A small capture window appears and closes after saving. |
| 1.3 | Homebase → Inbox | The capture is listed as converted. |
| 1.4 | Tasks → that list | The task is there with the tag "homework". |
| 1.5 | Open the task (click it). In the inspector, set **Planned** to today and give it a priority. | The changes save without error and remain after closing the inspector. |
| 1.6 | Home | The task appears in both **Today focus** and **Priority tasks**. |
| 1.7 | Complete it from one of those widgets. | Both widgets update together; no duplicate appears. |
| 1.8 | Home → Customize. Move or resize a widget, add one from the picker, then **Done**. | The layout saves. **Cancel** discards changes instead. |
| 1.9 | Quit Homebase (⌘Q) and open the app again. | The layout and the completed task persist. |
| 1.10 | Press ⌘K and type part of the task title. | The task appears in results; Enter opens it. |
| 1.11 | Tasks: create an area and a list; try the Kanban, Someday and Archived views; select several tasks and use bulk move, reschedule and complete. | Each works and persists. Delete asks for confirmation. |
| 1.12 | Inbox: capture a link and a file (paste or drop an image). Convert one item to a **Note**. | It appears under Notes with its attachment. |
| 1.13 | Settings → Backups → **Back up now**. Reopen the completed task. **Restore** that backup and confirm. | After the reload, the task is completed again. |
| 1.14 | Settings: switch to dark theme; resize the window to about 1024 px wide; operate Customize using only the keyboard. | Readable in both themes, nothing clipped, and the keyboard alone is enough. Widget titles are not cut off; in narrow widgets the "Open" link moves into the ⋯ menu. |

## M2 — Planner, calendar and reminders

| # | Steps | Expected |
|---|---|---|
| 2.1 | Create a task due this **Friday** (Tasks, inspector **Due**). Open **Planner** on Wednesday (use the date arrows) and drag the task from the Unscheduled tray onto the timeline. Alternatively select it in the tray and press **S**. | A block appears; the task's due date is still Friday and its planned date is Wednesday. |
| 2.2 | Look at Today's Plan (right column) and at Calendar → Week for that week. | The same block appears in both. |
| 2.3 | In the Planner, drag the block to move it and drag its edge to resize it (15-minute steps). Then select it and use ↑/↓ and Shift+↑/↓. | Moves and resizes persist. |
| 2.4 | Calendar → Week: drag the same block to another time. Then go to Home and add the **Itinerary** widget if it isn't there. | The Planner and Home itinerary show the new time. |
| 2.5 | Calendar → **+ Event**: create an event overlapping the block. | The Planner shows a conflict warning on the block. |
| 2.6 | Add blocks beyond the available hours. | An overload indicator shows, with optional suggestions. |
| 2.7 | Tasks: open a task and set it to repeat daily (recurrence editor in the inspector). | Several upcoming occurrences appear as separate tasks. |
| 2.8 | Complete today's occurrence. | Tomorrow's occurrence stays open with its own due date. |
| 2.9 | Edit one occurrence and choose **this occurrence**; then edit and choose **whole series**. | Only that occurrence changes in the first case; future open ones change in the second; completed ones never change. |
| 2.10 | Planner → **Review** tab at the end of the day. | Every unfinished task requires a choice (roll to a date, keep, unplan). Rolling changes only the planned date. Submitting saves a review that stays in history. |
| 2.11 | Planner → **Focus** tab: start, pause, resume and stop a session. Also try the Home **Focus timer** widget. | The timer runs; both controls drive the same session; planned versus actual minutes are shown. |
| 2.12 | Create a reminder two minutes ahead (task inspector **Remind me** → custom, or the Home **Reminders** widget). Wait. | A macOS notification appears; the reminder shows as delivered. |
| 2.13 | Create another reminder two minutes ahead, quit Homebase before it fires, and wait until at least **6 minutes after the reminder time**, then relaunch. | The reminder is flagged as **missed** and stays until acknowledged; at most one summary notification appears. A reminder less than 5 minutes late at relaunch is delivered normally (designed grace period, ADR-036). |
| 2.14 | Settings → Notifications | Reminder notifications can be turned off. The note says reminders fire only while Homebase runs. |
| 2.15 | Calendar: create a weekly event. Edit one occurrence (**This event**), then **This and following**, then delete one occurrence. | Each scope affects only what it says. |
| 2.16 | Switch between Day, Week, Month, Agenda and Upcoming deadlines; toggle Events, Deadlines and Tasks. | The views render, and the toggles hide and show the layers. |
| 2.17 | Drag a task from Deadlines onto a time slot in Day or Week. Then check that mouse clicks still work. Also drag a task row to another list in Tasks, a Kanban card between columns, and a sidebar entry to reorder it. | A time block is created. In Month view it is placed at 09:00 (known behaviour). |
| 2.18 | Calendar → the **More calendar actions** menu at the top right → **Export .ics file…**; save or copy the file. Then use **Import .ics file…** on the same file. | The import reports no duplicates and events are unchanged. If the download does not save a file, use the copy fallback and note it (known risk). |
| 2.19 | Press ⌘K and search an event title. | The event appears and opens in the Calendar. |
| 2.20 | Calendar keyboard: select an event, press Alt+arrows to move it and Alt+Shift+↑/↓ to resize it. | Moves and resizes persist. |
| 2.21 | Dark theme, about 1024 px width, Planner and Calendar. Open an event's detail panel in Day and Week. | Readable and nothing clipped. The panel never covers the header or layer buttons. |
| 2.22 | Quit and relaunch. | Blocks, events, reminders, series and reviews all persist. |

## Retest after run 2 (commit after `ffabfbd`)

Run 2 result: 30 Pass, 4 Fail, 2 Blocked. Retest 1.10, 1.14, 2.13, 2.17 and 2.21. Check 1.2 needs a physical keyboard press of the global shortcut, which app-targeted input cannot send. Check 2.12's banner cannot be seen while the screen is shared (macOS suppresses it); logs confirmed delivery.

## Retest after run 3 (commit after `51ff5d1`)

Run 3: 1.10 and 2.13 passed. Fixed since: 1.14 (itinerary durations no longer run off the edge) and 2.21 (in narrow layouts the event panel stacks above the grid instead of covering it). Retest 1.14 and 2.21.

2.17 needs a **physical mouse or trackpad** (the user, not synthetic input). In run 3, simulated drags started a native drag session that never received its drop, so clicks froze until Escape was pressed. Pointer-based drags (moving and resizing blocks and events) pass. With a real mouse, check:
1. Calendar Week: drag a deadline onto a time slot. A block appears.
2. Tasks: drag a task's handle onto another list.
3. Tasks → Board: drag a card from To do to Doing.
4. Sidebar: drag an entry to a new position.
5. Capture: drop an image file onto the capture form.
After each drag, clicks must still work. Keyboard alternatives exist for 1–3 (calendar panel "Schedule time block", bulk Move, card menu).

## Report template

```
Environment: macOS version, commit (git rev-parse --short HEAD), date
| # | Result (Pass/Fail/Blocked) | Notes / screenshot |
|---|---|---|
| 1.1 | | |
...
Errors shown in the app (exact text):
Terminal errors (if launched from a terminal):
```

Send the completed report back to the development agent. It fixes failures and records results in PROGRESS. The user approves M2 after this check passes.

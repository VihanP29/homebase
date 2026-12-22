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

## M3 — Projects, boards and resources

| # | Steps | Expected |
|---|---|---|
| 3.1 | Projects → **+ Project**. Name it "Siamux", add a description, then save. | A card appears under Active, with abstract art, 0% progress and "No open actions" as its next action. |
| 3.2 | Open the project. On Tasks add "Measure queue latency" (High) and "Document lease expiry". | Both also appear in Tasks under their list, and Overview names the High task as the next action. |
| 3.3 | Milestones: add "Load tests", due in 3 days. Open Calendar Week. | The milestone shows on its day (◆) with the project name. Clicking it opens the project's Milestones. |
| 3.4 | Complete one project task from Tasks (not from the project). | The project's progress and next action update without reloading. |
| 3.5 | Edit → progress mode Milestones, then Manual at 40%. | The card and page show the progress from the chosen mode. |
| 3.6 | Decisions: record a decision. Roadmap: add a phase. | Both persist after you switch tabs. |
| 3.7 | Open any task's detail. Set its project to Siamux and pick milestone "Load tests". | The task appears in the project's Tasks list. |
| 3.8 | Library → add the link `https://Example.com/db#part` titled "Database internals". Add the same link again as `https://example.com/db`. | The second add reports it already exists and opens the first; there is still only one resource. |
| 3.9 | Library → add a file (any small synthetic PDF or image). | It appears as a file resource, and **Save a copy** saves the same file. |
| 3.10 | Siamux → Resources → **+ Link resource**, pick "Database internals". | It shows on the project, and the Library detail lists Siamux. Unlink removes the link only. |
| 3.11 | Capture a URL to the Inbox, open it, then choose **Resource**. | The capture is marked "Saved to the Library", and the resource opens from the link. |
| 3.12 | Archive "Database internals", then restore it. | It leaves the default list and search while archived, and comes back on restore. |
| 3.13 | Archive the project (confirm), then restore it. | While archived it is read-only and absent from search; restoring brings it back with its board. |
| 3.14 | Home → Customize → add Active projects, Next actions, Milestones and Project activity, then Done. | Each shows Siamux data, and completing a task in Next actions updates the project. |
| 3.15 | ⌘K: search "Siamux", "Load tests" and "internals". | Each result opens the project, the milestone's project and the resource. |
| 3.16 | Settings → Backups: back up, archive a resource, then restore the backup. | The resource and its file are back. |
| 3.17 | Quit and relaunch. | Projects, milestones, links and resources persist. |

| 3.18 | Siamux → **Board**. Click **+ Add card** → Sub-board, name it "Reliability", then Add card. | A sub-board card appears. Opening it shows a path starting with Boards and the project, ending at Reliability. Each earlier step links back. |
| 3.19 | In Reliability: **+ Add card** → Task, new task "Add failure-injection test". | The card appears, and the task is in the project's Tasks list and in Tasks. |
| 3.20 | Go back to the Siamux board. **+ Add card** → Task → **Place existing**, pick that task. | The same task now has a card on both boards. |
| 3.21 | Complete the task from its checkbox on one card. Open the other board, then Tasks. | Both cards and the Tasks list show it completed. |
| 3.22 | On the Siamux board select its card and choose **Remove from board**. Then remove a content card (for example a Code snippet). | The task card goes at once with no prompt, since nothing is lost; the task stays in Tasks and on Reliability. The content card asks first, because its content exists only on the board. |
| 3.23 | Drag a card, resize it from a corner, turn **Snap to grid** on and drag again. Use **Zoom in**, **Zoom out** and **Fit**. | Cards move and resize smoothly and snap to the grid when it's on. Clicks still work after each drag. |
| 3.24 | Add a Note, an Image or file (a small synthetic PNG), a Link or resource (from the Library picker), a Code snippet, a Table, a Kanban column and a Decision log. | Each card renders and can be opened in an expanded view. |
| 3.25 | **Add connector** from one card to another, give it a label, then change its style. | An arrow with the label joins the two cards, and it moves with them. |
| 3.26 | Switch the view to **List**. Use **Move up**/**down**/**left**/**right** and **Make … wider** on a card, then switch back to **Canvas**. | The list covers every card, and keyboard moves change the canvas position. |
| 3.27 | Try to move Reliability inside one of its own sub-boards (the board's **Move** control). | Refused with a message; nothing moves. |
| 3.28 | Boards → **New space** "Thesis" with the Software project template → **Create space**. Pin it. | The space opens with template cards, and it is listed under Pinned. The Home **Pinned boards** widget lists it. |
| 3.29 | Capture a note to the Inbox. On a board, **+ Add card** → Inbox capture, place it, then use **Make task** on its card. | The capture becomes a normal task, and the card shows it. |
| 3.30 | Quit and relaunch. Open both boards. | Every card keeps its position, size and connectors, and the pin is kept. |
| 3.31 | Settings → Backups: back up, move a card, then restore. | The card returns to its backed-up position, and the image card still shows its file. |
| 3.32 | Dark theme, a window about 1024 px wide, on a board and the Boards page. | Readable, with nothing clipped and toolbars reachable. |

The 500-card performance check (`#boards/perf`) exists only in development builds (`npm run tauri -- dev`), not in the Verify bundle.

## M4 — Learning, Explore, Free Time and Library

Synthetic data only. Use the Verify build from commit after `3342b0c`.

| # | Steps | Expected |
|---|---|---|
| 4.1 | Learning → **+ Topic** "Distributed consensus". Set its state, interest and next step "Read the Raft paper". | It appears in Learning topics with that state. Nothing on it shows a due date or a streak. |
| 4.2 | **Add to queue** for this topic and two more. Reorder the queue with the keyboard. | The order holds after you switch pages and after quit and relaunch. |
| 4.3 | Open the topic → **Start session**. Wait a minute, set the next step "Resume at log compaction", then **Finish session**. | The session appears in Session history with its minutes. The topic's next step is updated. |
| 4.4 | **Start session** again and choose to resume. | It says it started from "Resume at log compaction". The Home **Continue learning** widget points to this topic. |
| 4.5 | Add a prerequisite topic, then try to make it depend on "Distributed consensus" too. | The second link is refused because it would make a cycle. |
| 4.6 | **+ Path** with the two topics in order. | The path shows both, and its next topic is the first unfinished one. |
| 4.7 | Topic → **Knowledge board** tab. Open the board and add a note card. | The board opens as its own space board, and the note card stays after relaunch. |
| 4.8 | Library → add the link `https://video.example/raft-explained` titled "Raft explained". On the topic, **+ Link resource** and pick it; link it again. | It shows once under Saved resources. Linking twice does not duplicate it. |
| 4.9 | Projects → Siamux (or any project) → Overview → link "Distributed consensus" in the topics panel. | The project shows the topic, and the topic's Projects lists the project. |
| 4.10 | Explore → **+ Add** "Watch the Raft talk", category Video, with the same video link, 25 min. Choose **Keep in Library**. | The item says it is kept in your Library. The Library still has one "Raft explained" resource (no duplicate). |
| 4.11 | Add Explore items "Somi Cafe" (Restaurant), "Walk the riverside path" (Place, 20 min) and "Three-hour epic" (Movie or show, 180 min). Filter by category, **Bookmark** one. | Filters and the bookmark work. No item anywhere shows a due date. |
| 4.12 | Open "Somi Cafe" → **Mark experienced**, then revisit it. | Its history records the experience, and revisiting returns it to saved. |
| 4.13 | On an Explore item choose **Make a task…**, review, and confirm. | A task appears in Tasks with no due date. The Explore item is kept and shows the conversion. |
| 4.14 | Capture a URL to the Inbox. Open it and convert it to **Explore**; capture another and convert it with **Learning topic…**. | Each capture is marked converted, and the new Explore item and topic open from it. |
| 4.15 | Free Time → choose **15–30 min**. | Only items that fit 30 minutes are offered (for example the 20-minute walk, the 25-minute video). The three-hour epic is not offered. Each suggestion says why it was picked. |
| 4.16 | Press **Surprise me**, then **Back to best matches**. Ask for another idea several times. | Another idea never repeats one already shown this session. |
| 4.17 | **Hide** the walk. Quit with ⌘Q and relaunch, then open Free Time with 15–30 min again. | The walk is not offered, and it is not in the Rediscover widget either. It is listed as hidden and can be brought back. |
| 4.18 | Settings → Recommendations: change the frequency, exclude a category, then **Reset recommendation history…** and confirm. | Exclusions apply right away. The reset keeps your hides. Turning recommendations off empties Free Time with an explanation. |
| 4.19 | Library → **+ New collection** "Systems reading". Add "Raft explained" to it, then open the collection. | The collection opens at its own page (`#library/collection/…`) and lists the resource once. |
| 4.20 | In the resource detail, set an estimated time and a stopping point ("Where you stopped"). | The Library shows a **Continue** shelf with this resource. **Continue** opens it, and the Home **Recently accessed** widget lists it. |
| 4.21 | Add an annotation to the resource, then edit and delete it. | Each change sticks, and deleting asks first. |
| 4.22 | Add `https://www.video.example/raft-explained/?utm_source=x` to the Library. Open either copy. | A "Possible duplicates" hint names the other one. **Not a duplicate** removes the hint for good. |
| 4.23 | Open a note → reference "Raft explained" from it. | The note lists the resource, and opening it goes to the Library. |
| 4.24 | On any board, add cards of kind **Learning topic**, **Explore item** and **Collection**. Archive the topic. | Each card shows its live title and status and opens its page. The archived topic's card shows as archived. |
| 4.25 | Home → Customize: add **Learning queue**, **Continue learning**, **Saved places**, **Rediscover** and **Recently accessed**, then Done. | Each shows the data from the steps above, with empty states where nothing applies. |
| 4.26 | Settings → Backups: back up, archive the "Somi Cafe" Explore item, then restore the backup. Also check dark theme and a 1024 px window on Learning, Explore and Free Time. | After the restore, "Somi Cafe" is active again. Pages stay readable at that width in both themes. |

## M5 — Journal, timeline, Weekly Reset, goals and habits

Use made-up text only. For privacy checks, use the made-up phrase **pelican-midnight** in journal bodies and private titles; it must never appear outside the Journal.

| # | Steps | Expected |
|---|---|---|
| 5.1 | Settings → turn **Record activity** on. Complete a task, save a link in Library, then open **Timeline** → **Today**. | The completed task and the saved resource appear under today, newest first. Each opens its original item. |
| 5.2 | Settings → **Activity and timeline**: turn off **Saved resource**, save. Save another link, then reopen Timeline. | The second resource does not appear; earlier events are still there. Turn the kind back on afterwards. |
| 5.3 | Timeline: use the kind tabs, **Search the timeline**, and the project/area filters; switch **This week** and **This month**, and use ‹ › to move periods. | Counts and rows match each filter. **Clear filters** restores everything. |
| 5.4 | Timeline: **Add an entry** "Visited the library" (private), then open its row menu: **Edit…**, **Hide**, then **Show hidden** and **Unhide**. Then **Delete…**. | Edit saves. A hidden row leaves the default view and returns with Unhide. Delete asks for confirmation first. |
| 5.5 | Timeline side panel: click a day on the heatmap. | The timeline jumps to that day. Busier days are darker. |
| 5.6 | Timeline → **Export…**: choose CSV, tick the confirmation, export. Repeat with JSON. Open the files. | Export stays disabled until the box is ticked. Files contain the events; the private manual entry shows as "Private entry" with no note; no journal text appears. |
| 5.7 | Home → Customize: add **Journal** and **Recent activity**. In the Journal widget, click Write. | The widget shows today's prompt (no entry text). Write opens a new entry for today. Recent activity shows the timeline events without private text. |
| 5.8 | Journal → **+ Entry**: type "pelican-midnight thoughts" in the body, use the toolbar (bold, list) and **Preview**, set mood and energy, add a tag, keep **Private** on, save. | The entry appears on today in the Entries list and the month calendar count. Preview shows the formatting. |
| 5.9 | In the entry: **Attach image or file** (a synthetic PNG), **Link** an existing task, then quit (⌘Q) and relaunch. | The image and the task link are still there; the link opens the task. |
| 5.10 | ⌘K: search **pelican**, then search **Journal entry**. Open Timeline → Today. | Searching "pelican" finds nothing from the journal. The entry is found only as "Journal entry · <date>". The timeline shows "Journal entry" with no text. |
| 5.11 | Journal → **Search your journal**: search **pelican**. | The private entry is found inside the Journal. |
| 5.12 | In the entry: **Insert day’s activity**. Then turn **Record activity** off in Settings and try again on a new entry. | The first inserts today's events as text you can edit; the second inserts nothing or says activity isn't recorded. |
| 5.13 | Journal → **Templates** → **+ Template**: create "Evening check-in", then **Write from template**, then delete the template. | The new entry starts with the template text. Deleting the template keeps entries written from it. |
| 5.14 | In an entry: **Archive**, try to edit, then **Restore**. Then **Delete…** → **Delete permanently**. | Archived entries are read-only. Delete asks first; afterwards the entry is gone from the Journal and the timeline keeps only "Journal entry" (or "Deleted item"). |
| 5.15 | Open the same entry in two windows (or edit, then change it elsewhere and come back). | A notice says it changed elsewhere; nothing is silently overwritten. |
| 5.16 | Goals → **+ Add** → Goal: "Run a 10k", category Health, target 10 km, now at 2. Then **Update** progress to 5. | The goal shows 50%. It survives quit and relaunch. |
| 5.17 | Open the goal → **Link** a project and two tasks; switch progress to linked. Complete one task in Tasks. | Linked progress shows 50% and updates without a reload. Unlinking removes only the link. |
| 5.18 | Goal → **Mark reached**. Open Timeline → Today. | The goal shows as reached; the timeline shows "Goal reached" once. |
| 5.19 | Goals → Habits → **+ Add** → Habit: "Stretch", daily, reminder 2 minutes from now. Leave Homebase open. | A reminder appears in Reminders (and as a notification) at that time. Logging today before then removes it. |
| 5.20 | Habit: check off today in **This week**, then uncheck and recheck. | Each click toggles today; the count never doubles. |
| 5.21 | Habit: **Pause**, look at the week and **History** heatmap, try to check off today, then **Resume**. | Paused days show as paused, never as missed. Check-off is unavailable while paused. After Resume, earlier check-offs are all still there and **Pauses** lists the pause. |
| 5.22 | Create "Gym" with **On these days** Mon/Wed/Fri, and "Read" with a weekly target of 3; turn **Show streak** on for one only. | Rest days aren't asked for. Only the opted-in habit shows a streak; no failure wording anywhere. |
| 5.23 | Home → Customize: add **Goals** and **Habits today**. Check off a habit from Home. | The Goals page updates at once. |
| 5.24 | Open **Weekly Reset**. Look at the stat cards and each section (responsibilities, projects, learning, personal life, Inbox). | The draft shows this week's real data. M6 also shows spending, budgets, bills and shopping needs. A private capture shows only "Private capture". |
| 5.25 | Click **Skip** on Learning and Inbox, then **Include** on Inbox again. | Skipped sections collapse; included ones return. |
| 5.26 | **Find a priority**: add an unfinished task and a project as priorities; **Add a highlight** "Kept up with gym". In a section, plan a task for next Monday and **Archive** an Inbox capture. | Priorities and the highlight are listed. The task's planned date changes in Tasks; the capture leaves the Inbox. |
| 5.27 | Write a **Reflection** with **pelican-midnight**, leave it out of the review, and save it to the Journal. Then **Save Review**. | The review becomes read-only. The Journal has a private "Weekly reflection" entry; ⌘K for "pelican" finds nothing. |
| 5.28 | After saving, rename or complete the priority task in Tasks, then reopen the review from **Past reviews**. | The saved review still shows the original title and numbers. |
| 5.29 | ⌘K: search **Weekly Reset**. | The completed review is found and opens. Drafts are not. |
| 5.30 | Complete a review for last week too (**Review last week instead**), then **Compare selected** in History. | The comparison shows the change in each stat and the priorities carried over. |
| 5.31 | Planner → end-of-day review. Home → Customize: add **Weekly objectives**. Quit and relaunch. | The review shows **Today at a glance** (completed tasks, focus planned vs actual, journal count only). The widget lists this week's priorities and lets you check them off. Everything survives the relaunch. |

## M6 — Everyday life and utilities

Use an isolated Verify bundle and synthetic records only. Leave permission prompts untouched. All automated weather cases use fixtures. Keep network access off during verification. Leave live provider verification for a separate opt-in session.

| Check | Action | Expected |
|---|---|---|
| 6.1 | Open Finance in Settings. Choose USD and enable Hide amounts on Home. Restart. | Both preferences persist. Weather starts off in a new profile. |
| 6.2 | Set a whole-month USD budget of 200.00. Add expenses 0.10 and 0.20, income 50.00, and an expense of JPY 1500. | Weekly and monthly views separate currencies. USD spending is 0.30, net 49.70, budget left 199.70. JPY rejects fractional yen. |
| 6.3 | Add an expense category and a category budget. Edit a transaction to use it, then archive and restore it. | The category and whole-month balances follow the same transaction. Duplicate budgets are refused. |
| 6.4 | Create a monthly bill due Jan 31 and a yearly subscription of USD 120. Mark the bill paid. | One expense and payment appear. The due day returns to 31 after February. The subscription shows 10.00 monthly. |
| 6.5 | Create a savings goal, contribute up to the target, edit a contribution and add a planned purchase linked to Shopping. | Savings reflect history. The plan retains its link. Timeline uses a generic savings label when recording is enabled. |
| 6.6 | Preview a synthetic CSV with remapped headers, a duplicate, a quoted description and an invalid date. Cancel, then confirm and preview again. | Cancel writes nothing. Only valid new rows import. The next preview flags earlier rows. |
| 6.7 | Select an export range, cancel, then confirm. Inspect the CSV text and download. | Explicit confirmation is required. Dates are bounded, quotes and newlines survive and formula-like text is escaped. |
| 6.8 | Add all six finance widgets. Reveal one, then hide it. Change a transaction. | Each starts masked. Only the selected widget reveals values. The figures follow Finance. |
| 6.9 | In Shopping, quick-add an item and edit quantity, unit, estimate, URL, category, store, priority and notes. Move, reorder, skip, archive and restore. | Each field and collection survives restart. Invalid URLs and quantities are refused. |
| 6.10 | Mark an item purchased with an actual price. Close the expense prompt. Check Finance, then return and select Record expense. | No automatic expense. Confirmation adds one linked expense, visible in the budget. Reopening or retrying cannot duplicate it. |
| 6.11 | Restock the item and purchase it again. Undo a purchase. Inspect Purchases and check off a different item from the Home widget. | History distinguishes purchases and preserves the confirmed expense. A widget check creates no expense. |
| 6.12 | Add wishlist and future items. With aged synthetic examples, exercise keep, snooze and dismiss. | Only eligible items resurface. Dismissal leaves the saved item intact. |
| 6.13 | Convert Inbox text to Shopping. Repeat with a private capture and supply a public name. Archive and restore the converted capture. | The link opens the item. Private source text stays out of Shopping and search. Restore returns it to Converted. |
| 6.14 | Search for transaction descriptions, bill names, shopping stores and a unique numeric amount. Open the matching results. | Links open the correct records. Amounts alone yield no match. Activity and timeline exports omit amounts. |
| 6.15 | Inspect Weekly Reset with needs, bills, budgets and expenses. Skip and restore sections. Complete the review, then edit current items. | Needs and money follow live data while drafting. Completed reviews stay frozen. Older reviews remain readable. |
| 6.16 | Add Weather with the preference off. Inspect Settings and the disclosure. | No forecast request, search or system location prompt. The widget links to Settings. |
| 6.17 | With a synthetic cached weather fixture, inspect current, hourly and weekly readings in both units. Simulate an offline refresh with the fake provider. | Attribution and update time remain visible. Offline data stays available with a stale marker. No real HTTP is used. |
| 6.18 | In the fake-provider tests, change the place or disable the preference during a refresh. | A moved location clears the cache. Late results are discarded. Disabled weather has no scheduled fetch. |
| 6.19 | Customize World clocks with UTC and Asia/Tokyo. Add an event, trip and Feb 29 birthday with chosen zones. | Times use each zone. Birthdays show the next 60 days and use Feb 28 in common years. |
| 6.20 | Add two synthetic images, change captions and order, switch grid and rotation, and run attachment cleanup. | Images remain managed and readable. Order and captions persist. |
| 6.21 | Create, edit and reorder quick links using example.invalid. Try a file URL. Inspect an existing v1 widget and import its links. | Only HTTP(S) is accepted. Existing links remain readable before import. Do not navigate externally during offline checks. |
| 6.22 | Select a private note, reveal and edit it, then reopen Home. Filter Custom list by area, list, tag, due window and priority. Add a board shortcut. | The private note is masked again. Changes appear in Notes and Tasks. Shortcuts open the chosen boards. |
| 6.23 | Save and reopen a dashboard with M6 widgets at both widths. Backup, edit and restore a synthetic profile. | Layout, links, managed images, hidden amounts and weekly history survive. Settings and visible views reconcile after restore. |

## M7 — Recovery and portable export

Use a separate Verify identifier and synthetic data. Keep weather disabled.

| Check | Action | Expected |
|---|---|---|
| 7.1 | Create a task. In Settings, preview Tasks and save the portable export. Inspect both JSON files. | Counts match the active tasks. The task has a stable ID. Both files use version 1. |
| 7.2 | Include Journal or Financial transactions and preview. Then approve the sensitive scope and save. | Saving is disabled until approval. Changing the selection resets approval. Only selected scopes appear in the output. |
| 7.3 | Back up a synthetic profile, change a setting, then restore from Settings. | The original setting returns and a pre-restore backup appears. |
| 7.4 | Use synthetic backup copies to omit or duplicate a manifest entry. Attempt restore. | Restore rejects the inconsistent manifest and keeps the active database intact. An explicitly missing file remains recoverable as a partial backup. |
| 7.5 | Attach a synthetic file to an active task or journal entry. Enable attached files, preview, then confirm and export. | The consent checkbox is required. Preview reports unique files and bytes. The export contains one manifest entry per file and links only to exported records. |
| 7.6 | Use a synthetic profile with a linked task and journal entry. Export Tasks alone, then Tasks and Journal. | The first export hides the journal link. The second includes it. Corrupt or missing selected files prevent publication. |
| 7.7 | In Calendar, connect a synthetic read-only source from an ICS snapshot. Refresh the same event UID with a changed time. Import a malformed update, then disable the source. | The event stays read-only and keeps its ID. Calendar and Planner show the updated time. The failed refresh preserves the last good view. Disable hides only the source events. |
| 7.8 | Capture a synthetic web link from Chrome or the macOS Share provider. Discard one review and save another. | Opening the review changes no records. The approved review saves one Inbox capture. |
| 7.9 | Import a synthetic local file and explicitly paste synthetic text into Capture. | Text and attachment previews match the chosen input and persist offline. |
| 7.10 | Enable the menu bar option. Close the main window, reopen via the menu bar or Dock, then quit. | Closing hides the window only while the menu is active. Reopening keeps the profile. Quit terminates the app. |
| 7.11 | Use keyboard navigation across Home, Inbox, a lazy workspace and Settings. Test at minimum and normal width in dark appearance. | Skip to workspace and route focus work. The sidebar scrolls to reach all workspaces. Input labels and controls appear in the macOS accessibility tree. |
| 7.12 | In the Library add an example GitHub pull request URL. Open its inspector. | The inspector describes the pull request and offers repository, issues and pull requests links. An unrelated host has no GitHub shortcuts. |
| 7.13 | Enable AI tag suggestions for the session and ask for tags on a synthetic standard capture. Repeat on a private capture and after disabling. | The action stays unavailable for private captures or while disabled. A missing local model leaves manual tagging usable. A suggestion is applied only through the normal Add tags form. |
| 7.14 | Add a synthetic journal entry dated more than a month ago, choose Allow rediscovery, then revoke it. | The entry appears by date, with no title or excerpt. Revoking selection removes it from discovery. |
| 7.15 | Open a clean signed Verify copy, save a synthetic record, quit, move the bundle out of the launch location and start a fresh copy with the same identifier. | The record remains. Removing an app bundle leaves its Application Support profile available to another copy with the same identifier. |

## M4 parallel tracks (for an orchestrating tester)

Each track runs in its **own app copy with its own data**, so tracks never share state. A track first adds the seed data it needs, made up as below. Checks inside a track run in order; tracks are independent.

| Track | App copy (bundle id · name) | Seed first | Checks |
|---|---|---|---|
| A Learning | `app.homebase.verify-a` · Homebase Verify A | — | 4.1–4.9 (4.8 adds the video link; 4.9 creates a project "Siamux" first if none exists) |
| B Explore and Library | `app.homebase.verify-b` · Homebase Verify B | Library link `https://video.example/raft-explained` titled "Raft explained" | 4.10–4.13, 4.19–4.23 |
| C Free Time | `app.homebase.verify-c` · Homebase Verify C | Explore items from 4.11 ("Somi Cafe", "Walk the riverside path" 20 min, "Three-hour epic" 180 min) plus "Watch the Raft talk" (Video, 25 min) | 4.15–4.18 |
| D Cross-module | `app.homebase.verify-d` · Homebase Verify D | One topic, one Explore item, one collection with one resource, one note | 4.14, 4.24, 4.25, 4.26 |

Build the copies **one at a time** (parallel builds share `src-tauri/target` and clobber each other), copying each out before the next build:

```sh
mkdir -p "$TMPDIR/homebase-verify"
for t in a b c d; do
  T=$(echo $t | tr a-z A-Z)
  npm run tauri -- build --bundles app --config "{\"identifier\":\"app.homebase.verify-$t\",\"productName\":\"Homebase Verify $T\"}"
  ditto "src-tauri/target/release/bundle/macos/Homebase Verify $T.app" "$TMPDIR/homebase-verify/Homebase Verify $T.app"
done
```

Each copy keeps its data in `~/Library/Application Support/app.homebase.verify-<t>`. Never delete these folders or `app.homebase.verify`. Only one copy can own the ⌘⇧Space shortcut; a shortcut warning in tracks B–D is expected and is not a failure. When a check says quit and relaunch, quit only that track's copy.

## Retest after M4 run 1 (commit after `018ea32`)

Run 1 (`018ea32`): 24 Pass, 2 Fail. Fixed in `1302ebc`. Rerun in a fresh copy (any track bundle id works):

| # | Recheck |
|---|---|
| 4.5 | The refused circular prerequisite now says "That link isn’t possible: a topic can’t build on itself or on a topic that builds on it." (the generic "Check the entered values" text was a bug that hid **every** field-specific message in the app). |
| 4.14 | After converting a capture with **Learning topic…**, the capture says "Turned into a learning topic." with an **Open “…”** link that opens the topic. |
| 4.15 | An item with no duration (e.g. "Somi Cafe") may still appear for 15–30 min, ranked below items known to fit, and its reason starts "no time estimate yet, so check it fits a 30-minute break". |

 (commit after `ffabfbd`)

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

## Retest after M3 run 1 (commit after `bce2d64`)

Run 1 covered 3.1–3.25: 27 Pass and 5 Fail were reported, but the rows for 3.26–3.32 did not come through, so run those in full.
- **3.13 fixed:** an archived project's Tasks tab no longer allows completing tasks.
- **3.15 fixed:** a milestone search result opens its project's Milestones tab.
- **3.22:** the checklist was wrong; the row is corrected.
- **3.23:** a card could stop dragging after a resize; this is fixed. Retest 3.23 after resizing a card first. A physical-mouse check by the user is still wanted.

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

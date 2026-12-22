# Homebase — Design system and interaction specification

**Status** — Home redesign proposal paused for review. The [rendered Home prototype](prototypes/home-dashboard-prototype.png) uses synthetic records with existing widgets. The other workspaces retain their current presentation. The [product brief](PROJECT_BRIEF.md) governs functionality.

## Proposed Home direction

The [neutral Home mockup](references/home_dashboard_mock_image.png) sets the order of attention. The [Customize mockup](references/dashboard_customization_mock_image.png) supplies the edit canvas and picker. The [Milanote reference](references/milanote_user_reference.webp) supplies the spatial grouping, aligned edges and varying card sizes. The [warm alternative](references/home_dashboard_warm_alternative_mock_image.png) informs the warmth of the neutral surfaces. Use a flat canvas in view mode and a quiet dot grid in Customize and on spatial boards.

At 1440 × 900, a 208px sidebar and 58px toolbar frame the canvas. A compact greeting and date sit opposite Customize and Capture. Today’s Focus spans five of the twelve columns and Today’s Itinerary spans four. Active Projects and Continue Learning sit below them. Weather, Quick Capture and Rediscover share the three-column context lane. The proposed compact arrangement uses the existing six-column grid and narrow windows stack cards. These are starter placements that the user can rearrange.

| Purpose | Home treatment |
|---|---|
| Responsibilities | Checkboxes, separate Due and Plan labels, scheduled times and today’s progress. The itinerary distinguishes events and work blocks by fill and outline. |
| Projects | Cover thumbnail, next action and progress based on the project’s selected tracking mode. |
| Learning | Stopping point and a Resume action per topic. Progress stays optional. |
| Personal interests | A saved item with type and duration, plus Snooze and Dismiss. Keep the tone low-pressure. |
| Utilities | Weather leads with the current reading and update time. Capture gives the quickest path to Inbox. Finance can use a similarly compact card and retains amount masking. |

The preview uses `#F6F6F2` canvas, `#EFEFEA` sidebar, `#FFFEFA` cards, `#262A25` text, `#60675E` muted text, and `#385B46` action green. The theme also defines dark equivalents. Widget icons use tint families for task sage, itinerary lilac, project green, learning blue and discovery sand. Keep tint local to icons and meaningful rows, with text labels for state and category. Use a native system font, 11–12px metadata, 13–14px body and controls, 15px widget titles, 27–38px Home greeting, and 12–13px card radii. The existing grid retains its 12px gutter and 32px row unit.

### Implementation plan after the pause

1. **Review Home.** Run `npm run dev` and open `/src/dev/home-prototype.html` on the local Vite server. Add `?theme=dark` for the dark variant. The separate preview mounts the app shell, dashboard grid, widget registry and picker. The mock command adapter uses memory for synthetic writes and resets on reload. Native services and complete workspace operations require the desktop app.
2. **Integrate the approved Home design.** Promote the scoped preview tokens and widget frame into the shared primitives. Apply the approved composition to fresh Home layouts. Keep existing layouts, preferences, widget configurations, revisions, typed commands and SQLite storage compatible. Verify real workflows in an isolated Tauri profile, including restart, keyboard and pointer arrangement, shared data updates, privacy, empty and offline states, contrast and VoiceOver.
3. **Extend in approved slices.** Carry the shell, typography, rows, menus and inspector patterns into Tasks, Planner, Calendar and Inbox. Then apply cover cards and spatial board treatments to Projects and Boards. Use stopping points in Learning and Library, visual browsing in Explore and Free Time, quiet reading and writing in Journal, Notes, Timeline and Weekly Reset, and compact rows and charts in Goals, Finances, Shopping and Settings. Carry the controls into Search and native Quick Capture. Verify each workflow with the underlying implementation before visual rollout.

## 1. Design intent

A calm, spatial personal operating system: the visual freedom of Milanote, the interactive compactness of native widgets, the clarity of Things 3 and the focused workspaces of Linear. The app should feel lived-in but not cluttered. The canvas is the corkboard: movable cards, grouping, nested boards and connectors. No faux pins, torn paper, handwriting or heavy textures by default. Avoid decorative hero banners occupying productive space, oversize headings, excessive gradients, and repetitive identical cards.

## 2. Tokens (starting proposal)

Implement semantic CSS variables and map components to them. Verify contrast in both themes; pastel fills are backgrounds, not low-contrast text.

| Token | Light | Dark |
|---|---|---|
| canvas | #F4F3F0 | #191B1E |
| sidebar | #EFEEEB | #202226 |
| surface | #FFFFFF | #25282C |
| surface-muted | #F7F7F5 | #2C3035 |
| text | #232629 | #EEF0F2 |
| text-muted | #64686D | #B2B6BD |
| border | #DEDFDB | #40454B |
| accent | #386B58 | #9AC6AE |
| on-accent | #FFFFFF | #191B1E |
| danger | #B53839 | #FFABAB |
| warning | #94600D | #E6BF76 |
| focus | #386B9C | #98C6FF |

Pair on-accent with accent (6.15:1 light, 9.09:1 dark). White on dark-theme accent yields only 1.90:1. Use primary text for tinted labels because muted text on the classes tint measures 4.48:1. Verify control boundaries separately from decorative borders.

Category palette (light tints): classes #E9E3F6; personal #F7E6DB; career #E1EAF7; projects #E1EDE3; learning #E4EDF2; life admin #F4EBD4. Dark mode uses darker corresponding fills with high-contrast text. User-customizable labels/icons; never use color as the only distinction.

Typography: native system sans stack (SF where available); 12px metadata, 13–14px body, 15–16px widget title, 20–24px workspace heading, 28–32px greeting when used. Line height 1.4–1.6; tabular numerals for dates, times, money. Avoid font dependencies. Spacing scale 4/8/12/16/20/24/32. Radius 8–12px cards, 6–8px controls, full pills only for compact status/filter chips. Subtle one-pixel borders, minimal shadow, stronger elevation for overlays. Animations 120–220ms with reduced-motion option. Icons consistent 16–20px, with labels or accessible names.

## 3. Desktop shell and navigation

- Native title bar conventions, sidebar ~200–224px with collapsed rail, central content region, optional detail inspector ~320–380px. Test 1024px-wide compact mode and 1440px+ full workspace; don't hardcode screen dimensions. Overflow scrolls in workspace, not whole chrome.
- Navigation groups: Home, Inbox, Tasks, Planner/Calendar, Projects, Learning/Explore/Free Time/Library, Journal/Timeline/Weekly Reset, Finances/Shopping/Goals & Habits, Settings. Give Planner and Calendar distinct routes. Collapse lower-frequency groups. Persist user order, custom spaces and board pins. Highlight the active route even where reference art shows a different selection (e.g. Inbox in dashboard customization). At compact widths use a collapsible rail and overlay inspector with focus return.
- Global search/command palette available everywhere. Use configurable Cmd+K inside app; global capture shortcut configurable and conflict-aware. Standard back/forward and breadcrumbs inside nested boards. No destructive action on accidental click.
- Toolbar patterns: workspace title, focused view tabs, compact filters, primary creation action, overflow actions. Persist user-selected view when appropriate.

## 4. Component primitives

Button (primary, secondary, ghost, danger), icon button, checkbox, radio, input, date/time picker, select/combobox, search field, chip/tag, tooltip, progress bar/ring, tab, segmented control, card, context menu, popover, drawer/inspector, modal, empty/error state, toast, list row, timeline, chart, calendar cell, drag handle, file/link preview, skeleton. Use accessible primitives; avoid building complex controls from scratch. Define disabled, focus-visible, hover, pressed, saving, error, loading and reduced-motion states. All destructive operations with appropriate undo or confirmation.

## 5. Widget anatomy and behaviors

```text
┌─────────────────────────────────────┐
│ icon  Widget title   +  …  expand    │
│ optional filter or summary           │
│                                     │
│ live content / inline actions        │
│                                     │
│ optional footer / last updated       │
└─────────────────────────────────────┘
```

Default view = interact with content; edit layout via dedicated edit mode or drag handle. Dragging a widget must never accidentally complete a task. Keyboard move/resize alternatives. Snap grid with min/max dimensions; no overlap; adapt layout on narrower windows without destroying saved large-window positions. Show only useful content at compact size. Overflow opens expanded workspace, not clipped text. Widget menu: configure filters, resize, pin, duplicate view, reset, remove widget (not data). Support empty state with creation action; failed network shows cached content/time or explicit unavailable; never fake live data. Sensitive widgets can hide previews/amounts.

Widget library ([brief](PROJECT_BRIEF.md) §§4, 19, 21, including configurable variants): priority tasks, weekly objectives, active projects, project activity, learning queue, recently accessed resources, personal reminders, saved places and activities, random resources, monthly spending, remaining budget, savings progress, category breakdown, subscriptions, custom filtered lists, Today focus, area/list tasks, deadlines, itinerary, calendar, next project action, project milestones, learning resume, resource queue, free-time recommendation, rediscovery, inbox quick capture, journal, activity, weekly reset, habit, goal, weather, budget, bills, shopping, countdown, clocks, quick links, note, image, board shortcut, focus timer.

In Customize, keep a draft across gestures. Done commits the full layout with a revision check. Cancel restores the original. Preserve drafts on errors and ask before discarding unsaved changes. Share each widget configuration across breakpoints, with separate geometry.

## 6. Workspace specifications and reference map

References can be screen-specific or concept panels; review corresponding PNGs under `references/`. If no dedicated image exists, use the shared design system and related screen. Do not copy stale example dates or invented personal details into production.

| Screen | Primary composition and interactive requirements |
|---|---|
| Home | Personalized bento grid; today's tasks and itinerary dominant, active projects, learning resume, quick capture, weather/finance small. Edit-layout toggle, widget picker. |
| Tasks | Filter bar (Today/Upcoming/All/Board), grouped area/list cards, per-class collapsible sections, due vs planned labels, focus widget, task detail inspector. Inline create, complete, reorder, schedule, move, bulk actions. |
| Planner | Day/week toolbar; unscheduled task tray, vertical hour grid, calendar commitments, drag tasks into gaps, resize blocks, conflict markers, actual vs planned and end-of-day review. Keyboard schedule dialog alternative. |
| Calendar | Month/week/day/agenda, event and deadline distinction, category filters, event detail inspector, create/edit recurrence. |
| Inbox | Quick capture bar, compact unclassified queue, preview/metadata status, route to task/project/topic/resource/explore/shopping/journal, archive, bulk classify. |
| Quick Capture | Floating compact command-style window, type/paste/drop, optional destination, Enter save, Esc close, clear success/error, no blocking network lookup. |
| Projects | Card/list overview with active/planned/on-hold/completed filters, cover art, next action, meaningful progress, milestones, last activity. |
| Project board | Pan/zoom dotted canvas, sidebar/breadcrumb, tool palette (note/task/link/image/sub-board/connector), live task widget, Kanban columns, architecture sketch, milestone card, decisions, collection and topic references, inspector, minimap optional. No mandatory fixed grid. |
| Learning | Topic cards, queue, continue card with last session/next step, paths and prerequisites, optional progress. Topic detail with notes/questions/resources/session history. |
| Library | Search, collections, tags, media-type filters, thumbnail cards or list, source and duration, consumption state, project/topic links, open externally. |
| Explore | Visual collections for books, places, hobbies, media, ideas. Save/dismiss/archive/experienced, no red overdue labels, optional location/cost/duration. |
| Free Time | Available time, energy, activity type and optional context controls; small curated suggestion cards with explanation, Start / Another / Snooze / Hide; calm empty state. |
| Rediscovery | Aged saved content cards, why shown, last accessed, category filters, revisit, snooze, dismiss. Also a small home widget. |
| Journal | Date sidebar/list, quiet writing area, Markdown editor, optional mood/energy, attachments, privacy toggle and explicit links. |
| Timeline | Chronological grouped event cards, filters by area/type/date, search, optional heatmap, links to origins; no passive surveillance. |
| Weekly Reset | Stepper or checklist (tasks/projects/learning/life/finance/inbox), current summaries, review/resolve actions, upcoming priorities and optional reflection; draft saved, completed history. |
| Finance | Month selector, budget vs actual, category chart, transactions, subscriptions/upcoming bills, savings goals, hide amount control. Manual entry and CSV preview. |
| Shopping | Grocery/essentials/wishlist tabs, quantity and cost, link previews, purchased history, confirm optional expense creation. |
| Goals & Habits | Long-term goals with linked actions, flexible habit calendar/heatmap, pause, no mandatory streaks. |
| Settings | Layout/theme, shortcuts, privacy, integrations, data/export/backup, notifications; explicit network opt-in. |

## 7. Task row and inspector

Task row: checkbox + title + optional small area/list color marker + due/plan date + priority flag + overflow. Drag handle appears on hover or edit mode. Completed items subdued with optional strike-through but still readable. Due date and planned work date separately labeled; overdue only applies to actual deadline. Click title opens inspector; checkbox completes without navigation. Inspector: title, status, description, list/project/topic links, dates, priority, estimates, dependencies, subtasks, links/attachments, recurrence, activity. Save inline with explicit failure state. No unnecessary field prompts on quick creation.

## 8. Spatial canvas interaction rules

- Pan with space+drag or trackpad gesture; zoom around cursor, reset/fit controls; stable item coordinates. Drag via header or selected body, not embedded controls. Multi-select, group, duplicate placements, align, snap, resize. Keyboard move with arrows and escape to exit selection. Context menu supports non-pointer equivalents.
- Nested board cards show title, item count, optional preview; open with clear affordance, back/breadcrumb restores parent position. Avoid infinite nesting/cycles.
- Connectors anchor to board items, optional labels, delete with placement. Live entities use same visual status/updates as central workspace. Remove placement vs delete actual entity are distinct actions.
- Board blank state includes starter templates: software project, learning topic, inspiration, custom. Templates create placements/config only and avoid unnecessary demo tasks.

## 9. Accessibility and UX quality gates

WCAG 2.2 AA as target: meaningful labels, focus order, visible keyboard focus, contrast, non-color status, accessible dialogs, chart summaries, reduced motion, no keyboard traps; provide keyboard/list alternatives to drag/pan/zoom. Prefer 32–40px desktop control hit areas with sufficient spacing. Ensure browser/webview zoom and text scaling work. Test screen reader basics on macOS. Empty states describe next action. Offline/error states preserve user input and offer retry. Loading skeletons only where useful. Date, time, currency and locale formatting consistent. Confirmation for deletion/restore/import, undo for safe reversible actions.

## 10. Visual implementation workflow

1. In M0 build tokens, the shell and Settings. Use the Tasks reference for density and the neutral Home reference for hierarchy. Exercise the widget registry with two views of one real preference in a clearly labeled development gallery. Keep synthetic fixtures and unfinished routes out of release builds.
2. In M1 integrate Home and the task widget with real task commands using synthetic test records. Distinguish task Kanban from the M3 freeform board.
3. Validate visually at representative window widths, dark mode, keyboard-only, empty/loaded/error states.
4. Capture screenshots of actual app against mockups, log discrepancies and decisions.
5. Reuse primitives and widget registry; do not create ad-hoc palettes per screen.
6. Add new feature screens only with real data/interactions or visibly labeled prototype placeholders; never mark visual-only work complete.

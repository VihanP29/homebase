# Homebase — Personal Operating System
## Master Product & Development Specification v2.0

**Platform:** Local-first desktop application  
**Primary target:** macOS  
**Design inspiration:** Milanote, macOS Widgets, Things 3, Linear  
**Product name:** Homebase (working title)

---

## 1. Product vision

Homebase is a personal operating system that serves as a centralized landing page for the user's digital and physical life.

It combines productivity, personal organization, knowledge management, planning, exploration, reflection and everyday logistics into a single interconnected application.

The objective is not simply to consolidate existing productivity tools. It is to create a workspace that helps the user remember, organize, prioritize, discover and revisit everything relevant to their life.

The application should naturally become the first thing the user opens when starting their computer and remain useful throughout the day.

### Core product principles

- Local-first, private and usable offline.
- Minimalist, visually engaging, widget-driven interface.
- Information should be easy to capture and effortless to revisit.
- Responsibilities and personal curiosity must remain distinct.
- Information should be interconnected rather than duplicated.
- Users should be able to interact directly with dashboard widgets.
- Customization should be powerful without requiring extensive setup.
- The application should reduce cognitive load rather than create another obligation.
- Personal interests should never be unnecessarily gamified or treated as overdue responsibilities.
- Historical information should remain accessible and searchable.

---

## 2. Visual design and user experience

### Design direction

Combine Milanote's spatial organization with the functionality of native desktop widgets and the refinement of modern productivity software.

The corkboard aesthetic should come from arranging, grouping and interacting with information spatially, rather than imitating physical paper.

### Visual requirements

- Warm off-white or neutral gray canvas.
- Optional subtle dotted-grid background.
- Clean typography and consistent spacing.
- Rounded rectangular widgets.
- Muted pastel category colors.
- Minimal borders and soft shadows.
- Collapsible sidebar.
- Light and dark modes.
- Optional abstract artwork and user-selected images.
- Smooth, purposeful animations.
- Desktop-first layout with responsive window resizing.
- Minimal visual clutter.
- No excessive paper textures, decorative pins or handwritten fonts.

### Three levels of interaction

**Level 1 — Dashboard widgets**

Small, interactive representations of information that support quick actions.

**Level 2 — Dedicated workspaces**

Expanded interfaces for managing tasks, projects, learning and other application modules.

**Level 3 — Spatial boards**

Customizable visual canvases containing widgets, documents, resources, notes, images and nested boards.

---

## 3. Application navigation

Primary workspaces:

| Workspace | Purpose |
|---|---|
| Home | Central daily dashboard |
| Inbox | Uncategorized captures |
| Tasks | Responsibilities and actions |
| Planner | Daily scheduling and time blocking |
| Projects | Active and future projects |
| Learning | Knowledge and skill development |
| Explore | Personal interests and curiosity |
| Free Time | Contextual activity discovery |
| Library | Saved digital resources |
| Calendar | Events and deadlines |
| Journal | Thoughts and reflections |
| Timeline | Personal activity history |
| Weekly Reset | Cross-module review and planning |
| Finances | Budgets and expenses |
| Shopping | Purchases and wishlists |
| Settings | Application customization |

Users can create custom spaces, reorder navigation items and pin frequently accessed boards.

Secondary workspaces may be grouped under expandable navigation sections to prevent sidebar overcrowding.

---

## 4. Customizable home dashboard

The dashboard acts as a central overview of the user's life.

### Available widgets

**Productivity**
- Today's tasks.
- Categorized task lists.
- Upcoming deadlines.
- Priority tasks.
- Weekly objectives.
- Daily itinerary.
- Calendar.
- Focus timer.

**Projects and learning**
- Active projects.
- Project milestones.
- Next project actions.
- Continue learning.
- Learning queue.
- Recently accessed resources.
- Project activity.

**Personal life**
- Weather.
- Journal.
- Shopping list.
- Budget snapshot.
- Upcoming bills.
- Personal reminders.
- Habit tracker.
- Saved places and activities.

**Discovery and reflection**
- Free-time recommendations.
- Forgotten saved items.
- Random interesting resource.
- Weekly reset.
- Recent activity timeline.
- Quick capture.

**Customization**
- Quick links.
- Personal images.
- Text notes.
- Custom filtered lists.
- Clocks.
- Nested board shortcuts.

### Widget interactions

Widgets must support relevant combinations of:

- Dragging.
- Resizing.
- Collapsing.
- Expanding.
- Inline editing.
- Filtering.
- Reordering.
- Context menus.
- Pinning.
- Duplicating widget configurations.
- Opening the underlying workspace.

Users should be able to configure multiple widgets displaying different subsets of the same underlying data.

For example, one task widget might show school assignments while another shows personal errands.

All layout changes must persist across application restarts.

---

## 5. Categorized task management

Tasks represent responsibilities or actions that the user intends to complete.

### Organization hierarchy

Area → List → Task → Subtask

Example areas:

**School**
- Individual classes.
- Assignments.
- Exams.
- Teaching assistant responsibilities.

**Career**
- Internship applications.
- Interview preparation.
- Networking.
- Professional development.

**Personal**
- Health.
- Fitness.
- Errands.
- Social commitments.

**Life administration**
- Bills.
- Appointments.
- Purchases.
- Household responsibilities.

**Projects**
- Project-specific tasks and milestones.

All areas and lists are customizable.

### Task properties

- Title.
- Description.
- Area.
- List.
- Associated project.
- Associated learning topic.
- Priority.
- Status.
- Due date.
- Planned work date.
- Estimated duration.
- Actual duration.
- Subtasks.
- Dependencies.
- Tags.
- Attachments.
- Recurrence.
- Completion history.

Most properties should be optional to keep task creation simple.

### Task views

- Today.
- Tomorrow.
- Upcoming.
- All tasks.
- By area.
- By list.
- Kanban board.
- Calendar.
- Someday.
- Completed.

### Important distinction

A deadline specifies when something must be completed. A planned work date specifies when the user intends to work on it.

These must remain separate fields.

### Interactions

- Inline task creation.
- Drag-and-drop categorization.
- Bulk rescheduling.
- Quick postponement.
- Task duplication.
- Recurring task generation.
- Completion from any associated widget.
- Task detail panel.
- Drag tasks into the daily planner.
- Link tasks to projects and other entities.

---

## 6. Daily Planning Mode

Daily Planning Mode transforms an unstructured backlog into a realistic plan for the day.

### Planning workflow

1. Review today's calendar commitments.
2. Review upcoming deadlines.
3. Select tasks from relevant areas.
4. Identify the day's most important priorities.
5. Allocate tasks into available time blocks.
6. Reserve time for meals, breaks and personal activities.
7. Finalize the daily itinerary.

### Planner interface

- Unscheduled task tray.
- Vertical time-based schedule.
- Existing calendar events.
- Draggable task cards.
- Estimated task durations.
- Available-time indicators.
- Current-time indicator.
- Priority selection.
- Focus session controls.

### Scheduling requirements

- Tasks can be scheduled without changing their deadlines.
- Multiple work sessions can be associated with one task.
- Calendar conflicts must be highlighted.
- Unfinished tasks can be moved to another day.
- Schedule changes must update the home itinerary widget.
- Users can rearrange their day freely.
- Optional suggestions should help identify overloaded schedules.

### End-of-day review

The user can review completed tasks, unfinished work, time spent and planned versus actual activity.

Unfinished tasks should remain available for intentional rescheduling rather than automatically filling tomorrow's schedule without approval.

---

## 7. Universal Quick Capture and Inbox

Quick Capture is the primary mechanism for reducing the mental burden of remembering information.

### Global capture shortcut

A configurable system-wide keyboard shortcut opens a lightweight capture window while Homebase is running.

The user can capture:

- Tasks.
- Ideas.
- Links.
- Videos.
- Articles.
- Learning topics.
- Reminders.
- Shopping items.
- Journal thoughts.
- Project suggestions.
- Restaurants and places.
- Books and movies.
- Images and files.

### Capture workflow

Users can either immediately classify an item or send it to the Inbox.

The Inbox must support:

- Categorization.
- Tagging.
- Conversion into another entity type.
- Moving items to boards.
- Bulk organization.
- Archiving.
- Duplicate detection.
- Filtering by source and capture date.

### URL handling

When a URL is captured, Homebase can optionally retrieve:

- Page title.
- Description.
- Thumbnail.
- Website domain.
- Content type.
- Estimated reading or viewing duration when available.

Capturing the original content must succeed even when metadata retrieval fails or the device is offline.

### Future capture surfaces

- Browser extension.
- macOS share menu.
- Drag-and-drop from other applications.
- Clipboard capture initiated by the user.
- Local file imports.

---

## 8. Projects workspace

Projects represent meaningful outcomes requiring multiple actions over time.

### Project organization

- Active.
- Planned.
- On hold.
- Someday.
- Completed.
- Archived.

### Project cards

Each project card can display:

- Cover image or abstract artwork.
- Description.
- Status.
- Current milestone.
- Next action.
- Task completion.
- Recent activity.
- Last worked on date.
- Associated resources.

Progress can be derived from tasks or milestones, or explicitly tracked by the user.

### Project planning

Projects support:

- Objectives.
- Success criteria.
- Milestones.
- Task dependencies.
- Roadmaps.
- Next actions.
- Backlog.
- Notes.
- Decision history.
- Resources.
- Attachments.
- Links to relevant learning topics.

Users should be able to identify what to work on next without rereading all project documentation.

---

## 9. Nested Project Workspaces

Every project can open into a dedicated Milanote-inspired spatial board.

Boards are not just collections of text documents. They are interactive environments for working on a project.

### Supported board elements

- Task widgets.
- Kanban columns.
- Milestone cards.
- Markdown notes.
- Images.
- Link previews.
- Architecture diagrams.
- Files.
- Resource collections.
- Code snippets.
- Tables.
- Decision logs.
- Embedded sub-boards.
- Learning topic references.
- Connectors and arrows.

### Board interactions

- Drag elements freely.
- Resize elements.
- Group related elements.
- Pan and zoom.
- Snap to grid.
- Create nested boards.
- Open board elements in expanded views.
- Rearrange visual layouts.
- Navigate using breadcrumbs.

### Example software project structure

Siamux:
- Overview.
- System architecture.
- Development tasks.
- Reliability improvements.
- Testing.
- Technical research.
- Design decisions.
- Documentation.
- Future features.

Each section may be its own nested board.

### Cross-module behavior

Tasks created inside a project board are normal Homebase tasks.

Resources saved inside a project are normal library resources.

Boards reference existing entities rather than creating independent copies.

---

## 10. Learning workspace

Learning is a dedicated environment for structured study and informal curiosity.

### Learning topic properties

- Name.
- Description.
- Motivation.
- Category.
- Current understanding.
- Questions to investigate.
- Prerequisites.
- Related topics.
- Resources.
- Notes.
- Exercises.
- Optional milestones.
- Latest session.
- Next step.

### Learning states

- Curious.
- Queued.
- Exploring.
- In progress.
- Completed.
- Revisit later.

### Learning views

**Topic library:** All subjects the user is interested in.

**Learning queue:** Topics and resources the user wants to investigate soon.

**Continue learning:** Recently active topics and saved stopping points.

**Structured paths:** Ordered collections of topics, prerequisites and exercises.

**Knowledge boards:** Spatial representations of related concepts, questions and resources.

### Learning sessions

Users can record:

- Start and end times.
- Topics covered.
- Resources used.
- Notes.
- Insights.
- Questions remaining.
- Next steps.

The application should support resuming a learning session from its previous stopping point.

Learning completion percentages and streaks must remain optional.

---

## 11. Explore workspace

Explore is a low-pressure collection of things the user wants to experience, investigate or remember.

Unlike the task workspace, items do not require deadlines or completion.

### Content categories

- Movies and TV shows.
- Books.
- Podcasts.
- Videos.
- Articles.
- Restaurants.
- Places.
- Travel destinations.
- Hobbies.
- Recipes.
- Personal interests.
- Startup ideas.
- Questions.
- Creative inspiration.
- Things to try.

### Item properties

- Title.
- Category.
- Description.
- Link.
- Image.
- Estimated duration.
- Optional cost.
- Optional location.
- Tags.
- Interest level.
- Context preferences.
- Date saved.
- Last viewed.

### Interaction

Explore items can be bookmarked, dismissed, archived, revisited or marked as experienced.

An item can become a task or project if the user decides to actively pursue it.

Conversion should always be intentional.

---

## 12. Free-Time Mode

Free-Time Mode helps the user decide what to do when they have unstructured time.

Its purpose is to rediscover interests that would otherwise be forgotten in bookmarks, notes and saved social media posts.

### Context selection

Users can specify:

- Available time.
- Energy level.
- Desired activity.
- Indoor or outdoor preference.
- Digital or physical activity.
- Budget.
- Optional location.

Example time ranges:
- 5–15 minutes.
- 15–30 minutes.
- 30–60 minutes.
- 1–2 hours.
- Entire afternoon.

### Recommendation sources

- Saved videos.
- Articles.
- Books.
- Learning topics.
- Personal interests.
- Hobbies.
- Local places.
- Personal project ideas.
- Previously postponed activities.
- Forgotten saved items.

### Recommendation behavior

The initial recommendation engine should be deterministic and explainable.

It can rank items based on duration, preferences, interest level, recency, prior exposure and optional context.

Users can:

- Start an activity.
- Save it for later.
- Request another suggestion.
- Mark it as completed or experienced.
- Hide it from future suggestions.
- Change their available time.

Free-Time Mode should never treat unused leisure time as a productivity failure.

---

## 13. Forgotten-item resurfacing

Homebase must actively help the user rediscover information they have previously saved.

### Resurfacing candidates

- Unwatched videos.
- Unread articles.
- Old project ideas.
- Paused learning topics.
- Dormant personal projects.
- Unvisited places.
- Forgotten wishlists.
- Journal entries the user has chosen to revisit.

### Resurfacing mechanisms

- Dashboard rediscovery widget.
- Free-Time Mode.
- Weekly Reset.
- Random saved-item discovery.
- Related-item suggestions.

### Controls

- Configurable resurfacing frequency.
- Snooze.
- Permanent dismissal.
- Exclusion by category.
- Archive.
- Mark as no longer relevant.

The application should avoid repeatedly resurfacing an item the user has declined.

No external AI service should be necessary for this functionality.

---

## 14. Unified resource library

The Library is the central storage location for digital resources.

### Supported resources

- Videos.
- Articles.
- Websites.
- PDFs.
- Images.
- Local files.
- Documentation.
- GitHub repositories.
- Podcasts.
- Courses.
- Notes.

### Organization

- Tags.
- Collections.
- Content type.
- Source.
- Associated projects.
- Associated learning topics.
- Reading or viewing status.
- Search.
- Favorites.

### Resource relationships

A single resource can belong to multiple projects, topics and boards without duplication.

For example, an article about database internals can appear in the Learning workspace, a software project board and Free-Time Mode.

### Resource functionality

- Link previews.
- Last-opened tracking.
- Optional estimated duration.
- Notes and annotations.
- Continue reading or watching when a supported resume mechanism exists.
- Broken-link handling.
- Duplicate URL detection.

---

## 15. Calendar and itinerary

The Calendar combines time-specific commitments with planned personal work.

### Views

- Day.
- Week.
- Month.
- Agenda.
- Upcoming deadlines.

### Calendar content

- Events.
- Task deadlines.
- Planned work sessions.
- Personal appointments.
- Recurring commitments.
- Project milestones.
- Reminders.

### Functionality

- Local event creation.
- Drag-and-drop scheduling.
- Event categories.
- Recurring events.
- Notifications.
- Time-zone handling.
- Calendar filtering.
- ICS import and export.
- Optional external calendar synchronization.

Calendar data must integrate with Daily Planning Mode and the dashboard itinerary widget.

External calendar synchronization should never be required for local scheduling.

---

## 16. Journal and reflection

The Journal stores personal reflections, thoughts and memories.

### Entry types

- Daily entries.
- Quick thoughts.
- Long-form reflections.
- Weekly reviews.
- Personal memories.
- Project reflections.
- Learning reflections.

### Entry functionality

- Markdown or rich-text editing.
- Images and attachments.
- Optional mood and energy tracking.
- Tags.
- Search.
- Calendar-based navigation.
- Related events.
- Related tasks and projects.
- Custom templates.

Users may optionally include selected activity summaries in a journal entry.

Private journal content should not automatically appear in general dashboard summaries or recommendations.

---

## 17. Weekly Reset

Weekly Reset provides a structured review across every major area of the user's life.

### Review sections

**Responsibilities**
- Completed tasks.
- Unfinished tasks.
- Overdue obligations.
- Upcoming deadlines.
- Areas requiring attention.

**Projects**
- Milestones reached.
- Recent project activity.
- Inactive projects.
- Next actions.
- Projects to prioritize or pause.

**Learning**
- Topics explored.
- Learning sessions completed.
- Resources consumed.
- Topics to continue.

**Personal life**
- Saved activities.
- Personal reminders.
- Shopping needs.
- Upcoming appointments.

**Finances**
- Weekly spending.
- Upcoming bills.
- Budget status.

**Inbox**
- Uncategorized captures.
- Forgotten saved items.
- Items requiring organization.

### Planning the next week

The user can:

- Select weekly priorities.
- Schedule important tasks.
- Choose projects to focus on.
- Identify learning goals.
- Plan personal activities.
- Archive irrelevant items.
- Write a weekly reflection.

### Review history

Each completed weekly reset should save a dated summary and the user's selected priorities.

Past reviews remain searchable and can be compared over time.

The review should be configurable, allowing users to skip sections.

---

## 18. Personal Activity Timeline

The Activity Timeline creates a searchable history of the user's activities within Homebase.

It is a record of meaningful events, not a surveillance system.

### Recorded activity types

- Task completed.
- Project created.
- Milestone reached.
- Project status changed.
- Learning session completed.
- Resource saved.
- Resource marked consumed.
- Personal activity experienced.
- Journal entry created.
- Weekly reset completed.
- Goal reached.
- User-selected financial milestones.

### Timeline views

- Today.
- This week.
- This month.
- By project.
- By learning topic.
- By life area.
- Search results.
- Calendar history.

### Example timeline

Monday:
- Completed a programming assignment.
- Added notes to a software project.
- Studied database indexing.
- Saved an interesting video.
- Wrote a journal reflection.

### Activity functionality

- Automatic recording of meaningful application events.
- Filtering.
- Search.
- Links to originating entities.
- Personal activity summaries.
- Optional calendar heatmap.
- Manual activity entries.
- Historical export.

### Privacy requirements

- No automatic monitoring of browser history.
- No screen recording.
- No keystroke tracking.
- No tracking unrelated applications.
- Configurable activity recording.
- Ability to hide or delete historical entries.
- Private content excluded from general activity summaries unless enabled.

The system must distinguish between an entity being updated and a genuinely meaningful event to avoid flooding the timeline.

---

## 19. Finances

The financial workspace provides lightweight personal money management.

### Functionality

- Manual expense tracking.
- Income tracking.
- Monthly budgets.
- Spending categories.
- Recurring bills.
- Subscription tracking.
- Savings goals.
- Purchase planning.
- CSV import and export.
- Monthly and weekly summaries.

### Dashboard widgets

- Spending this month.
- Remaining budget.
- Upcoming bills.
- Savings progress.
- Category breakdown.
- Subscription overview.

Financial information is stored locally.

Live banking integrations are an optional future enhancement, not a dependency for the finance module.

Sensitive amounts should be hideable on the main dashboard.

---

## 20. Shopping and wishlists

Separate necessary purchases from discretionary purchases.

### Shopping collections

- Groceries.
- Household essentials.
- Clothing.
- Technology.
- Gifts.
- Wishlists.
- Future purchases.

### Shopping item properties

- Product name.
- Quantity.
- Estimated price.
- Product URL.
- Category.
- Priority.
- Store.
- Purchase status.
- Notes.
- Date purchased.

Shopping items may optionally generate expenses after purchase.

Purchasing an item should not automatically create a financial transaction without confirmation.

---

## 21. Weather and contextual widgets

### Weather

- Current conditions.
- Daily forecast.
- Weekly forecast.
- Configurable location.
- Cached forecast.
- Last-updated timestamp.
- Offline availability of cached information.

### Additional utility widgets

- World clocks.
- Countdown to events.
- Quick links.
- Personal photos.
- Focus timer.
- Habit tracking.
- Custom notes.
- Upcoming birthdays.
- Travel countdowns.
- Frequently accessed boards.

Utility widgets should remain lightweight and configurable.

---

## 22. Goals, habits and personal growth

Support longer-term intentions without forcing every action into a rigid productivity system.

### Goals

- Personal goals.
- Career goals.
- Learning goals.
- Financial goals.
- Health and fitness goals.
- Project outcomes.

Goals may link to projects, tasks, milestones and habits.

### Habits

- Daily or weekly recurrence.
- Optional reminders.
- Completion history.
- Calendar heatmap.
- Flexible frequency targets.
- Pause and resume.

Streaks should be optional. Missing a day should not erase historical progress.

---

## 23. Global search and command palette

A universal search interface should provide fast access to all application information.

### Searchable entities

- Tasks.
- Projects.
- Learning topics.
- Resources.
- Journal entries.
- Notes.
- Boards.
- Calendar events.
- Shopping items.
- Explore items.
- Activity history.

### Command palette actions

- Create task.
- Capture idea.
- Open project.
- Start learning session.
- Open today's planner.
- Start Free-Time Mode.
- Add expense.
- Open journal.
- Navigate to a workspace.
- Search resources.

Keyboard navigation should be supported throughout the command palette.

SQLite full-text search can provide the initial local search implementation.

---

## 24. Cross-module relationships

All modules must operate as parts of one coherent system.

### Example workflows

**Task and project**

A task created in a project appears in the project board, the Tasks workspace and relevant dashboard widgets.

Completing it anywhere updates every associated view.

**Learning and resources**

A saved technical video can belong to a learning topic, appear in a software project and be recommended during Free-Time Mode.

**Calendar and planning**

Scheduling a task creates a time block visible in the planner, calendar and daily itinerary.

**Shopping and finances**

A purchased wishlist item can be converted into an expense.

**Activity and weekly review**

Completing tasks and learning sessions generates relevant activity events that can be summarized during Weekly Reset.

**Inbox and organization**

An unsorted capture can be converted into a task, resource, project idea or learning topic without losing its original content.

---

## 25. Recommended technical stack

| Layer | Technology |
|---|---|
| Desktop application | Tauri |
| Frontend | React |
| Language | TypeScript |
| Native backend | Rust |
| Styling | Tailwind CSS |
| Component primitives | shadcn/ui or equivalent |
| Database | SQLite |
| Search | SQLite FTS5 |
| Client state | Zustand |
| Server-state management | TanStack Query |
| Dashboard grid | React Grid Layout or equivalent |
| Spatial canvas | React Flow or custom canvas |
| Drag and drop | dnd-kit |
| Charts | Recharts |
| Markdown editor | Suitable extensible editor |
| Build tooling | Vite |
| Testing | Vitest and suitable UI/integration tests |

Final library versions and canvas implementation should be validated during technical prototyping.

### Architecture principles

- Single desktop installation.
- No mandatory cloud services.
- No separate HTTP server required.
- No Redis or external message broker.
- Modular application services.
- Typed native command interfaces.
- Shared SQLite persistence.
- Local attachment management.
- Optional external integrations.

---

## 26. Application architecture

### Presentation layer

- Workspaces.
- Widgets.
- Shared design system.
- Navigation.
- Editors.
- Interactive canvas.
- Command palette.

### Application services

- Task service.
- Project service.
- Learning service.
- Resource service.
- Scheduling service.
- Capture service.
- Finance service.
- Recommendation service.
- Activity service.
- Review service.
- Search service.
- Layout service.

### Native backend

Responsible for:

- Database access.
- File operations.
- System-wide shortcuts.
- Notifications.
- Integration credentials.
- Background operations while the application is running.
- Backup and restore.
- Application settings.

### Persistence layer

- SQLite database.
- Local attachment directory.
- Thumbnail cache.
- Integration metadata.
- Backup directory.

### Integration layer

Optional adapters for:

- Weather.
- External calendars.
- GitHub.
- Browser capture.
- Resource metadata.
- Notification providers.

External integrations must be isolated so their failure does not interrupt core application functionality.

---

## 27. Data model

### Primary entities

| Entity | Responsibility |
|---|---|
| Area | High-level life category |
| TaskList | Task grouping |
| Task | Individual responsibility |
| TaskOccurrence | Recurring task instance |
| Project | Multi-step outcome |
| Milestone | Project achievement |
| LearningTopic | Subject of interest |
| LearningPath | Structured topic sequence |
| LearningSession | Recorded learning activity |
| Resource | Saved digital content |
| ResourceCollection | Resource organization |
| ExploreItem | Casual personal interest |
| InboxItem | Uncategorized capture |
| CalendarEvent | Scheduled commitment |
| TimeBlock | Planned work or activity |
| DailyPlan | Daily priorities and schedule |
| JournalEntry | Personal reflection |
| WeeklyReview | Saved weekly reset |
| ActivityEvent | Meaningful historical activity |
| Goal | Long-term intention |
| Habit | Recurring personal behavior |
| HabitOccurrence | Habit history |
| Expense | Financial transaction |
| Budget | Spending allocation |
| Subscription | Recurring payment |
| ShoppingList | Purchase collection |
| ShoppingItem | Individual purchase |
| Board | Spatial workspace |
| BoardItem | Positioned content or reference |
| WidgetInstance | Widget configuration |
| DashboardLayout | Saved widget arrangement |
| Tag | Cross-module categorization |
| Reminder | Scheduled notification |
| RecommendationHistory | Resurfacing and suggestion history |

### Database requirements

- Stable identifiers.
- Foreign-key enforcement.
- Database constraints.
- Schema migrations.
- Transactional updates.
- Indexed queries.
- Full-text search.
- Consistent timestamps.
- Explicit archive and deletion semantics.
- Association tables for many-to-many relationships.

### Important design rule

Dashboard widgets and board elements should reference underlying entities.

They must not independently store duplicate task, project, learning or resource data.

---

## 28. Activity and event architecture

Meaningful application operations should generate structured domain events.

Example events:

- task.completed
- project.milestone_completed
- learning.session_completed
- resource.saved
- resource.consumed
- journal.entry_created
- weekly_review.completed

### Event properties

- Event identifier.
- Event type.
- Associated entity.
- Timestamp.
- Relevant metadata.
- Associated life area.
- Privacy classification.

Events support:

- Activity Timeline.
- Weekly Reset.
- Personal analytics.
- Recently accessed content.
- Project activity.
- Forgotten-item resurfacing.
- Historical summaries.

Where required, the underlying state update and its corresponding event should be persisted in the same database transaction.

A lightweight local event mechanism is sufficient. Distributed event infrastructure is unnecessary.

---

## 29. Recommendation engine

The recommendation engine supports Free-Time Mode, Continue Learning and forgotten-item resurfacing.

### Inputs

- Available time.
- Item duration.
- Interest level.
- User-selected context.
- Date saved.
- Last accessed date.
- Previous suggestions.
- Explicit preferences.
- Dismissal history.

### Architecture

Start with transparent rule-based filtering and weighted scoring.

The system should be able to explain why an item was recommended.

Example: A video is recommended because it fits a 30-minute break, belongs to a topic the user likes and has not been watched.

### Controls

- Disable recommendations.
- Exclude categories.
- Adjust frequency.
- Dismiss.
- Snooze.
- Reset recommendation history.

Optional local or remote AI assistance may be introduced later, but must never be required for basic recommendations.

---

## 30. Local-first reliability and privacy

### Data storage

All essential information must be available offline.

### Reliability requirements

- Transactional database writes.
- Automatic schema migrations.
- Persistent layouts.
- Graceful application shutdown.
- Recovery after unexpected termination.
- Consistent database and attachment backups.
- Restore validation.
- Portable exports.
- Integration retry handling.
- Clear stale-data indicators.

### Privacy requirements

- No mandatory accounts.
- No mandatory telemetry.
- No background collection of unrelated user activity.
- Optional external requests.
- OS keychain for integration credentials.
- Configurable journal and financial visibility.
- Explicit user approval for exporting sensitive information.
- Restricted desktop application permissions.

Local storage is not inherently encrypted. Encryption requirements and OS-level protections must be evaluated separately.

---

## 31. Testing strategy

### Unit testing

- Task scheduling logic.
- Recurrence.
- Recommendation scoring.
- Budget calculations.
- Progress calculations.
- Date and time handling.
- Search filters.

### Integration testing

- Database migrations.
- Entity relationships.
- Transactional operations.
- Inbox conversion.
- Event generation.
- Backup and restore.
- Attachment handling.
- External integration failure.

### User interface testing

- Task creation and completion.
- Widget resizing and movement.
- Dashboard persistence.
- Board interactions.
- Calendar scheduling.
- Quick capture.
- Project navigation.
- Weekly reset completion.

### Reliability scenarios

- Internet unavailable.
- Application unexpectedly terminated.
- Metadata retrieval fails.
- Duplicate resource captured.
- Database migration fails.
- Calendar integration unavailable.
- Attachment missing.
- Linked entity deleted.
- Time zone changes.

---

## 32. Implementation roadmap

All core product modules are committed requirements. Phases describe implementation order.

### Phase 1 — Application foundation

- Tauri application shell.
- React and TypeScript.
- Design system.
- Sidebar navigation.
- SQLite.
- Migrations.
- Shared repositories.
- Domain event foundation.
- Widget architecture.

### Phase 2 — Daily productivity

- Task CRUD.
- Areas and lists.
- Subtasks.
- Today and Upcoming views.
- Interactive task widgets.
- Customizable dashboard.
- Universal Quick Capture.
- Inbox.
- Global search.

### Phase 3 — Planning and calendar

- Local calendar.
- Daily Planning Mode.
- Time blocking.
- Itinerary widget.
- Recurring tasks.
- Reminders.
- Focus sessions.

### Phase 4 — Projects and spatial workspaces

- Projects overview.
- Milestones.
- Project task relationships.
- Interactive spatial boards.
- Nested boards.
- Notes.
- Resource references.
- Decision logs.

### Phase 5 — Learning and discovery

- Learning topics.
- Learning paths.
- Learning sessions.
- Unified resource library.
- Explore workspace.
- Free-Time Mode.
- Recommendation engine.
- Forgotten-item resurfacing.

### Phase 6 — Reflection and history

- Journal.
- Personal Activity Timeline.
- Activity filters.
- Historical summaries.
- Weekly Reset.
- Weekly priorities.
- Goals.
- Habit tracking.

### Phase 7 — Everyday life

- Shopping.
- Wishlists.
- Finances.
- Budgets.
- Subscriptions.
- Weather.
- Utility widgets.
- Additional dashboard customization.

### Phase 8 — Product hardening and integrations

- Backup and restore improvements.
- Comprehensive testing.
- Keyboard accessibility.
- Performance optimization.
- Calendar synchronization.
- Browser extension.
- GitHub integration.
- macOS share functionality.
- Optional AI assistance.

---

## 33. Full-product acceptance criteria

The complete core application must satisfy the following requirements.

### Dashboard

- Widgets display live information.
- Users can reposition and resize widgets.
- Layouts persist after restart.
- Inline controls perform real operations.

### Tasks

- Users can manage separate areas and lists.
- Task state remains consistent across all views.
- Deadlines and planned work dates remain distinct.
- Recurring tasks retain completion history.

### Daily Planning Mode

- Tasks can be dragged into a daily schedule.
- Calendar conflicts are visible.
- Scheduled work appears across relevant widgets.
- Unfinished tasks can be intentionally rescheduled.

### Quick Capture

- Users can capture information without navigating to the main window.
- Captured content persists offline.
- Inbox items can be converted without creating duplicate records.

### Projects

- Projects support milestones and associated tasks.
- Individual projects have customizable spatial boards.
- Nested boards retain their contents and positions.
- Board references remain synchronized with underlying entities.

### Learning

- Users can save topics, resources and session history.
- Previous stopping points can be resumed.
- Informal curiosity does not require deadlines or progress metrics.

### Free-Time Mode

- Recommendations respond to available time and preferences.
- Users can dismiss, snooze or start suggestions.
- Previously saved content can be rediscovered.
- The feature works without an external AI service.

### Weekly Reset

- Reviews aggregate relevant information across modules.
- Users can select priorities and reschedule unfinished work.
- Completed reviews are retained historically.

### Activity Timeline

- Meaningful application events are recorded.
- Historical activity is searchable and filterable.
- Timeline entries can reference their original entities.
- Privacy controls prevent unwanted content exposure.

### Everyday life

- Users can manage expenses, budgets, shopping and wishlists.
- Weather information clearly indicates freshness.
- Utility widgets remain configurable.

### Reliability

- Essential functionality works offline.
- Information survives application restarts.
- Backups can be created and restored.
- Integration failures do not prevent local operations.
- Core functionality does not rely on a paid external service.

---

## 34. Non-goals

The following are not required for the core product:

- Multi-user collaboration.
- Social networking.
- Mandatory cloud synchronization.
- Native mobile applications.
- Full email client.
- Automated banking connections.
- Enterprise project management.
- Mandatory AI subscriptions.
- Passive surveillance of the user's computer.

These boundaries keep Homebase focused on being an excellent personal desktop environment.

---

## 35. Product success definition

Homebase succeeds when the user no longer needs to mentally remember which application, bookmark folder, document or note contains something important.

It should support the entire personal information lifecycle:

Capture → Organize → Plan → Act → Explore → Reflect → Rediscover.

The application should be equally useful when the user has a busy schedule, is working on a long-term project, has free time to explore an interest, or wants to reflect on what they have accomplished.

Homebase is not just where the user manages their responsibilities.

It is where the user keeps track of their life.
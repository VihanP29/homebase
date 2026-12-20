import type { ReactNode } from 'react'
import { captureWidget } from './CaptureWidget'
import { focusTimerWidget, todaysPlanWidget } from '../features/planner/widgets'
import { itineraryWidget, upcomingEventsWidget } from '../features/calendar/widgets'
import { noteWidget } from './NoteWidget'
import { pinnedBoardsWidget } from '../features/boards/widgets'
import { recentlyAccessedWidget } from '../features/library/widgets'
import { rediscoveryWidget } from '../features/freetime/widgets'
import { savedPlacesWidget } from '../features/explore/widgets'
import { recentActivityWidget } from '../features/timeline/widgets'
import { journalWidget } from '../features/journal/widgets'
import { goalsWidget, habitsTodayWidget } from '../features/goals/widgets'
import { weatherWidget } from '../features/weather/WeatherWidget'
import { weeklyObjectivesWidget } from '../features/reviews/widgets'
import { financeWidgets } from '../features/finance/widgets'
import { shoppingListWidget } from '../features/shopping/widgets'
import { continueLearningWidget, learningQueueWidget } from '../features/learning/widgets'
import { remindersWidget } from './RemindersWidget'
import { activeProjectsWidget, milestonesWidget, nextActionsWidget, projectActivityWidget } from '../features/projects/widgets'
import { DeadlinesSettings, DeadlinesWidget, PriorityTasksWidget } from './DeadlineWidgets'
import { PreferenceSettings, PreferenceWidget } from './PreferenceWidget'
import { QuickLinksSettings, QuickLinksWidget } from './QuickLinksWidget'
import {
  decodeDeadlinesWidget, decodeLimitWidget, decodeQuickLinksWidget, decodeSettingWidget, decodeTaskListWidget,
  type WidgetCategory, type WidgetDefinition, type WidgetSize, type WidgetWorkspace,
} from './registry'
import { TaskListSettings, TaskListWidget } from './TaskListWidget'
import { LimitSettings, TodayFocusWidget } from './TodayFocusWidget'

export type WidgetConfig = Record<string, unknown> & { title: string }

/** Type-erased definition the host renders. Built only through `register`. */
export type RegisteredWidget = {
  id: string; title: string; description: string; category: WidgetCategory; glyph: string
  workspace?: WidgetWorkspace; size: WidgetSize; version: number
  decode: (version: number, input: unknown) => WidgetConfig | undefined
  defaultConfig: () => WidgetConfig
  render: (config: WidgetConfig, onConfigChange?: (config: WidgetConfig) => void) => ReactNode
  renderSettings?: (config: WidgetConfig, onChange: (config: WidgetConfig) => void) => ReactNode
}

function register<C extends { title: string }>(definition: WidgetDefinition<C>): RegisteredWidget {
  const { View, Settings } = definition
  // `render` only ever receives configs produced by this definition's decoder.
  const typed = (config: WidgetConfig) => config as unknown as C
  const erased = (config: C) => config as unknown as WidgetConfig
  return {
    id: definition.id, title: definition.title, description: definition.description,
    category: definition.category, glyph: definition.glyph, workspace: definition.workspace,
    size: definition.size, version: definition.version,
    decode: (version, input) => { const config = definition.decode(version, input); return config && erased(config) },
    defaultConfig: () => erased(definition.defaultConfig()),
    render: (config, onConfigChange) => <View config={typed(config)}
      onConfigChange={onConfigChange && (next => onConfigChange(erased(next)))} />,
    renderSettings: Settings && ((config, onChange) => <Settings config={typed(config)} onChange={next => onChange(erased(next))} />),
  }
}

/**
 * Registered widget types, in picker order. To add a type (e.g. Agent B's
 * note and quick-capture widgets) append `register({...})` here; the picker,
 * host, configure dialog and grid pick it up without other changes.
 */
export const widgetTypes: readonly RegisteredWidget[] = [
  register({
    id: 'today-focus', title: 'Today focus', description: 'Progress and tasks planned or due today',
    category: 'productivity', glyph: '◎', workspace: 'tasks', version: 1, privacy: 'local',
    size: { minColumns: 4, defaultColumns: 5, maxColumns: 12, minRows: 5, defaultRows: 8, maxRows: 20 },
    decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Today focus', limit: 8 }),
    View: TodayFocusWidget, Settings: LimitSettings,
  }),
  register({
    id: 'tasks', title: 'Task list', description: 'Tasks from an area or list, filtered by date or priority',
    category: 'productivity', glyph: '☑', workspace: 'tasks', version: 2, privacy: 'local',
    size: { minColumns: 3, defaultColumns: 6, maxColumns: 12, minRows: 4, defaultRows: 7, maxRows: 20 },
    decode: decodeTaskListWidget,
    defaultConfig: () => ({ title: 'Tasks', scope: { kind: 'all' as const }, filter: 'open' as const, limit: 8, showCompleted: false }),
    View: TaskListWidget, Settings: TaskListSettings,
  }),
  register({
    id: 'priority-tasks', title: 'Priority tasks', description: 'Open tasks with a priority, highest first',
    category: 'productivity', glyph: '⚑', workspace: 'tasks', version: 1, privacy: 'local',
    size: { minColumns: 3, defaultColumns: 4, maxColumns: 12, minRows: 4, defaultRows: 8, maxRows: 20 },
    decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Priority tasks', limit: 6 }),
    View: PriorityTasksWidget, Settings: LimitSettings,
  }),
  register({
    id: 'upcoming-deadlines', title: 'Upcoming deadlines', description: 'Deadlines in the next days, overdue first',
    category: 'productivity', glyph: '⏲', workspace: 'tasks', version: 1, privacy: 'local',
    size: { minColumns: 3, defaultColumns: 6, maxColumns: 12, minRows: 4, defaultRows: 7, maxRows: 20 },
    decode: decodeDeadlinesWidget,
    defaultConfig: () => ({ title: 'Upcoming deadlines', days: 14, limit: 8, includeOverdue: true }),
    View: DeadlinesWidget, Settings: DeadlinesSettings,
  }),
  register({
    id: 'quick-links', title: 'Quick links', description: 'Websites you open often',
    category: 'customization', glyph: '↗', version: 1, privacy: 'local',
    size: { minColumns: 2, defaultColumns: 3, maxColumns: 8, minRows: 3, defaultRows: 6, maxRows: 16 },
    decode: decodeQuickLinksWidget, defaultConfig: () => ({ title: 'Quick links', links: [] }),
    View: QuickLinksWidget, Settings: QuickLinksSettings,
  }),
  register({
    id: 'preference', title: 'Preference toggle', description: 'Switch theme or activity recording',
    category: 'customization', glyph: '◐', workspace: 'settings', version: 1, privacy: 'local',
    size: { minColumns: 2, defaultColumns: 3, maxColumns: 6, minRows: 3, defaultRows: 3, maxRows: 6 },
    decode: decodeSettingWidget, defaultConfig: () => ({ title: 'Appearance', field: 'theme' as const }),
    View: PreferenceWidget, Settings: PreferenceSettings,
  }),
  register(noteWidget),
  register(captureWidget),
  // M2 Agent E: itinerary and upcoming events widgets.
  register(itineraryWidget),
  register(upcomingEventsWidget),
  // M2 Agent F: focus timer and today's plan widgets.
  register(focusTimerWidget),
  register(todaysPlanWidget),
  // M2 Agent G: reminders widget.
  register(remindersWidget),
  // M3 Agent H: project widgets.
  register(activeProjectsWidget),
  register(nextActionsWidget),
  register(milestonesWidget),
  register(projectActivityWidget),
  // M3 Agent I: pinned boards widget.
  register(pinnedBoardsWidget),
  // M4 Agent N: recently accessed resources widget.
  register(recentlyAccessedWidget),
  // M4 Agent M: rediscovery widget.
  register(rediscoveryWidget),
  // M4 Agent L: saved places widget.
  register(savedPlacesWidget),
  // M4 Agent K: learning widgets.
  register(learningQueueWidget),
  register(continueLearningWidget),
  // M5 Agent P: recent activity widget.
  register(recentActivityWidget),
  // M5 Agent O: journal widget (today's prompt and Write; never entry text).
  register(journalWidget),
  // M5 Agent R: habit and goal widgets.
  register(habitsTodayWidget),
  register(goalsWidget),
  // M5 Agent Q: weekly objectives widget.
  register(weeklyObjectivesWidget),
  register(weatherWidget),
  // M6 Agent S (finance)
  ...financeWidgets.map(widget => register(widget)),
  // M6 Agent T: shopping list widget.
  register(shoppingListWidget),
]

const byId = new Map(widgetTypes.map(type => [type.id, type]))
export const widgetType = (id: string) => byId.get(id)

export type Loaded = { type: RegisteredWidget; config: WidgetConfig }

/** Decodes a stored instance; undefined when its type or version is unknown. */
export function loadWidget(typeId: string, configVersion: number, config: unknown): Loaded | undefined {
  const type = byId.get(typeId)
  const decoded = type?.decode(configVersion, config)
  return type && decoded && { type, config: decoded }
}

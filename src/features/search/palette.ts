// Pure command palette model (owner: Agent D): options, routing and keyboard state.
import { routes, type RouteId } from '../../app/routes'
import type { SearchResult, Segment } from './contracts'

/** Maximum task title length accepted by `create_task`. */
export const maxTitleChars = 500

/** Search entity type → workspace route. Results of unknown types are not shown. */
/** `param` maps an entity id to the route parameter when it differs. */
export const entityRoutes: Readonly<Record<string, { route: RouteId; label: string; param?: (id: string) => string }>> = {
  task: { route: 'tasks', label: 'Task' },
  note: { route: 'notes', label: 'Note' },
  inbox_item: { route: 'inbox', label: 'Inbox item' },
  calendar_event: { route: 'calendar', label: 'Event' },
  project: { route: 'projects', label: 'Project' },
  board: { route: 'boards', label: 'Board' },
  // Resolved to the milestone's project by the Projects page.
  milestone: { route: 'projects', label: 'Milestone', param: id => `milestone/${id}` },
  resource: { route: 'library', label: 'Resource' },
  learning_topic: { route: 'learning', label: 'Topic' },
  explore_item: { route: 'explore', label: 'Explore' },
  collection: { route: 'library', label: 'Collection', param: id => `collection/${id}` },
  journal_entry: { route: 'journal', label: 'Journal' },
  goal: { route: 'goals', label: 'Goal' },
  habit: { route: 'goals', label: 'Habit', param: id => `habit/${id}` },
  weekly_review: { route: 'weekly-reset', label: 'Weekly Reset' },
  transaction: { route: 'finances', label: 'Transaction', param: id => `transaction/${id}` },
  bill: { route: 'finances', label: 'Bill', param: id => `bill/${id}` },
  shopping_item: { route: 'shopping', label: 'Shopping', param: id => `item/${id}` },
}

export type PaletteCommand =
  | { type: 'create-task'; title: string }
  | { type: 'capture'; text: string }
  | { type: 'navigate'; route: RouteId; param: string | null }

export type PaletteOption = {
  /** Stable within one render; used for the DOM id. */
  key: string
  label: string
  /** Highlighted label parts (search results) or a plain label. */
  labelSegments: Segment[]
  detail: Segment[] | null
  kind: string
  command: PaletteCommand
}

export type PaletteSection = { id: 'actions' | 'results'; label: string; options: PaletteOption[] }

const plain = (text: string): Segment[] => [{ text, highlight: false }]

function option(key: string, label: string, kind: string, command: PaletteCommand): PaletteOption {
  return { key, label, labelSegments: plain(label), detail: null, kind, command }
}

export function resultOption(result: SearchResult): PaletteOption | null {
  const target = Object.hasOwn(entityRoutes, result.entityType) ? entityRoutes[result.entityType] : undefined
  if (!target) return null
  return {
    key: `result:${result.entityType}:${result.entityId}`,
    label: result.title,
    labelSegments: result.titleSegments.length > 0 ? result.titleSegments : plain(result.title),
    detail: result.snippet,
    kind: target.label,
    command: { type: 'navigate', route: target.route, param: target.param ? target.param(result.entityId) : result.entityId },
  }
}

/**
 * Search results first when there are any, so Enter opens the best match
 * instead of creating a duplicate (MANUAL_VERIFICATION 1.10); then actions.
 * Typed text drives Create task and Capture; navigation is filtered by name.
 */
export function buildSections(text: string, results: readonly SearchResult[] | undefined): PaletteSection[] {
  const typed = text.trim()
  const lower = typed.toLocaleLowerCase()
  const actions: PaletteOption[] = []
  if (typed !== '') {
    const title = Array.from(typed).slice(0, maxTitleChars).join('')
    actions.push(option('create-task', `Create task “${title}”`, 'Action', { type: 'create-task', title }))
    actions.push(option('capture', `Capture “${typed}” to Inbox`, 'Action', { type: 'capture', text: typed }))
  } else {
    actions.push(option('capture', 'Capture to Inbox', 'Action', { type: 'capture', text: '' }))
  }
  for (const route of routes) {
    const label = `Go to ${route.label}`
    if (lower === '' || label.toLocaleLowerCase().includes(lower) || route.id.includes(lower)) {
      actions.push(option(`navigate:${route.id}`, label, 'Navigate', { type: 'navigate', route: route.id, param: null }))
    }
  }
  const found = (results ?? []).map(resultOption).filter((item): item is PaletteOption => item !== null)
  const sections: PaletteSection[] = []
  if (found.length > 0) sections.push({ id: 'results', label: 'Results', options: found })
  sections.push({ id: 'actions', label: 'Actions', options: actions })
  return sections
}

export const flatten = (sections: readonly PaletteSection[]) => sections.flatMap(section => section.options)

export type NavigationKey = 'ArrowDown' | 'ArrowUp' | 'Home' | 'End'
export type PaletteState = { active: number; count: number }
export type PaletteAction =
  | { type: 'query' }
  | { type: 'count'; count: number }
  | { type: 'key'; key: NavigationKey }
  | { type: 'hover'; index: number }

export const initialPalette: PaletteState = { active: 0, count: 0 }

/** Active-option state. Arrow keys wrap; new text resets to the first option. */
export function paletteReducer(state: PaletteState, action: PaletteAction): PaletteState {
  switch (action.type) {
    case 'query':
      return { ...state, active: 0 }
    case 'count': {
      const count = Math.max(0, action.count)
      return { count, active: count === 0 ? 0 : Math.min(state.active, count - 1) }
    }
    case 'hover':
      return action.index >= 0 && action.index < state.count ? { ...state, active: action.index } : state
    case 'key': {
      if (state.count === 0) return state
      const last = state.count - 1
      const active = action.key === 'Home' ? 0
        : action.key === 'End' ? last
          : action.key === 'ArrowDown' ? (state.active >= last ? 0 : state.active + 1)
            : (state.active <= 0 ? last : state.active - 1)
      return { ...state, active }
    }
  }
}

export const isNavigationKey = (key: string): key is NavigationKey =>
  key === 'ArrowDown' || key === 'ArrowUp' || key === 'Home' || key === 'End'

export const isMacPlatform = (platform: string) => /mac|iphone|ipad/i.test(platform)

/** Cmd+K on macOS, Ctrl+K elsewhere. */
export function isPaletteShortcut(
  event: Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
  mac: boolean,
): boolean {
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
  return modifier && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k'
}

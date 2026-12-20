import type { ComponentType } from 'react'
import { isId } from '../lib/contracts'

/**
 * Widget registry contract (Agent C). A definition is a stable, versioned
 * widget type. Instances persist `{ typeId, configVersion, config }` in SQLite;
 * `decode` validates a stored config and migrates older versions to the
 * current shape. An instance whose type or version is unknown is preserved
 * verbatim and shown as unavailable, never dropped.
 */
export type WidgetCategory = 'productivity' | 'projects' | 'personal' | 'discovery' | 'customization'

export const categoryLabels: Record<WidgetCategory, string> = {
  productivity: 'Productivity',
  projects: 'Projects & learning',
  personal: 'Personal life',
  discovery: 'Discovery',
  customization: 'Customization',
}

/**
 * Grid size in cells of the 12-column `wide` grid (rows are 32px). The
 * 6-column `compact` grid halves the column limits (see home/geometry.ts).
 * Row limits are optional and default to 3–24 rows, 6 by default.
 */
export type WidgetSize = {
  minColumns: number; defaultColumns: number; maxColumns: number
  minRows?: number; defaultRows?: number; maxRows?: number
}

/** Workspace a widget can open ("Open in …"). Matches `routes.ts` ids. */
export type WidgetWorkspace = 'tasks' | 'inbox' | 'notes' | 'settings' | 'planner' | 'calendar' | 'projects' | 'boards' | 'library' | 'learning' | 'explore' | 'free-time' | 'journal' | 'timeline' | 'weekly-reset' | 'goals' | 'finances' | 'shopping' | 'weather' | 'utilities'

export type WidgetViewProps<C> = {
  config: C
  /**
   * Persists a new configuration for this instance (staged in the draft while
   * customizing, saved immediately otherwise). Absent when the host cannot
   * persist, e.g. the development gallery.
   */
  onConfigChange?: (config: C) => void
}

/** Settings form. `onChange` may receive an invalid candidate; the host
 * validates it with `decode(version, candidate)` before enabling Save. */
export type WidgetSettingsProps<C> = { config: C; onChange: (config: C) => void }

export type WidgetDefinition<C extends { title: string }> = {
  id: string
  /** Picker name and description. */
  title: string
  description: string
  category: WidgetCategory
  glyph: string
  workspace?: WidgetWorkspace
  size: WidgetSize
  version: number
  privacy: 'local'
  decode: (version: number, input: unknown) => C | undefined
  defaultConfig: () => C
  View: ComponentType<WidgetViewProps<C>>
  /** Optional per-type form; without it the host edits only the title. */
  Settings?: ComponentType<WidgetSettingsProps<C>>
}

/** Minimal instance shape the host renders (also used by the dev gallery). */
export type WidgetInstance = { id: string; type: string; configVersion: number; config: unknown }

// ---- Decoders (pure; tested in src/test/layout.test.ts) ----

export type SettingWidgetConfig = { title: string; field: 'theme' | 'recordActivity' }
/** Legacy `tasks` config, version 1. */
export type TaskWidgetConfig = { title: string; filter: 'today' | 'priority'; limit: number }
export const taskFilters = ['today', 'upcoming', 'priority', 'open', 'overdue'] as const
export type TaskFilter = typeof taskFilters[number]
export type TaskScope = { kind: 'all' } | { kind: 'area'; id: string } | { kind: 'list'; id: string }
/** Configurable task list, `tasks` version 2. */
export type TaskListConfig = { title: string; scope: TaskScope; filter: TaskFilter; limit: number; showCompleted: boolean }
export type LimitConfig = { title: string; limit: number }
export type DeadlinesConfig = { title: string; days: number; limit: number; includeOverdue: boolean }
export type QuickLink = { label: string; url: string }
export type QuickLinksConfig = { title: string; links: QuickLink[] }

export const MAX_QUICK_LINKS = 12

export function record(input: unknown): Record<string, unknown> | undefined {
  return input !== null && typeof input === 'object' && !Array.isArray(input) ? { ...input } : undefined
}

export const validTitle = (value: unknown): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= 60

export const intIn = (value: unknown, min: number, max: number): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max

const exactKeys = (data: Record<string, unknown>, keys: string[]) =>
  Object.keys(data).length === keys.length && keys.every(key => key in data)

export function decodeSettingWidget(version: number, input: unknown): SettingWidgetConfig | undefined {
  const data = record(input)
  if (!data) return
  if (version === 0 && typeof data.name === 'string') {
    return decodeSettingWidget(1, { title: data.name, field: 'theme' })
  }
  if (version !== 1 || Object.keys(data).length !== 2 || !validTitle(data.title)
      || (data.field !== 'theme' && data.field !== 'recordActivity')) return
  return { title: data.title, field: data.field }
}

/** Version 1 `tasks` decoder, kept for stored configs from M1 slice 1. */
export function decodeTaskWidget(version: number, input: unknown): TaskWidgetConfig | undefined {
  const data = record(input)
  if (!data || version !== 1 || Object.keys(data).length !== 3 || !validTitle(data.title)
      || (data.filter !== 'today' && data.filter !== 'priority')
      || typeof data.limit !== 'number' || !Number.isInteger(data.limit) || data.limit < 1 || data.limit > 50) return
  return { title: data.title, filter: data.filter, limit: data.limit }
}

function decodeScope(input: unknown): TaskScope | undefined {
  const data = record(input)
  if (!data) return
  if (data.kind === 'all' && exactKeys(data, ['kind'])) return { kind: 'all' }
  if ((data.kind === 'area' || data.kind === 'list') && exactKeys(data, ['kind', 'id']) && isId(data.id)) {
    return { kind: data.kind, id: data.id }
  }
}

/** `tasks` widget: version 2, migrating version 1 configs in memory. */
export function decodeTaskListWidget(version: number, input: unknown): TaskListConfig | undefined {
  if (version === 1) {
    const old = decodeTaskWidget(1, input)
    return old && { title: old.title, scope: { kind: 'all' }, filter: old.filter, limit: old.limit, showCompleted: false }
  }
  const data = record(input)
  if (version !== 2 || !data || !exactKeys(data, ['title', 'scope', 'filter', 'limit', 'showCompleted'])) return
  const scope = decodeScope(data.scope)
  const filter = taskFilters.find(item => item === data.filter)
  if (!validTitle(data.title) || !scope || !filter || !intIn(data.limit, 1, 50) || typeof data.showCompleted !== 'boolean') return
  return { title: data.title, scope, filter, limit: data.limit, showCompleted: data.showCompleted }
}

export function decodeLimitWidget(version: number, input: unknown): LimitConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || !exactKeys(data, ['title', 'limit']) || !validTitle(data.title) || !intIn(data.limit, 1, 50)) return
  return { title: data.title, limit: data.limit }
}

export function decodeDeadlinesWidget(version: number, input: unknown): DeadlinesConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || !exactKeys(data, ['title', 'days', 'limit', 'includeOverdue'])
      || !validTitle(data.title) || !intIn(data.days, 1, 90) || !intIn(data.limit, 1, 50)
      || typeof data.includeOverdue !== 'boolean') return
  return { title: data.title, days: data.days, limit: data.limit, includeOverdue: data.includeOverdue }
}

/** Absolute http(s) URL without credentials, matching the native `open_external_url` rule. */
export function validLinkUrl(value: unknown): value is string {
  if (typeof value !== 'string' || value.length > 2048) return false
  try {
    const url = new URL(value)
    return (url.protocol === 'http:' || url.protocol === 'https:') && url.hostname !== ''
      && url.username === '' && url.password === ''
  } catch {
    return false
  }
}

export const validLinkLabel = (value: unknown): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= 60

export function decodeQuickLinksWidget(version: number, input: unknown): QuickLinksConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || !exactKeys(data, ['title', 'links']) || !validTitle(data.title)
      || !Array.isArray(data.links) || data.links.length > MAX_QUICK_LINKS) return
  const links: QuickLink[] = []
  for (const item of data.links) {
    const link = record(item)
    if (!link || !exactKeys(link, ['label', 'url']) || !validLinkLabel(link.label) || !validLinkUrl(link.url)) return
    links.push({ label: link.label, url: link.url })
  }
  return { title: data.title, links }
}

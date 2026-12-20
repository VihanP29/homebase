import { isId, type Priority } from '../../lib/contracts'
import { decodeQuickLinksWidget, intIn, record, validTitle, type QuickLink } from '../../widgets/registry'

export type Clock = { zone: string; label: string }
export type ClockConfig = { title: string; clocks: Clock[]; hour12: boolean }
export type CountdownConfig = { title: string; limit: number }
export type PhotoConfig = { title: string; mode: 'rotate' | 'grid'; interval: number }
export type LinksConfig = { title: string; legacyLinks: QuickLink[] }
export type BoardConfig = { title: string; boardIds: string[] }
export const dueWindows = ['any', 'overdue', 'today', 'week', 'month', 'unscheduled'] as const
export type DueWindow = typeof dueWindows[number]
export type TaskConfig = {
  title: string; areaId: string | null; listId: string | null; tagId: string | null
  window: DueWindow; priority: Priority | 'none' | 'any'; limit: number
}

function configRecord(version: number, input: unknown, keys: string[]): (Record<string, unknown> & { title: string }) | undefined {
  const data = record(input)
  if (version !== 1 || !data || !validTitle(data.title)
    || Object.keys(data).length !== keys.length + 1 || !keys.every(key => Object.hasOwn(data, key))) return
  return { ...data, title: data.title }
}

export function validZone(value: unknown): value is string {
  if (typeof value !== 'string' || value.length > 64 || !/^[A-Za-z][A-Za-z0-9_+/-]*$/.test(value)) return false
  try {
    new Intl.DateTimeFormat('en', { timeZone: value })
    return true
  } catch {
    return false
  }
}

export function decodeClocks(version: number, input: unknown): ClockConfig | undefined {
  const data = configRecord(version, input, ['clocks', 'hour12'])
  if (!data || !Array.isArray(data.clocks) || data.clocks.length > 8 || typeof data.hour12 !== 'boolean') return
  const clocks: Clock[] = []
  for (const entry of data.clocks) {
    const clock = record(entry)
    if (!clock || Object.keys(clock).length !== 2 || !validZone(clock.zone) || typeof clock.label !== 'string' || clock.label.length > 60) return
    clocks.push({ zone: clock.zone, label: clock.label })
  }
  return { title: data.title, clocks, hour12: data.hour12 }
}

export function decodeCountdowns(version: number, input: unknown): CountdownConfig | undefined {
  const data = configRecord(version, input, ['limit'])
  if (data && intIn(data.limit, 1, 20)) return { title: data.title, limit: data.limit }
}

export function decodePhotos(version: number, input: unknown): PhotoConfig | undefined {
  const data = configRecord(version, input, ['mode', 'interval'])
  if (data && (data.mode === 'grid' || data.mode === 'rotate') && intIn(data.interval, 5, 120)) {
    return { title: data.title, mode: data.mode, interval: data.interval }
  }
}

export function decodeLinks(version: number, input: unknown): LinksConfig | undefined {
  const data = record(input)
  if (!data || Object.keys(data).length !== 2) return
  const legacy = version === 1 ? decodeQuickLinksWidget(1, input)
    : version === 2 ? decodeQuickLinksWidget(1, { title: data.title, links: data.legacyLinks }) : undefined
  if (legacy) return { title: legacy.title, legacyLinks: legacy.links }
}

export function decodeBoards(version: number, input: unknown): BoardConfig | undefined {
  const data = configRecord(version, input, ['boardIds'])
  if (data && Array.isArray(data.boardIds) && data.boardIds.length <= 20 && data.boardIds.every(isId)
    && new Set(data.boardIds).size === data.boardIds.length) return { title: data.title, boardIds: data.boardIds }
}

export function decodeTasks(version: number, input: unknown): TaskConfig | undefined {
  const data = configRecord(version, input, ['areaId', 'listId', 'tagId', 'window', 'priority', 'limit'])
  if (!data) return
  const { areaId, listId, tagId, priority, limit } = data
  const window = dueWindows.find(window => window === data.window)
  if (!(areaId === null || isId(areaId)) || !(listId === null || isId(listId)) || !(tagId === null || isId(tagId))
    || !window || !intIn(limit, 1, 50)
    || !(priority === 'any' || priority === 'none' || priority === 1 || priority === 2 || priority === 3)) return
  return { title: data.title, areaId, listId, tagId, priority, window, limit }
}

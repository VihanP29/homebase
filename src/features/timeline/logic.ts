// Owner: Agent P (M5). Pure timeline logic: ranges, labels, links, heatmap
// grid, summaries, entry drafts and error wording. No user text is invented
// here; private items already arrive with a generic title.
import { href, type RouteId } from '../../app/routes'
import { addDays, addMonths, daysBetween, formatDay, isLocalDate, isWallTime, parseDate, startOfMonth, startOfWeek } from '../../lib/time'
import { entityRoutes } from '../search/palette'
import type { TimelineError } from './client'
import { timelineLimits, type Entry, type EntryEdit, type Group, type GroupCount, type HeatmapView, type NewEntry, type Privacy, type TimelineItem } from './contracts'

// ---- Ranges ----

export type RangeKind = 'today' | 'week' | 'month' | 'custom'
export type Range = { from: string; to: string }

export const rangeKinds: { id: RangeKind; label: string }[] = [
  { id: 'today', label: 'Today' }, { id: 'week', label: 'This week' }, { id: 'month', label: 'This month' }, { id: 'custom', label: 'Range' },
]

/** Weeks start on Monday, like the Weekly Reset. */
export function rangeOf(kind: Exclude<RangeKind, 'custom'>, anchor: string): Range {
  switch (kind) {
    case 'today': return { from: anchor, to: anchor }
    case 'week': { const from = startOfWeek(anchor, 1); return { from, to: addDays(from, 6) } }
    case 'month': { const from = startOfMonth(anchor); return { from, to: addDays(addMonths(from, 1), -1) } }
  }
}

/** The previous or next period of the same kind (custom ranges keep their length). */
export function shiftRange(kind: RangeKind, range: Range, direction: -1 | 1): Range {
  if (kind === 'custom') {
    const length = daysBetween(range.from, range.to) + 1
    return { from: addDays(range.from, direction * length), to: addDays(range.to, direction * length) }
  }
  if (kind === 'month') return rangeOf('month', addMonths(range.from, direction))
  return rangeOf(kind, addDays(range.from, direction * (kind === 'week' ? 7 : 1)))
}

export function validRange(range: Range): boolean {
  if (!isLocalDate(range.from) || !isLocalDate(range.to)) return false
  const span = daysBetween(range.from, range.to)
  return span >= 0 && span < timelineLimits.rangeDays
}

export function rangeLabel(kind: RangeKind, range: Range, today: string): string {
  if (kind === 'today' && range.from === today) return 'Today'
  if (kind === 'week' && range.from === startOfWeek(today, 1)) return 'This week'
  if (kind === 'month' && range.from === startOfMonth(today)) return 'This month'
  if (range.from === range.to) return formatDay(range.from)
  if (kind === 'month') return new Intl.DateTimeFormat(undefined, { month: 'long', year: 'numeric' }).format(parseDate(range.from))
  return `${formatDay(range.from)} – ${formatDay(range.to)}`
}

export function dayHeading(date: string, today: string): string {
  if (date === today) return `Today · ${formatDay(date)}`
  if (date === addDays(today, -1)) return `Yesterday · ${formatDay(date)}`
  return formatDay(date)
}

// ---- Groups ----

export const groupLabels: Record<Group, string> = {
  tasks: 'Tasks', projects: 'Projects', learning: 'Learning', resources: 'Resources', explore: 'Explore',
  journal: 'Journal', planner: 'Focus', reviews: 'Reviews', goals: 'Goals', inbox: 'Inbox', manual: 'Manual', other: 'Other',
}

export const groupGlyphs: Record<Group, string> = {
  tasks: '☑', projects: '◈', learning: '◎', resources: '▤', explore: '✦', journal: '✍', planner: '◷',
  reviews: '↻', goals: '◉', inbox: '⇣', manual: '✎', other: '•',
}

/** Tabs always shown (the mock); other groups appear once they have items. */
export const primaryTabs: Group[] = ['tasks', 'projects', 'learning', 'journal', 'resources']

export function tabsFor(counts: GroupCount[]): Group[] {
  const extra = counts.map(count => count.group).filter(group => !primaryTabs.includes(group))
  return [...primaryTabs, ...extra]
}

export const countOf = (counts: GroupCount[], group: Group) => counts.find(count => count.group === group)?.count ?? 0

const nouns: Record<Group, [string, string]> = {
  tasks: ['task update', 'task updates'], projects: ['project update', 'project updates'],
  learning: ['learning activity', 'learning activities'], resources: ['resource', 'resources'],
  explore: ['thing explored', 'things explored'], journal: ['journal entry', 'journal entries'],
  planner: ['focus session', 'focus sessions'], reviews: ['review', 'reviews'], goals: ['goal reached', 'goals reached'],
  inbox: ['capture sorted', 'captures sorted'], manual: ['manual entry', 'manual entries'], other: ['other event', 'other events'],
}

/** Summary lines for the side panel, largest first. Counts only, never text. */
export function summaryLines(counts: GroupCount[]): string[] {
  return [...counts].sort((a, b) => b.count - a.count || a.group.localeCompare(b.group))
    .map(({ group, count }) => `${count} ${nouns[group][count === 1 ? 0 : 1]}`)
}

// ---- Links ----

const targetRoutes: Readonly<Record<string, { route: RouteId; param?: (id: string) => string }>> = {
  ...entityRoutes,
  savings_goal: { route: 'finances', param: () => 'savings' },
  planner_day: { route: 'planner' },
}

/** Link to the originating entity; null when it is gone or unknown. */
export function itemHref(item: Pick<TimelineItem, 'target' | 'state'>): string | null {
  if (!item.target || item.state === 'deleted') return null
  const mapped = targetRoutes[item.target.type]
  if (!mapped) return null
  return href(mapped.route, mapped.param ? mapped.param(item.target.id) : item.target.id)
}

export function stateNote(item: Pick<TimelineItem, 'state' | 'source'>): string | null {
  if (item.state === 'archived') return 'Archived'
  if (item.state === 'deleted') return 'No longer exists'
  return null
}

// ---- Heatmap ----

export type HeatCell = { date: string; count: number; level: 0 | 1 | 2 | 3 | 4; inRange: boolean }

/** Monday-first week columns covering the heatmap range. */
export function heatmapWeeks(view: HeatmapView): HeatCell[][] {
  const counts = new Map(view.days.map(day => [day.date, day.count]))
  const weeks: HeatCell[][] = []
  for (let start = startOfWeek(view.from, 1); start <= view.to; start = addDays(start, 7)) {
    weeks.push(Array.from({ length: 7 }, (_, index) => {
      const date = addDays(start, index)
      const count = counts.get(date) ?? 0
      return { date, count, level: level(count, view.max), inRange: date >= view.from && date <= view.to }
    }))
  }
  return weeks
}

function level(count: number, max: number): HeatCell['level'] {
  if (count === 0 || max === 0) return 0
  return Math.min(4, Math.max(1, Math.ceil((count / max) * 4))) as HeatCell['level']
}

export const heatmapRange = (today: string, weeks = 26): Range =>
  ({ from: addDays(startOfWeek(today, 1), -7 * (weeks - 1)), to: today })

export const cellLabel = (cell: HeatCell) =>
  `${formatDay(cell.date)}: ${cell.count === 0 ? 'no activity' : `${cell.count} ${cell.count === 1 ? 'item' : 'items'}`}`

// ---- Manual entries ----

export type EntryDraft = { localDate: string; localTime: string; title: string; note: string; areaId: string; privacy: Privacy }

export const emptyDraft = (date: string): EntryDraft =>
  ({ localDate: date, localTime: '', title: '', note: '', areaId: '', privacy: 'private' })

export const draftOf = (entry: Entry): EntryDraft => ({
  localDate: entry.localDate, localTime: entry.localTime ?? '', title: entry.title, note: entry.note,
  areaId: entry.areaId ?? '', privacy: entry.privacy,
})

/** The field the draft would be refused for, or null when it is valid. */
export function draftProblem(draft: EntryDraft): 'title' | 'localDate' | 'localTime' | 'note' | null {
  const title = draft.title.trim()
  if (title.length === 0 || [...title].length > timelineLimits.titleChars) return 'title'
  if (!isLocalDate(draft.localDate)) return 'localDate'
  if (draft.localTime !== '' && !isWallTime(draft.localTime)) return 'localTime'
  if ([...draft.note].length > timelineLimits.noteChars) return 'note'
  return null
}

export const newEntryOf = (id: string, draft: EntryDraft): NewEntry => ({
  id, localDate: draft.localDate, localTime: draft.localTime || null, title: draft.title.trim(), note: draft.note,
  areaId: draft.areaId || null, privacy: draft.privacy,
})

export const entryEditOf = (entry: Entry, draft: EntryDraft): EntryEdit => ({
  id: entry.id, expectedRevision: entry.revision, localDate: draft.localDate, localTime: draft.localTime || null,
  title: draft.title.trim(), note: draft.note, areaId: draft.areaId || null, privacy: draft.privacy,
})

// ---- Errors ----

const fieldMessages: Record<string, string> = {
  title: 'Give the entry a title of up to 200 characters.',
  localDate: 'Choose a valid date.',
  localTime: 'Use a time between 00:00 and 23:59, or leave it empty.',
  note: 'Keep the note under 5,000 characters.',
  areaId: 'That area is no longer available. Choose another or none.',
  from: 'Choose a valid start date.',
  to: 'Choose an end date on or after the start, within ten years (a year for the heatmap).',
  timeZone: 'Your time zone wasn’t recognized.',
  search: 'Shorten the search to 200 characters.',
  confirmed: 'Confirm before continuing.',
  eventType: 'One of those activity kinds isn’t recognized. Reload the settings and try again.',
  kinds: 'Change at least one activity kind.',
  projectId: 'That project filter isn’t valid.',
  topicId: 'That topic filter isn’t valid.',
}

/** Specific wording per refused field; null falls back to the generic notice. */
export function timelineMessage(error: TimelineError | null | undefined): string | null {
  if (!error) return null
  if (error.code === 'validation' && error.field) return fieldMessages[error.field] ?? null
  if (error.code === 'conflict') return 'This changed elsewhere. The latest version is shown; review it and try again.'
  if (error.code === 'not_found') return 'That item no longer exists. The timeline has been refreshed.'
  return null
}

export const formatCount = (count: number, singular: string, plural = `${singular}s`) =>
  `${count} ${count === 1 ? singular : plural}`

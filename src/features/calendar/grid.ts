/**
 * Pure calendar view logic (owner: Agent E): ranges, navigation, month cells,
 * day segments and lanes, drop placement, recurrence summaries and the
 * itinerary selections shared by the page and Home widgets.
 * Dates are local `YYYY-MM-DD`; the client never resolves wall time to
 * instants (Rust does), it only reads instants in the system zone.
 */
import type { Task } from '../../lib/contracts'
import { isId } from '../../lib/contracts'
import { addDays, addMonths, formatDate, isLocalDate, parseDate, startOfMonth, startOfWeek, timeOf } from '../../lib/time'
import type { TimeBlock } from '../schedule/contracts'
import type { Occurrence, Recurrence, Timing, WeekdayCode } from './contracts'
import { weekdayCodes } from './contracts'

export const views = ['day', 'week', 'month', 'agenda', 'deadlines'] as const
export type ViewId = typeof views[number]
export const viewLabels: Record<ViewId, string> = { day: 'Day', week: 'Week', month: 'Month', agenda: 'Agenda', deadlines: 'Deadlines' }
export const layers = ['events', 'deadlines', 'tasks'] as const
export type Layer = typeof layers[number]
export const layerLabels: Record<Layer, string> = { events: 'Events', deadlines: 'Deadlines', tasks: 'Tasks' }

/** Days shown by the Agenda and Upcoming deadlines views. */
export const agendaDays = 30
/** The calendar uses Sunday-first weeks, as in the reference. */
export const weekStart = 0 as const

export type DateRange = { from: string; to: string }

/** Local dates `[from, to)` a view needs (always ≤ 62 days, the query bound). */
export function viewRange(view: ViewId, focus: string): DateRange {
  switch (view) {
    case 'day': return { from: focus, to: addDays(focus, 1) }
    case 'week': { const from = startOfWeek(focus, weekStart); return { from, to: addDays(from, 7) } }
    case 'month': { const from = startOfWeek(startOfMonth(focus), weekStart); return { from, to: addDays(from, 42) } }
    default: return { from: focus, to: addDays(focus, agendaDays) }
  }
}

export function stepFocus(view: ViewId, focus: string, direction: 1 | -1): string {
  switch (view) {
    case 'day': return addDays(focus, direction)
    case 'week': return addDays(focus, 7 * direction)
    case 'month': return addMonths(focus, direction)
    default: return addDays(focus, agendaDays * direction)
  }
}

export function datesOf(range: DateRange): string[] {
  const dates: string[] = []
  for (let date = range.from; date < range.to; date = addDays(date, 1)) dates.push(date)
  return dates
}

const monthYear = new Intl.DateTimeFormat(undefined, { month: 'long', year: 'numeric' })
const longDay = new Intl.DateTimeFormat(undefined, { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' })
const shortDay = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' })
const shortDayYear = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
const weekdayShort = new Intl.DateTimeFormat(undefined, { weekday: 'short' })
const weekdayNarrowDay = new Intl.DateTimeFormat(undefined, { weekday: 'short', month: 'short', day: 'numeric' })

export const formatMonthYear = (date: string) => monthYear.format(parseDate(date))
export const formatLongDay = (date: string) => longDay.format(parseDate(date))
export const formatShortDay = (date: string) => shortDay.format(parseDate(date))
export const formatWeekday = (date: string) => weekdayShort.format(parseDate(date))
export const formatDayHeading = (date: string) => weekdayNarrowDay.format(parseDate(date))

export function rangeLabel(view: ViewId, focus: string): string {
  const range = viewRange(view, focus)
  if (view === 'day') return formatLongDay(focus)
  if (view === 'month') return formatMonthYear(focus)
  const last = addDays(range.to, -1)
  return `${formatShortDay(range.from)} – ${shortDayYear.format(parseDate(last))}`
}

/** Six Sunday-first weeks covering the focus month. */
export function monthCells(focus: string): { date: string; inMonth: boolean }[] {
  const month = focus.slice(0, 7)
  return datesOf(viewRange('month', focus)).map(date => ({ date, inMonth: date.slice(0, 7) === month }))
}

export const weekdayHeaders = (): string[] => datesOf(viewRange('week', '2027-01-03')).map(formatWeekday)

// ---- Instants in the system zone ----

export const localDateOf = (instantMs: number) => formatDate(new Date(instantMs))
const minutesOfDay = (instantMs: number) => { const d = new Date(instantMs); return d.getHours() * 60 + d.getMinutes() }
const midnight = (date: string) => { const d = parseDate(date); d.setHours(0, 0, 0, 0); return d.getTime() }

/** The part of `[startMs, endMs)` on a local date, in wall-clock minutes. */
export function segmentOn(startMs: number, endMs: number, date: string): { start: number; end: number } | null {
  const dayStart = midnight(date)
  const dayEnd = midnight(addDays(date, 1))
  if (startMs >= dayEnd || endMs <= dayStart) return null
  const start = startMs <= dayStart ? 0 : minutesOfDay(startMs)
  const end = endMs >= dayEnd ? 1440 : minutesOfDay(endMs)
  return { start, end: Math.max(end, start + 15) }
}

export type Laned = { lane: number; lanes: number }

/** Side-by-side lanes for overlapping items (clusters share a lane count). */
export function layoutLanes(items: { key: string; start: number; end: number }[]): Map<string, Laned> {
  const sorted = [...items].sort((a, b) => a.start - b.start || b.end - a.end || a.key.localeCompare(b.key))
  const result = new Map<string, Laned>()
  let cluster: { key: string; lane: number }[] = []
  let laneEnds: number[] = []
  let clusterEnd = -1
  const flush = () => {
    for (const item of cluster) result.set(item.key, { lane: item.lane, lanes: laneEnds.length })
    cluster = []
    laneEnds = []
  }
  for (const item of sorted) {
    if (item.start >= clusterEnd) flush()
    let lane = laneEnds.findIndex(end => end <= item.start)
    if (lane === -1) { lane = laneEnds.length; laneEnds.push(item.end) } else laneEnds[lane] = item.end
    cluster.push({ key: item.key, lane })
    clusterEnd = Math.max(clusterEnd, item.end)
  }
  flush()
  return result
}

/** Whether an occurrence appears on a local date (all-day end exclusive). */
export function occursOn(item: Occurrence, date: string): boolean {
  if (item.allDay) return item.startDate <= date && date < item.endDate
  return segmentOn(item.startMs!, item.endMs!, date) !== null
}

export const occurrenceKey = (item: Pick<Occurrence, 'eventId' | 'occurrenceDate'>) => `${item.eventId}/${item.occurrenceDate}`

// ---- Placement ----

/** Timing for a timed placement; an end past midnight moves to the next day. */
export function timedTiming(date: string, startMinutes: number, durationMinutes: number, timeZone: string): Timing {
  const start = Math.max(0, Math.min(1439, startMinutes))
  const end = start + Math.max(5, durationMinutes)
  const days = Math.floor(end / 1440)
  return {
    allDay: false, startDate: date, startTime: timeOf(start),
    endDate: addDays(date, days), endTime: timeOf(end - days * 1440), timeZone,
  }
}

export function allDayTiming(startDate: string, days: number, timeZone: string): Timing {
  return { allDay: true, startDate, startTime: null, endDate: addDays(startDate, Math.max(1, days)), endTime: null, timeZone }
}

/** Duration of an occurrence in minutes (timed) or days (all-day). */
export function lengthOf(item: Pick<Occurrence, 'allDay' | 'startMs' | 'endMs' | 'startDate' | 'endDate'>): number {
  if (item.allDay) return Math.round((parseDate(item.endDate).getTime() - parseDate(item.startDate).getTime()) / 86_400_000)
  return Math.round((item.endMs! - item.startMs!) / 60_000)
}

/** The occurrence's own timing, the base for edits and keyboard moves. */
export function timingOf(item: Occurrence): Timing {
  return {
    allDay: item.allDay, startDate: item.startDate, startTime: item.startTime,
    endDate: item.endDate, endTime: item.endTime, timeZone: item.timeZone,
  }
}

/** Moves an occurrence by minutes (timed) and days, keeping its length. */
export function shiftedTiming(item: Occurrence, days: number, minutes: number, zone: string, resize = 0): Timing {
  if (item.allDay) return allDayTiming(addDays(item.startDate, days), lengthOf(item) + resize, item.timeZone)
  const date = localDateOf(item.startMs!)
  const start = minutesOfDay(item.startMs!) + minutes
  const dayShift = Math.floor(start / 1440)
  return timedTiming(addDays(date, days + dayShift), start - dayShift * 1440, Math.max(15, lengthOf(item) + resize), zone)
}

export const snapMinutes = (minutes: number, step = 15) => Math.round(minutes / step) * step

// ---- Deep link ----

export type CalendarParam = { date: string | null; eventId: string | null }

/** `#calendar/<YYYY-MM-DD>` focuses a date; `#calendar/<eventId>` opens an event. */
export function parseCalendarParam(param: string | null): CalendarParam {
  if (param && isLocalDate(param)) return { date: param, eventId: null }
  if (param && isId(param)) return { date: null, eventId: param }
  return { date: null, eventId: null }
}

// ---- Recurrence display ----

const weekdayNames: Record<WeekdayCode, string> = { MO: 'Mon', TU: 'Tue', WE: 'Wed', TH: 'Thu', FR: 'Fri', SA: 'Sat', SU: 'Sun' }
const units = { daily: ['day', 'days'], weekly: ['week', 'weeks'], monthly: ['month', 'months'], yearly: ['year', 'years'] } as const

/** Monday-first weekday code of a local date. */
export const weekdayCode = (date: string): WeekdayCode => weekdayCodes[(parseDate(date).getDay() + 6) % 7]

/** e.g. "Every 2 weeks on Mon, Wed · 6 times" or "Every month on day 31 · until Jun 30, 2027". */
export function recurrenceSummary(rule: Recurrence, startDate: string): string {
  const [one, many] = units[rule.frequency]
  let text = rule.interval === 1 ? `Every ${one}` : `Every ${rule.interval} ${many}`
  if (rule.frequency === 'weekly') {
    const days = rule.byDay.length > 0 ? rule.byDay : [weekdayCode(startDate)]
    const ordered = weekdayCodes.filter(code => days.includes(code))
    text += ` on ${ordered.length === 7 ? 'every day' : ordered.map(code => weekdayNames[code]).join(', ')}`
  }
  if (rule.frequency === 'monthly') text += ` on day ${Number(startDate.slice(8))}`
  if (rule.frequency === 'yearly') text += ` on ${formatShortDay(startDate)}`
  if (rule.count !== null) text += ` · ${rule.count} ${rule.count === 1 ? 'time' : 'times'}`
  if (rule.until !== null) text += ` · until ${shortDayYear.format(parseDate(rule.until))}`
  return text
}

// ---- Layers and itinerary ----

/** Open tasks due on a date (deadlines layer: due date only). */
export const deadlinesOn = (tasks: Task[], date: string) => tasks.filter(task => task.status === 'open' && task.dueDate === date)

/** Open tasks planned for a date without a block that day (tasks layer). */
export function plannedOn(tasks: Task[], blocks: TimeBlock[], date: string): Task[] {
  const blocked = new Set(blocks.filter(block => block.localDate === date && block.taskId).map(block => block.taskId))
  return tasks.filter(task => task.status === 'open' && task.plannedDate === date && !blocked.has(task.id))
}

export type ItineraryItem =
  | { kind: 'event'; key: string; startMs: number; endMs: number; occurrence: Occurrence }
  | { kind: 'block'; key: string; startMs: number; endMs: number; block: TimeBlock }

/** Today's timed events and time blocks in time order (Home itinerary, Day view). */
export function itinerary(occurrences: Occurrence[], blocks: TimeBlock[], date: string): ItineraryItem[] {
  const items: ItineraryItem[] = []
  for (const occurrence of occurrences) {
    if (!occurrence.allDay && segmentOn(occurrence.startMs!, occurrence.endMs!, date)) {
      items.push({ kind: 'event', key: `event:${occurrenceKey(occurrence)}`, startMs: occurrence.startMs!, endMs: occurrence.endMs!, occurrence })
    }
  }
  for (const block of blocks) {
    if (block.status !== 'skipped' && segmentOn(block.startMs, block.endMs, date)) {
      items.push({ kind: 'block', key: `block:${block.id}`, startMs: block.startMs, endMs: block.endMs, block })
    }
  }
  return items.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs || a.key.localeCompare(b.key))
}

/** Index at which a "now" marker goes: before the first item not yet ended. */
export function nowIndex(items: { startMs: number; endMs: number }[], nowMs: number): number {
  const index = items.findIndex(item => item.endMs > nowMs)
  return index === -1 ? items.length : index
}

/** Occurrences grouped by start day over `[from, from + days)`, all-day first. */
export function upcomingByDay(occurrences: Occurrence[], from: string, days: number): { date: string; items: Occurrence[] }[] {
  const groups: { date: string; items: Occurrence[] }[] = []
  for (let index = 0; index < days; index++) {
    const date = addDays(from, index)
    const items = occurrences.filter(item => occursOn(item, date)
      && (index === 0 || (item.allDay ? item.startDate === date : localDateOf(item.startMs!) === date)))
      .sort((a, b) => Number(b.allDay) - Number(a.allDay) || (a.startMs ?? 0) - (b.startMs ?? 0))
    if (items.length > 0) groups.push({ date, items })
  }
  return groups
}

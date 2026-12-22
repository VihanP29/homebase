/** Calendar contract (owner: Agent E, mirrors `src-tauri/src/calendar`). */
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isLocalDate, isWallTime } from '../../lib/time'

export const frequencies = ['daily', 'weekly', 'monthly', 'yearly'] as const
export type Frequency = typeof frequencies[number]
export const weekdayCodes = ['MO', 'TU', 'WE', 'TH', 'FR', 'SA', 'SU'] as const
export type WeekdayCode = typeof weekdayCodes[number]

export type Recurrence = {
  frequency: Frequency
  interval: number
  /** Weekly only; empty means the start's weekday. */
  byDay: WeekdayCode[]
  count: number | null
  /** Last local date (inclusive) an occurrence may start on. */
  until: string | null
}

/** Local placement. All-day: `endDate` exclusive and no times. */
export type Timing = {
  allDay: boolean
  startDate: string
  startTime: string | null
  endDate: string
  endTime: string | null
  timeZone: string
}

export type EventException = {
  occurrenceDate: string; cancelled: boolean
  title: string | null; notes: string | null; location: string | null; timeZone: string | null
  startDate: string | null; startTime: string | null; endDate: string | null; endTime: string | null
  startMs: number | null; endMs: number | null
}

export type CalendarEvent = {
  id: string; title: string; notes: string; location: string
  areaId: string | null; taskId: string | null
  allDay: boolean; timeZone: string
  startDate: string; startTime: string | null; endDate: string; endTime: string | null
  startMs: number | null; endMs: number | null
  recurrence: Recurrence | null; exceptions: EventException[]
  icsUid: string | null; importedAt: number | null; externalSource?: string
  createdAt: number; updatedAt: number; revision: number
}

/** One drawn instance of an event. `occurrenceDate` is its key in the series. */
export type Occurrence = {
  eventId: string; occurrenceDate: string; title: string; notes: string; location: string
  areaId: string | null; taskId: string | null; allDay: boolean; timeZone: string
  startDate: string; startTime: string | null; endDate: string; endTime: string | null
  startMs: number | null; endMs: number | null
  recurring: boolean; overridden: boolean; revision: number; externalSource?: string
}

export type OccurrenceRange = { occurrences: Occurrence[]; truncated: boolean }
export type EventResult = { event: CalendarEvent; changed: boolean }
export type Scope = 'series' | 'occurrence' | 'following'

export type NewEvent = {
  id: string; title: string; notes: string; location: string
  areaId: string | null; taskId: string | null; timing: Timing; recurrence: Recurrence | null
}
export type EventEdit = Omit<NewEvent, 'id'> & {
  id: string; expectedRevision: number; scope: Scope; occurrenceDate: string | null; newId: string | null
}
export type EventMove = {
  id: string; expectedRevision: number; scope: Scope; occurrenceDate: string | null; newId: string | null; timing: Timing
}
export type EventDelete = { id: string; expectedRevision: number; scope: Scope; occurrenceDate: string | null }
export type CalendarRange = { from: string; to: string; timeZone: string }

export const importCodes = [
  'unsupported_rule', 'unknown_time_zone', 'cancelled', 'task_deadline', 'todo', 'invalid_event', 'duplicate_uid', 'orphan_override',
] as const
export type ImportCode = typeof importCodes[number]
export type ImportNote = { uid: string | null; title: string | null; code: ImportCode }
export type ImportReport = { created: number; updated: number; unchanged: number; skipped: number; notes: ImportNote[] }
export type TaskExport = 'none' | 'events' | 'todos'

/** Largest ICS file accepted (matches `ics::MAX_ICS_BYTES`). */
export const maxIcsBytes = 2 * 1024 * 1024

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const isText = (value: unknown): value is string => typeof value === 'string'
const isCount = (value: unknown): value is number => typeof value === 'number' && Number.isInteger(value) && value >= 0
const optDate = nullable(isLocalDate)
const optTime = nullable(isWallTime)
const optInstant = nullable(isInstant)

export function isRecurrence(value: unknown): value is Recurrence {
  return object(value) && oneOf(frequencies)(value.frequency)
    && typeof value.interval === 'number' && Number.isInteger(value.interval) && value.interval >= 1
    && Array.isArray(value.byDay) && value.byDay.every(oneOf(weekdayCodes))
    && nullable(isCount)(value.count) && optDate(value.until)
}

/** Timed values carry times and instants; all-day values carry neither. */
function timingShape(value: Record<string, unknown>): boolean {
  if (typeof value.allDay !== 'boolean' || !isText(value.timeZone) || !isLocalDate(value.startDate) || !isLocalDate(value.endDate)) return false
  if (value.allDay) return value.startTime === null && value.endTime === null && value.startMs === null && value.endMs === null
    && (value.endDate as string) > (value.startDate as string)
  return isWallTime(value.startTime) && isWallTime(value.endTime) && isInstant(value.startMs) && isInstant(value.endMs)
    && (value.endMs as number) > (value.startMs as number)
}

export function isEventException(value: unknown): value is EventException {
  if (!object(value) || !isLocalDate(value.occurrenceDate) || typeof value.cancelled !== 'boolean') return false
  if (value.cancelled) return value.title === null && value.startDate === null && value.startMs === null
  return isText(value.title) && isText(value.notes) && isText(value.location) && isText(value.timeZone)
    && isLocalDate(value.startDate) && isLocalDate(value.endDate) && optTime(value.startTime) && optTime(value.endTime)
    && optInstant(value.startMs) && optInstant(value.endMs)
}

export function isCalendarEvent(value: unknown): value is CalendarEvent {
  return object(value) && isId(value.id) && isText(value.title) && value.title.trim() !== ''
    && isText(value.notes) && isText(value.location) && nullable(isId)(value.areaId) && nullable(isId)(value.taskId)
    && timingShape(value) && nullable(isRecurrence)(value.recurrence)
    && Array.isArray(value.exceptions) && value.exceptions.every(isEventException)
    && nullable(isText)(value.icsUid) && optInstant(value.importedAt)
    && (value.externalSource === undefined || isText(value.externalSource))
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && isRevision(value.revision)
}

export function isOccurrence(value: unknown): value is Occurrence {
  return object(value) && isId(value.eventId) && isLocalDate(value.occurrenceDate)
    && isText(value.title) && isText(value.notes) && isText(value.location)
    && nullable(isId)(value.areaId) && nullable(isId)(value.taskId) && timingShape(value)
    && (value.externalSource === undefined || isText(value.externalSource))
    && typeof value.recurring === 'boolean' && typeof value.overridden === 'boolean' && isRevision(value.revision)
}

export const isOccurrenceRange = (value: unknown): value is OccurrenceRange =>
  object(value) && Array.isArray(value.occurrences) && value.occurrences.every(isOccurrence) && typeof value.truncated === 'boolean'

export const isEventResult = (value: unknown): value is EventResult =>
  object(value) && isCalendarEvent(value.event) && typeof value.changed === 'boolean'

export const isOptionalEvent = (value: unknown): value is CalendarEvent | null => value === null || isCalendarEvent(value)
export const isCalendarEvents = (value: unknown): value is CalendarEvent[] => Array.isArray(value) && value.every(isCalendarEvent)

export function isImportReport(value: unknown): value is ImportReport {
  return object(value) && isCount(value.created) && isCount(value.updated) && isCount(value.unchanged) && isCount(value.skipped)
    && Array.isArray(value.notes) && value.notes.every(note => object(note)
      && nullable(isText)(note.uid) && nullable(isText)(note.title) && oneOf(importCodes)(note.code))
}

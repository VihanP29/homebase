import { command } from '../../lib/native'
import {
  isCalendarEvents, isEventResult, isImportReport, isOccurrenceRange, isOptionalEvent,
  type CalendarEvent, type CalendarRange, type EventDelete, type EventEdit, type EventMove, type EventResult,
  type ImportReport, type NewEvent, type OccurrenceRange, type TaskExport,
} from './contracts'

const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'
const isString = (value: unknown): value is string => typeof value === 'string'

/** Calendar commands (owner: Agent E). Used by the Calendar, Home widgets and, via the lead, the Planner. */
export const calendarClient = {
  range: (query: CalendarRange) => command<OccurrenceRange>('get_calendar_occurrences', { query }, isOccurrenceRange),
  event: (id: string) => command<CalendarEvent | null>('get_calendar_event', { id }, isOptionalEvent),
  forTask: (taskId: string) => command<CalendarEvent[]>('get_task_calendar_events', { taskId }, isCalendarEvents),
  create: (event: NewEvent) => command<EventResult>('create_calendar_event', { event }, isEventResult),
  edit: (edit: EventEdit) => command<EventResult>('edit_calendar_event', { edit }, isEventResult),
  move: (change: EventMove) => command<EventResult>('move_calendar_event', { change }, isEventResult),
  remove: (request: EventDelete) => command<boolean>('delete_calendar_event', { request }, isBoolean),
  importIcs: (content: string, timeZone: string) =>
    command<ImportReport>('import_calendar_ics', { request: { content, timeZone } }, isImportReport),
  exportIcs: (tasks: TaskExport) => command<string>('export_calendar_ics', { request: { tasks } }, isString),
}

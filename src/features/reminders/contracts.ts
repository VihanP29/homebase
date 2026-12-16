/** Reminder and recurrence contracts (Agent G, mirrors `src-tauri/src/reminders` and `recurrence`). */
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isLocalDate, isWallTime } from '../../lib/time'

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const isText = (value: unknown): value is string => typeof value === 'string'
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'

// ---- Reminders ----

export const reminderStates = ['scheduled', 'snoozed', 'delivered', 'missed', 'dismissed'] as const
export type ReminderState = typeof reminderStates[number]

export type Reminder = {
  id: string; title: string; note: string
  localDate: string; localTime: string; timeZone: string; fireAt: number
  taskId: string | null; timeBlockId: string | null; calendarEventId: string | null
  state: ReminderState; dueAt: number | null; snoozedUntil: number | null
  deliveredAt: number | null; dismissedAt: number | null
  createdAt: number; updatedAt: number; revision: number
}
export type FireTime = { date: string; time: string; timeZone: string }
export type NewReminder = FireTime & {
  id: string; title?: string; note?: string
  taskId?: string; timeBlockId?: string; calendarEventId?: string
}
export type ReminderEdit = FireTime & { id: string; expectedRevision: number; title: string; note: string }
export type ReminderSnooze = { id: string; expectedRevision: number; minutes: number }
export type ReminderDismiss = { id: string; expectedRevision: number }
export type ReminderResult = { reminder: Reminder; changed: boolean }
export type NotificationPreferences = { notificationsEnabled: boolean; revision: number }
export type NotificationUpdate = { notificationsEnabled: boolean; expectedRevision: number }

export function isReminder(value: unknown): value is Reminder {
  if (!object(value)) return false
  const r = value
  const links = [r.taskId, r.timeBlockId, r.calendarEventId].filter(link => link !== null).length
  return isId(r.id) && isText(r.title) && r.title.trim() !== '' && isText(r.note)
    && isLocalDate(r.localDate) && isWallTime(r.localTime) && isText(r.timeZone) && isInstant(r.fireAt)
    && nullable(isId)(r.taskId) && nullable(isId)(r.timeBlockId) && nullable(isId)(r.calendarEventId) && links <= 1
    && oneOf(reminderStates)(r.state)
    && nullable(isInstant)(r.dueAt) && (r.dueAt !== null) === (r.state === 'scheduled' || r.state === 'snoozed')
    && nullable(isInstant)(r.snoozedUntil) && (r.snoozedUntil !== null) === (r.state === 'snoozed')
    && nullable(isInstant)(r.deliveredAt) && nullable(isInstant)(r.dismissedAt)
    && (r.dismissedAt !== null) === (r.state === 'dismissed')
    && isInstant(r.createdAt) && isInstant(r.updatedAt) && isRevision(r.revision)
}
export const isReminders = (value: unknown): value is Reminder[] => Array.isArray(value) && value.every(isReminder)
export const isReminderResult = (value: unknown): value is ReminderResult =>
  object(value) && isReminder(value.reminder) && isBool(value.changed)
export const isNotificationPreferences = (value: unknown): value is NotificationPreferences =>
  object(value) && Object.keys(value).length === 2 && isBool(value.notificationsEnabled) && isRevision(value.revision)

// ---- Recurring tasks ----

export const frequencies = ['daily', 'weekly', 'monthly', 'yearly'] as const
export type Frequency = typeof frequencies[number]
export const anchors = ['due', 'planned'] as const
export type Anchor = typeof anchors[number]
export const seriesStates = ['active', 'paused', 'ended'] as const
export type SeriesState = typeof seriesStates[number]
export const occurrenceStates = ['active', 'skipped', 'cancelled'] as const
export type OccurrenceState = typeof occurrenceStates[number]

/** Weekday bits: Monday = 1 … Sunday = 64. */
export type Rule = {
  frequency: Frequency; interval: number; weekdays: number
  monthDay: number | null; month: number | null
  startDate: string; untilDate: string | null; count: number | null
}
export type Template = {
  title: string; notes: string; listId: string
  priority: number | null; estimateMinutes: number | null; tags: string[]
}
export type Series = {
  id: string; template: Template; rule: Rule; anchor: Anchor; timeZone: string
  materializedThrough: string | null; state: SeriesState; createdAt: number; updatedAt: number; revision: number
}
export type Occurrence = {
  seriesId: string; occurrenceDate: string; taskId: string | null; state: OccurrenceState; detached: boolean
  taskTitle: string | null; taskStatus: 'open' | 'completed' | null; completedAt: number | null; archived: boolean
}
export type TaskRecurrence = { series: Series; occurrence: Occurrence; diverged: boolean; history: Occurrence[] }
export type NewSeries = { id: string; taskId?: string; template?: Template; rule: Rule; anchor: Anchor; timeZone: string }
export type SeriesEdit = { id: string; expectedRevision: number; template: Template; rule: Rule; anchor: Anchor }
export type SeriesStateChange = { id: string; expectedRevision: number; state: SeriesState }
export type SeriesResult = { series: Series; changed: boolean; tasksChanged: boolean }

const isCount = (min: number, max: number) => (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max

export function isRule(value: unknown): value is Rule {
  if (!object(value)) return false
  return oneOf(frequencies)(value.frequency) && isCount(1, 365)(value.interval) && isCount(0, 127)(value.weekdays)
    && nullable(isCount(1, 31))(value.monthDay) && nullable(isCount(1, 12))(value.month)
    && isLocalDate(value.startDate) && nullable(isLocalDate)(value.untilDate) && nullable(isCount(1, 1000))(value.count)
}

function isTemplate(value: unknown): value is Template {
  if (!object(value)) return false
  return isText(value.title) && isText(value.notes) && isId(value.listId)
    && nullable(isCount(1, 3))(value.priority) && nullable(isCount(1, 10080))(value.estimateMinutes)
    && Array.isArray(value.tags) && value.tags.every(isText)
}

export function isSeries(value: unknown): value is Series {
  if (!object(value)) return false
  return isId(value.id) && isTemplate(value.template) && isRule(value.rule) && oneOf(anchors)(value.anchor)
    && isText(value.timeZone) && nullable(isLocalDate)(value.materializedThrough) && oneOf(seriesStates)(value.state)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && isRevision(value.revision)
}

export function isOccurrence(value: unknown): value is Occurrence {
  if (!object(value)) return false
  return isId(value.seriesId) && isLocalDate(value.occurrenceDate) && nullable(isId)(value.taskId)
    && oneOf(occurrenceStates)(value.state) && isBool(value.detached) && nullable(isText)(value.taskTitle)
    && (value.taskStatus === null || value.taskStatus === 'open' || value.taskStatus === 'completed')
    && nullable(isInstant)(value.completedAt) && isBool(value.archived)
}

export function isTaskRecurrence(value: unknown): value is TaskRecurrence | null {
  if (value === null) return true
  if (!object(value)) return false
  return isSeries(value.series) && isOccurrence(value.occurrence) && isBool(value.diverged)
    && Array.isArray(value.history) && value.history.every(isOccurrence)
}

export const isSeriesResult = (value: unknown): value is SeriesResult =>
  object(value) && isSeries(value.series) && isBool(value.changed) && isBool(value.tasksChanged)

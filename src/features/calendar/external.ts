import { isId, isInstant, isRevision, object, type CommandError } from '../../lib/contracts'
import { command } from '../../lib/native'

export type ExternalCalendar = {
  id: string
  name: string
  timeZone: string
  enabled: boolean
  lastSyncedAt: number | null
  revision: number
  eventCount: number
}
export type SnapshotChanges = { added: number; updated: number; removed: number; unchanged: number }
export type Snapshot = { id: string; expectedRevision: number; content: string }
export type SnapshotResult = { source: ExternalCalendar; changes: SnapshotChanges }
export type ConnectInput = { id: string; name: string; timeZone: string; confirmed: boolean }
type SourceRevision = { id: string; expectedRevision: number }

const isCount = (value: unknown): value is number => Number.isSafeInteger(value) && Number(value) >= 0
const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'
export function isExternalCalendar(value: unknown): value is ExternalCalendar {
  return object(value) && isId(value.id) && typeof value.name === 'string' && value.name.trim() !== ''
    && typeof value.timeZone === 'string' && typeof value.enabled === 'boolean'
    && (value.lastSyncedAt === null || isInstant(value.lastSyncedAt))
    && isRevision(value.revision) && isCount(value.eventCount)
}
export function isSnapshotChanges(value: unknown): value is SnapshotChanges {
  return object(value) && isCount(value.added) && isCount(value.updated) && isCount(value.removed) && isCount(value.unchanged)
}
function isSnapshotResult(value: unknown): value is SnapshotResult {
  return object(value) && isExternalCalendar(value.source) && isSnapshotChanges(value.changes)
}

export const externalCalendarClient = {
  list: () => command<ExternalCalendar[]>('list_external_calendars', {}, (value): value is ExternalCalendar[] =>
    Array.isArray(value) && value.every(isExternalCalendar)),
  connect: (request: ConnectInput) => command('connect_external_calendar', { request }, isExternalCalendar),
  setEnabled: (request: SourceRevision & { enabled: boolean }) =>
    command('set_external_calendar_enabled', { request }, isExternalCalendar),
  preview: (request: Snapshot) => command('preview_external_calendar', { request }, isSnapshotChanges),
  refresh: (snapshot: Snapshot) => command('refresh_external_calendar', { request: { snapshot, confirmed: true } }, isSnapshotResult),
  remove: (request: SourceRevision) =>
    command('remove_external_calendar', { request: { ...request, confirmed: true } }, isBoolean),
}

export function snapshotSummary(changes: SnapshotChanges): string {
  return `${changes.added} added · ${changes.updated} updated · ${changes.removed} removed · ${changes.unchanged} unchanged`
}

export function snapshotError(error: CommandError): string {
  if (error.code === 'conflict') return 'The calendar changed while you were reviewing it. Choose the file again for a fresh preview.'
  if (error.code === 'permission') return 'Enable this calendar before refreshing it.'
  switch (error.field) {
    case 'uid': return 'The file has missing or duplicate event identifiers.'
    case 'snapshot': return 'Choose one complete calendar export.'
    case 'eventTimeZone': return 'The file uses a time zone Homebase couldn’t recognize.'
    case 'recurrence': return 'The file includes a recurrence or exception Homebase couldn’t synchronize.'
    case 'content':
    case 'event': return 'Homebase couldn’t read the events in this export. Check that it is a complete .ics file.'
    case 'sources': return 'Homebase supports up to eight external calendars.'
    default: return 'Homebase couldn’t finish this action. Try again.'
  }
}

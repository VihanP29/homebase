export const themes = ['system', 'light', 'dark'] as const
export type Theme = typeof themes[number]
export type Preferences = { theme: Theme; recordActivity: boolean }
export type Settings = Preferences & { revision: number }
export type SettingsUpdate = Preferences & { expectedRevision: number }

const errorCodes = ['validation', 'not_found', 'conflict', 'permission', 'unavailable', 'unexpected'] as const
export type ErrorCode = typeof errorCodes[number]
export type CommandError = { code: ErrorCode; field?: string; retryable: boolean }

/** Shared validators (lead-owned). Feature contract files import these. */
export function object(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

export function isTheme(value: unknown): value is Theme {
  return themes.some(theme => theme === value)
}

export function isRevision(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
}

export function isSettings(value: unknown): value is Settings {
  return object(value) && Object.keys(value).length === 3
    && isTheme(value.theme) && typeof value.recordActivity === 'boolean' && isRevision(value.revision)
}

export function isSettingsUpdate(value: unknown): value is SettingsUpdate {
  return object(value) && Object.keys(value).length === 3
    && isTheme(value.theme) && typeof value.recordActivity === 'boolean' && isRevision(value.expectedRevision)
}

export function commandError(value: unknown): CommandError {
  if (object(value) && typeof value.retryable === 'boolean') {
    const code = errorCodes.find(code => code === value.code)
    if (code) return { code, retryable: value.retryable }
  }
  return { code: 'unexpected', retryable: false }
}

// ---- Tasks (owner: Agent A) ----
export type TaskStatus = 'open' | 'completed'
export type Priority = 1 | 2 | 3
export type TaskList = { id: string; areaId: string; areaName: string; name: string }
export type Task = {
  id: string; listId: string; title: string; notes: string; status: TaskStatus
  priority: Priority | null; dueDate: string | null; plannedDate: string | null
  completedAt: number | null; createdAt: number; updatedAt: number; revision: number
}
export type TaskOverview = { lists: TaskList[]; tasks: Task[] }
export type NewTask = { id: string; title: string; listId?: string; priority?: Priority; dueDate?: string; plannedDate?: string }
export type TaskEdit = {
  id: string; expectedRevision: number; listId: string; title: string; notes: string
  priority: Priority | null; dueDate: string | null; plannedDate: string | null
}
export type StatusChange = { id: string; status: TaskStatus; operationId: string }
export type TaskArchive = { id: string; expectedRevision: number }

export const uuidPattern = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/
export const isId = (value: unknown): value is string => typeof value === 'string' && uuidPattern.test(value)
export const isInstant = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)

export function isLocalDate(value: unknown): value is string {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)) return false
  const [year, month, day] = value.split('-').map(Number)
  const date = new Date(Date.UTC(year, month - 1, day))
  return year >= 1 && date.getUTCFullYear() === year && date.getUTCMonth() === month - 1 && date.getUTCDate() === day
}

export const nullable = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T | null =>
  value === null || check(value)
const isPriority = (value: unknown): value is Priority => value === 1 || value === 2 || value === 3

export function isTask(value: unknown): value is Task {
  return object(value) && Object.keys(value).length === 12
    && isId(value.id) && isId(value.listId) && typeof value.title === 'string' && value.title.trim().length > 0
    && typeof value.notes === 'string' && (value.status === 'open' || value.status === 'completed')
    && nullable(isPriority)(value.priority) && nullable(isLocalDate)(value.dueDate)
    && nullable(isLocalDate)(value.plannedDate) && nullable(isInstant)(value.completedAt)
    && (value.status === 'completed') === (value.completedAt !== null)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && isRevision(value.revision)
}

function isTaskList(value: unknown): value is TaskList {
  return object(value) && Object.keys(value).length === 4 && isId(value.id) && isId(value.areaId)
    && typeof value.areaName === 'string' && typeof value.name === 'string'
}

export function isTaskOverview(value: unknown): value is TaskOverview {
  return object(value) && Object.keys(value).length === 2
    && Array.isArray(value.lists) && value.lists.every(isTaskList)
    && Array.isArray(value.tasks) && value.tasks.every(isTask)
}

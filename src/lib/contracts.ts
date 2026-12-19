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
    // Keep the field so views can say which input was refused (e.g. a cycle).
    if (code) return typeof value.field === 'string' && value.field.length > 0 && value.field.length <= 64
      ? { code, field: value.field, retryable: value.retryable }
      : { code, retryable: value.retryable }
  }
  return { code: 'unexpected', retryable: false }
}

// ---- Tasks (owner: Agent A) ----
export type TaskStatus = 'open' | 'completed'
export type Priority = 1 | 2 | 3
/** Kanban stage of an open task. Completed tasks are the Done column. */
export type Stage = 'todo' | 'doing'
export const areaColors = ['classes', 'personal', 'career', 'projects', 'learning', 'life_admin'] as const
export type AreaColor = typeof areaColors[number]
export type Area = { id: string; name: string; color: AreaColor | null; sortOrder: number; revision: number }
export type TaskList = { id: string; areaId: string; areaName: string; name: string; sortOrder: number; revision: number }
export type Task = {
  id: string; listId: string; title: string; notes: string; status: TaskStatus
  priority: Priority | null; dueDate: string | null; plannedDate: string | null
  completedAt: number | null; createdAt: number; updatedAt: number; revision: number
  parentTaskId: string | null; estimateMinutes: number | null; someday: boolean; stage: Stage
  /** Display names ordered by normalized name. */
  tags: string[]
}
export type Tag = { id: string; name: string }
/** `taskId` is blocked by `dependsOnTaskId`. */
export type Dependency = { taskId: string; dependsOnTaskId: string }
export type TaskOverview = { areas: Area[]; lists: TaskList[]; tasks: Task[]; tags: Tag[]; dependencies: Dependency[] }
export type NewTask = {
  id: string; title: string; listId?: string; priority?: Priority; dueDate?: string; plannedDate?: string
  parentTaskId?: string; notes?: string; estimateMinutes?: number; someday?: boolean; stage?: Stage; tags?: string[]
}
export type TaskEdit = {
  id: string; expectedRevision: number; listId: string; title: string; notes: string
  priority: Priority | null; dueDate: string | null; plannedDate: string | null
  parentTaskId: string | null; estimateMinutes: number | null; someday: boolean; stage: Stage; tags: string[]
}
export type StatusChange = { id: string; status: TaskStatus; operationId: string }
export type StageChange = { id: string; stage: Stage }
export type TaskArchive = { id: string; expectedRevision: number }
export type TaskDuplicate = { id: string; newId: string }
export type DependencyChange = { taskId: string; dependsOnTaskId: string }
export type MoveTasks = { ids: string[]; listId: string; beforeId?: string }
/** Planned date or Someday for a selection; deadlines never change. */
export type Reschedule = { ids: string[]; plannedDate: string | null; someday: boolean }
export type StatusChanges = { changes: StatusChange[] }
export type TaskIds = { ids: string[] }
export type TaskRestore = { id: string; listId?: string }
export type Transition = { id: string; fromStatus: TaskStatus; toStatus: TaskStatus; changedAt: number }
export type ArchivedTasks = {
  areas: { area: Area; archivedAt: number }[]
  lists: { list: TaskList; archivedAt: number }[]
  tasks: { task: Task; archivedAt: number }[]
}
export type NewArea = { id: string; name: string; color?: AreaColor | null }
export type AreaEdit = { id: string; expectedRevision: number; name: string; color: AreaColor | null }
export type NewList = { id: string; areaId: string; name: string }
export type ListEdit = { id: string; expectedRevision: number; areaId: string; name: string }
export type AreaOrder = { ids: string[] }
export type ListOrder = { areaId: string; ids: string[] }
export type ContainerArchive = { id: string; expectedRevision: number; archived: boolean }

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
const isStatus = (value: unknown): value is TaskStatus => value === 'open' || value === 'completed'
export const isStage = (value: unknown): value is Stage => value === 'todo' || value === 'doing'
export const isAreaColor = (value: unknown): value is AreaColor => areaColors.some(color => color === value)
const isEstimate = (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= 1 && value <= 10080
const isTagName = (value: unknown): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= 60
const isName = (value: unknown): value is string => typeof value === 'string' && value.trim().length > 0
const isOrder = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export function isTask(value: unknown): value is Task {
  return object(value) && Object.keys(value).length === 17
    && isId(value.id) && isId(value.listId) && typeof value.title === 'string' && value.title.trim().length > 0
    && typeof value.notes === 'string' && isStatus(value.status)
    && nullable(isPriority)(value.priority) && nullable(isLocalDate)(value.dueDate)
    && nullable(isLocalDate)(value.plannedDate) && nullable(isInstant)(value.completedAt)
    && (value.status === 'completed') === (value.completedAt !== null)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && isRevision(value.revision)
    && nullable(isId)(value.parentTaskId) && value.parentTaskId !== value.id
    && nullable(isEstimate)(value.estimateMinutes) && typeof value.someday === 'boolean'
    && !(value.someday && value.plannedDate !== null) && isStage(value.stage) && arrayOf(isTagName)(value.tags)
}

export function isArea(value: unknown): value is Area {
  return object(value) && Object.keys(value).length === 5 && isId(value.id) && isName(value.name)
    && nullable(isAreaColor)(value.color) && isOrder(value.sortOrder) && isRevision(value.revision)
}

export function isTaskList(value: unknown): value is TaskList {
  return object(value) && Object.keys(value).length === 6 && isId(value.id) && isId(value.areaId)
    && typeof value.areaName === 'string' && isName(value.name) && isOrder(value.sortOrder) && isRevision(value.revision)
}

const isTag = (value: unknown): value is Tag =>
  object(value) && Object.keys(value).length === 2 && isId(value.id) && isTagName(value.name)
const isDependency = (value: unknown): value is Dependency =>
  object(value) && Object.keys(value).length === 2 && isId(value.taskId) && isId(value.dependsOnTaskId)
  && value.taskId !== value.dependsOnTaskId

export function isTaskOverview(value: unknown): value is TaskOverview {
  return object(value) && Object.keys(value).length === 5
    && arrayOf(isArea)(value.areas) && arrayOf(isTaskList)(value.lists) && arrayOf(isTask)(value.tasks)
    && arrayOf(isTag)(value.tags) && arrayOf(isDependency)(value.dependencies)
}

export const isTasks = arrayOf(isTask)

export function isTransition(value: unknown): value is Transition {
  return object(value) && Object.keys(value).length === 4 && isId(value.id) && isStatus(value.fromStatus)
    && isStatus(value.toStatus) && value.fromStatus !== value.toStatus && isInstant(value.changedAt)
}
export const isTransitions = arrayOf(isTransition)

const archivedEntry = <K extends string, T>(key: K, check: (value: unknown) => value is T) =>
  (value: unknown): value is { [P in K]: T } & { archivedAt: number } =>
    object(value) && Object.keys(value).length === 2 && check(value[key]) && isInstant(value.archivedAt)

export function isArchivedTasks(value: unknown): value is ArchivedTasks {
  return object(value) && Object.keys(value).length === 3
    && arrayOf(archivedEntry('area', isArea))(value.areas)
    && arrayOf(archivedEntry('list', isTaskList))(value.lists)
    && arrayOf(archivedEntry('task', isTask))(value.tasks)
}

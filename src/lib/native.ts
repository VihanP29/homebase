import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import {
  commandError, isArchivedTasks, isArea, isSettings, isTask, isTaskList, isTaskOverview, isTasks, isTransitions,
  type Area, type AreaEdit, type AreaOrder, type ArchivedTasks, type ContainerArchive, type DependencyChange, type ListEdit,
  type ListOrder, type MoveTasks, type NewArea, type NewList, type NewTask, type Reschedule, type Settings,
  type SettingsUpdate, type StageChange, type StatusChange, type StatusChanges, type Task, type TaskArchive,
  type TaskDuplicate, type TaskEdit, type TaskIds, type TaskList, type TaskOverview, type TaskRestore, type Transition,
} from './contracts'

/** Typed native command call. Feature clients (capture, layout, search) use this. */
export async function command<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false }
  try {
    const result = await invoke<unknown>(name, args)
    if (!valid(result)) throw { code: 'unexpected', retryable: false }
    return result
  } catch (error) {
    throw commandError(error)
  }
}

export const isNull = (value: unknown): value is null => value === null

export const settingsClient = {
  read: () => command<Settings>('get_settings', undefined, isSettings),
  update: (update: SettingsUpdate) => command<Settings>('update_settings', { update }, isSettings),
}

/** Opens a validated http(s) link in the default browser (main window only). */
export const openExternal = (url: string) => command<null>('open_external_url', { url }, isNull)

// Owner: Agent A
export const taskClient = {
  overview: () => command<TaskOverview>('get_tasks', undefined, isTaskOverview),
  archived: () => command<ArchivedTasks>('get_archived_tasks', undefined, isArchivedTasks),
  history: (id: string) => command<Transition[]>('get_task_history', { id }, isTransitions),
  create: (task: NewTask) => command<Task>('create_task', { task }, isTask),
  edit: (edit: TaskEdit) => command<Task>('edit_task', { edit }, isTask),
  setStatus: (change: StatusChange) => command<Task>('set_task_status', { change }, isTask),
  setStage: (change: StageChange) => command<Task>('set_task_stage', { change }, isTask),
  archive: (archive: TaskArchive) => command<null>('archive_task', { archive }, isNull),
  duplicate: (request: TaskDuplicate) => command<Task>('duplicate_task', { request }, isTask),
  addDependency: (change: DependencyChange) => command<null>('add_task_dependency', { change }, isNull),
  removeDependency: (change: DependencyChange) => command<null>('remove_task_dependency', { change }, isNull),
  move: (request: MoveTasks) => command<null>('move_tasks', { request }, isNull),
  reschedule: (request: Reschedule) => command<null>('reschedule_tasks', { request }, isNull),
  setStatuses: (request: StatusChanges) => command<Task[]>('set_tasks_status', { request }, isTasks),
  archiveMany: (request: TaskIds) => command<null>('archive_tasks', { request }, isNull),
  restore: (request: TaskRestore) => command<Task>('restore_task', { request }, isTask),
  deleteMany: (request: TaskIds) => command<null>('delete_tasks', { request }, isNull),
  createArea: (area: NewArea) => command<Area>('create_area', { area }, isArea),
  editArea: (edit: AreaEdit) => command<Area>('edit_area', { edit }, isArea),
  reorderAreas: (order: AreaOrder) => command<null>('reorder_areas', { order }, isNull),
  setAreaArchived: (change: ContainerArchive) => command<null>('set_area_archived', { change }, isNull),
  createList: (list: NewList) => command<TaskList>('create_list', { list }, isTaskList),
  editList: (edit: ListEdit) => command<TaskList>('edit_list', { edit }, isTaskList),
  reorderLists: (order: ListOrder) => command<null>('reorder_lists', { order }, isNull),
  setListArchived: (change: ContainerArchive) => command<null>('set_list_archived', { change }, isNull),
}

/** Matches the Rust `emit_changed` scopes. Events reach every Homebase window. */
/** M2: `schedule` (lead), `calendar` (E), `planner` (F), `reminders` (G). */
export type ChangeScope = 'settings' | 'tasks' | 'capture' | 'layout' | 'search' | 'schedule' | 'calendar' | 'planner' | 'reminders' | 'projects' | 'boards' | 'resources' | 'learning' | 'explore' | 'recommendations' | 'journal' | 'timeline' | 'reviews' | 'goals' | 'finance' | 'shopping' | 'weather' | 'utilities'

export async function listenForChange(scope: ChangeScope, callback: () => void): Promise<() => void> {
  if (!isTauri()) return () => {}
  return getCurrentWebviewWindow().listen<{ scope: string }>('homebase://changed', ({ payload }) => {
    if (payload?.scope === scope) callback()
  })
}

export const listenForSettingsChange = (callback: () => void) => listenForChange('settings', callback)

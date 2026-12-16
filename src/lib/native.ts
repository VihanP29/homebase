import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import {
  commandError, isSettings, isTask, isTaskOverview,
  type NewTask, type Settings, type SettingsUpdate, type StatusChange, type Task, type TaskArchive, type TaskEdit, type TaskOverview,
} from './contracts'

async function command<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false }
  try {
    const result = await invoke<unknown>(name, args)
    if (!valid(result)) throw { code: 'unexpected', retryable: false }
    return result
  } catch (error) {
    throw commandError(error)
  }
}

const isNull = (value: unknown): value is null => value === null

export const settingsClient = {
  read: () => command<Settings>('get_settings', undefined, isSettings),
  update: (update: SettingsUpdate) => command<Settings>('update_settings', { update }, isSettings),
}

export const taskClient = {
  overview: () => command<TaskOverview>('get_tasks', undefined, isTaskOverview),
  create: (task: NewTask) => command<Task>('create_task', { task }, isTask),
  edit: (edit: TaskEdit) => command<Task>('edit_task', { edit }, isTask),
  setStatus: (change: StatusChange) => command<Task>('set_task_status', { change }, isTask),
  archive: (archive: TaskArchive) => command<null>('archive_task', { archive }, isNull),
}

export type ChangeScope = 'settings' | 'tasks'

export async function listenForChange(scope: ChangeScope, callback: () => void): Promise<() => void> {
  if (!isTauri()) return () => {}
  return getCurrentWebviewWindow().listen<{ scope: string }>('homebase://changed', ({ payload }) => {
    if (payload?.scope === scope) callback()
  })
}

export const listenForSettingsChange = (callback: () => void) => listenForChange('settings', callback)

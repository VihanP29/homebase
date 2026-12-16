import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import {
  commandError, isSettings, isTask, isTaskOverview,
  type NewTask, type Settings, type SettingsUpdate, type StatusChange, type Task, type TaskArchive, type TaskEdit, type TaskOverview,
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
  create: (task: NewTask) => command<Task>('create_task', { task }, isTask),
  edit: (edit: TaskEdit) => command<Task>('edit_task', { edit }, isTask),
  setStatus: (change: StatusChange) => command<Task>('set_task_status', { change }, isTask),
  archive: (archive: TaskArchive) => command<null>('archive_task', { archive }, isNull),
}

/** Matches the Rust `emit_changed` scopes. Events reach every Homebase window. */
export type ChangeScope = 'settings' | 'tasks' | 'capture' | 'layout' | 'search'

export async function listenForChange(scope: ChangeScope, callback: () => void): Promise<() => void> {
  if (!isTauri()) return () => {}
  return getCurrentWebviewWindow().listen<{ scope: string }>('homebase://changed', ({ payload }) => {
    if (payload?.scope === scope) callback()
  })
}

export const listenForSettingsChange = (callback: () => void) => listenForChange('settings', callback)

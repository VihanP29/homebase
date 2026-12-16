import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { commandError, isSettings, type Settings, type SettingsUpdate } from './contracts'

async function settingsCommand(name: string, args?: Record<string, unknown>): Promise<Settings> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false }
  try {
    const result = await invoke<unknown>(name, args)
    if (!isSettings(result)) throw { code: 'unexpected', retryable: false }
    return result
  } catch (error) {
    throw commandError(error)
  }
}

export const settingsClient = {
  read: () => settingsCommand('get_settings'),
  update: (update: SettingsUpdate) => settingsCommand('update_settings', { update }),
}

export async function listenForSettingsChange(callback: () => void): Promise<() => void> {
  if (!isTauri()) return () => {}
  return getCurrentWebviewWindow().listen<{ scope: string }>('homebase://changed', ({ payload }) => {
    if (payload?.scope === 'settings') callback()
  })
}

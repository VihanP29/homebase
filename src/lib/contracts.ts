export const themes = ['system', 'light', 'dark'] as const
export type Theme = typeof themes[number]
export type Preferences = { theme: Theme; recordActivity: boolean }
export type Settings = Preferences & { revision: number }
export type SettingsUpdate = Preferences & { expectedRevision: number }

const errorCodes = ['validation', 'not_found', 'conflict', 'permission', 'unavailable', 'unexpected'] as const
export type ErrorCode = typeof errorCodes[number]
export type CommandError = { code: ErrorCode; field?: string; retryable: boolean }

function object(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

export function isTheme(value: unknown): value is Theme {
  return themes.some(theme => theme === value)
}

function isRevision(value: unknown): value is number {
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

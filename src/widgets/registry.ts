import type { ComponentType } from 'react'

export type WidgetInstance = { id: string; type: string; configVersion: number; config: unknown }
export type SettingWidgetConfig = { title: string; field: 'theme' | 'recordActivity' }

export type WidgetDefinition = {
  id: string
  size: { minColumns: number; defaultColumns: number; maxColumns: number }
  version: number
  privacy: 'local'
  decode: (version: number, input: unknown) => SettingWidgetConfig | undefined
  View: ComponentType<{ config: SettingWidgetConfig }>
}

export function decodeSettingWidget(version: number, input: unknown): SettingWidgetConfig | undefined {
  if (input === null || typeof input !== 'object' || Array.isArray(input)) return
  const data: Record<string, unknown> = { ...input }
  if (version === 0 && typeof data.name === 'string') {
    return decodeSettingWidget(1, { title: data.name, field: 'theme' })
  }
  if (version !== 1 || Object.keys(data).length !== 2
      || typeof data.title !== 'string' || data.title.trim().length === 0 || data.title.length > 60
      || (data.field !== 'theme' && data.field !== 'recordActivity')) return
  return { title: data.title, field: data.field }
}

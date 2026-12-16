import type { ComponentType } from 'react'

export type WidgetInstance = { id: string; type: string; configVersion: number; config: unknown }
export type SettingWidgetConfig = { title: string; field: 'theme' | 'recordActivity' }
export type TaskWidgetConfig = { title: string; filter: 'today' | 'priority'; limit: number }

export type WidgetDefinition<C extends { title: string }> = {
  id: string
  size: { minColumns: number; defaultColumns: number; maxColumns: number }
  version: number
  privacy: 'local'
  decode: (version: number, input: unknown) => C | undefined
  View: ComponentType<{ config: C }>
}

function record(input: unknown): Record<string, unknown> | undefined {
  return input !== null && typeof input === 'object' && !Array.isArray(input) ? { ...input } : undefined
}

const validTitle = (value: unknown): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= 60

export function decodeSettingWidget(version: number, input: unknown): SettingWidgetConfig | undefined {
  const data = record(input)
  if (!data) return
  if (version === 0 && typeof data.name === 'string') {
    return decodeSettingWidget(1, { title: data.name, field: 'theme' })
  }
  if (version !== 1 || Object.keys(data).length !== 2 || !validTitle(data.title)
      || (data.field !== 'theme' && data.field !== 'recordActivity')) return
  return { title: data.title, field: data.field }
}

export function decodeTaskWidget(version: number, input: unknown): TaskWidgetConfig | undefined {
  const data = record(input)
  if (!data || version !== 1 || Object.keys(data).length !== 3 || !validTitle(data.title)
      || (data.filter !== 'today' && data.filter !== 'priority')
      || typeof data.limit !== 'number' || !Number.isInteger(data.limit) || data.limit < 1 || data.limit > 50) return
  return { title: data.title, filter: data.filter, limit: data.limit }
}

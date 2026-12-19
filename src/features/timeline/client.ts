// Owner: Agent P (M5). Typed native calls for the timeline. Errors keep their
// `field` so a refused value reads differently from a stale revision.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import { isNull } from '../../lib/native'
import {
  isBoolean, isEntry, isEntryResult, isExportResult, isHeatmapView, isTimelineSettings, isTimelineView,
  type Entry, type EntryDelete, type EntryEdit, type EntryResult, type EventDelete, type EventHidden,
  type ExportRequest, type ExportResult, type HeatmapQuery, type HeatmapView, type NewEntry, type PolicyUpdate,
  type TimelineQuery, type TimelineSettings, type TimelineView,
} from './contracts'

export type TimelineError = CaptureError

async function call<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies TimelineError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies TimelineError
  return result
}

export const timelineClient = {
  timeline: (query: TimelineQuery) => call<TimelineView>('get_timeline', { query }, isTimelineView),
  heatmap: (query: HeatmapQuery) => call<HeatmapView>('get_timeline_heatmap', { query }, isHeatmapView),
  settings: () => call<TimelineSettings>('get_timeline_settings', undefined, isTimelineSettings),
  updateSettings: (update: PolicyUpdate) => call<TimelineSettings>('update_timeline_settings', { update }, isTimelineSettings),
  createEntry: (entry: NewEntry) => call<EntryResult>('create_timeline_entry', { entry }, isEntryResult),
  editEntry: (edit: EntryEdit) => call<Entry>('edit_timeline_entry', { edit }, isEntry),
  deleteEntry: (request: EntryDelete) => call<null>('delete_timeline_entry', { request }, isNull),
  setHidden: (change: EventHidden) => call<boolean>('set_timeline_event_hidden', { change }, isBoolean),
  deleteEvent: (request: EventDelete) => call<null>('delete_timeline_event', { request }, isNull),
  export: (request: ExportRequest) => call<ExportResult>('export_timeline', { request }, isExportResult),
}

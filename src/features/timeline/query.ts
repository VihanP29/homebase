// Owner: Agent P (M5). Shared timeline queries and mutations. The Timeline
// page, the recent-activity widget and the Settings card read the same cache.
import { useEffect } from 'react'
import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { timelineClient, type TimelineError } from './client'
import type {
  Entry, EntryDelete, EntryEdit, EntryResult, EventDelete, EventHidden, ExportRequest, ExportResult, HeatmapQuery,
  HeatmapView, NewEntry, PolicyUpdate, TimelineQuery, TimelineSettings, TimelineView,
} from './contracts'

export const timelineKey = ['timeline'] as const
export const timelineViewKey = (query: TimelineQuery) => ['timeline', 'view', query] as const
export const heatmapKey = (query: HeatmapQuery) => ['timeline', 'heatmap', query] as const
export const timelineSettingsKey = ['timeline', 'settings'] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: timelineKey })

export const useTimeline = (query: TimelineQuery, enabled = true) => useQuery<TimelineView, TimelineError>({
  ...localReadOptions, queryKey: timelineViewKey(query), queryFn: () => timelineClient.timeline(query),
  placeholderData: keepPreviousData, enabled,
})

export const useHeatmap = (query: HeatmapQuery) => useQuery<HeatmapView, TimelineError>({
  ...localReadOptions, queryKey: heatmapKey(query), queryFn: () => timelineClient.heatmap(query),
  placeholderData: keepPreviousData,
})

export const useTimelineSettings = () => useQuery<TimelineSettings, TimelineError>({
  ...localReadOptions, queryKey: timelineSettingsKey, queryFn: timelineClient.settings,
})

function write<V, R>(client: QueryClient, fn: (value: V) => Promise<R>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => invalidate(client),
  }
}

export function useUpdateTimelineSettings() {
  const client = useQueryClient()
  return useMutation<TimelineSettings, TimelineError, PolicyUpdate>({
    ...write(client, timelineClient.updateSettings),
    onSuccess: settings => { client.setQueryData(timelineSettingsKey, settings) },
  })
}

export const useCreateEntry = () =>
  useMutation<EntryResult, TimelineError, NewEntry>(write(useQueryClient(), timelineClient.createEntry))
export const useEditEntry = () =>
  useMutation<Entry, TimelineError, EntryEdit>(write(useQueryClient(), timelineClient.editEntry))
export const useDeleteEntry = () =>
  useMutation<null, TimelineError, EntryDelete>(write(useQueryClient(), timelineClient.deleteEntry))
export const useSetEventHidden = () =>
  useMutation<boolean, TimelineError, EventHidden>(write(useQueryClient(), timelineClient.setHidden))
export const useDeleteEvent = () =>
  useMutation<null, TimelineError, EventDelete>(write(useQueryClient(), timelineClient.deleteEvent))
/** Read-only: nothing to reconcile. */
export const useExportTimeline = () =>
  useMutation<ExportResult, TimelineError, ExportRequest>({ ...localWriteOptions, mutationFn: timelineClient.export })

/** Scopes whose changes can add, retitle or remove timeline items. */
export const timelineScopes = [
  'timeline', 'tasks', 'projects', 'learning', 'resources', 'explore', 'settings',
  'journal', 'reviews', 'goals', 'capture', 'planner', 'shopping', 'finance',
] as const satisfies readonly ChangeScope[]

/** Refetch on change events, focus and reconnection. Mounted once in App.tsx. */
export function useTimelineEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidate(client) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const scope of timelineScopes) {
      listenForChange(scope, refresh).then(unlisten => {
        if (disposed) unlisten()
        else removers.push(unlisten)
      }).catch(() => { /* Focus and explicit retry still reconcile. */ })
    }
    return () => {
      disposed = true
      removers.forEach(remove => remove())
      window.removeEventListener('online', refresh)
      window.removeEventListener('focus', refresh)
    }
  }, [client])
}

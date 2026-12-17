import { useEffect } from 'react'
import { mutationOptions, queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange } from '../../lib/native'
import { systemZone } from '../../lib/time'
import { searchKey as searchKeyRoot } from '../search/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { calendarClient } from './client'
import type {
  CalendarEvent, EventDelete, EventEdit, EventMove, EventResult, ImportReport, NewEvent, Occurrence, OccurrenceRange, TaskExport,
} from './contracts'

/** Every calendar query lives under this key (owner: Agent E). */
export const calendarKey = ['calendar'] as const
export const occurrencesKey = (from: string, to: string, zone: string) => [...calendarKey, 'occurrences', from, to, zone] as const
export const eventKey = (id: string) => [...calendarKey, 'event', id] as const

/** Expanded occurrences overlapping local dates `[from, to)` in the system zone. */
export function occurrencesReadOptions(from: string, to: string, zone = systemZone()) {
  return queryOptions<OccurrenceRange, CommandError>({
    ...localReadOptions,
    queryKey: occurrencesKey(from, to, zone),
    queryFn: () => calendarClient.range({ from, to, timeZone: zone }),
  })
}

export const useOccurrences = (from: string, to: string) => useQuery(occurrencesReadOptions(from, to))

export const useCalendarEvent = (id: string | null) => useQuery<CalendarEvent | null, CommandError>({
  ...localReadOptions,
  queryKey: eventKey(id ?? 'none'),
  queryFn: () => calendarClient.event(id!),
  enabled: id !== null,
})

const reconcile = (client: QueryClient) => ({
  // A failure can follow a commit whose reply was lost; always reconcile.
  onSettled: () => Promise.all([
    client.invalidateQueries({ queryKey: calendarKey }),
    client.invalidateQueries({ queryKey: searchKeyRoot }),
  ]),
})

export const createEventOptions = (client: QueryClient) =>
  mutationOptions<EventResult, CommandError, NewEvent>({ ...localWriteOptions, mutationFn: calendarClient.create, ...reconcile(client) })

export const editEventOptions = (client: QueryClient) =>
  mutationOptions<EventResult, CommandError, EventEdit>({ ...localWriteOptions, mutationFn: calendarClient.edit, ...reconcile(client) })

export const deleteEventOptions = (client: QueryClient) =>
  mutationOptions<boolean, CommandError, EventDelete>({ ...localWriteOptions, mutationFn: calendarClient.remove, ...reconcile(client) })

/** Move or resize with an optimistic preview of the dragged occurrence. */
export function moveEventOptions(client: QueryClient) {
  type Context = { previous: [readonly unknown[], OccurrenceRange | undefined][] }
  return mutationOptions<EventResult, CommandError, EventMove & { preview?: Pick<Occurrence, 'startMs' | 'endMs' | 'startDate' | 'endDate'> }, Context>({
    ...localWriteOptions,
    mutationFn: ({ preview: _preview, ...change }) => calendarClient.move(change),
    onMutate: async change => {
      const key = [...calendarKey, 'occurrences']
      await client.cancelQueries({ queryKey: key })
      const previous = client.getQueriesData<OccurrenceRange>({ queryKey: key })
      if (change.preview) {
        const preview = change.preview
        client.setQueriesData<OccurrenceRange>({ queryKey: key }, current => current && {
          ...current,
          occurrences: current.occurrences.map(item => item.eventId === change.id
            && (change.scope !== 'occurrence' || item.occurrenceDate === change.occurrenceDate)
            && (change.scope === 'occurrence' || item.occurrenceDate === change.occurrenceDate || !item.recurring)
            ? { ...item, ...preview } : item),
        })
      }
      return { previous }
    },
    onError: (_error, _change, context) => context?.previous.forEach(([key, data]) => client.setQueryData(key, data)),
    ...reconcile(client),
  })
}

export const importOptions = (client: QueryClient) =>
  mutationOptions<ImportReport, CommandError, { content: string; timeZone: string }>({
    ...localWriteOptions,
    mutationFn: ({ content, timeZone }) => calendarClient.importIcs(content, timeZone),
    ...reconcile(client),
  })

export const useCreateEvent = () => useMutation(createEventOptions(useQueryClient()))
export const useEditEvent = () => useMutation(editEventOptions(useQueryClient()))
export const useDeleteEvent = () => useMutation(deleteEventOptions(useQueryClient()))
export const useMoveEvent = () => useMutation(moveEventOptions(useQueryClient()))
export const useImportIcs = () => useMutation(importOptions(useQueryClient()))
export const useExportIcs = () => useMutation<string, CommandError, TaskExport>({ ...localWriteOptions, mutationFn: calendarClient.exportIcs })

/** Refresh calendar data when any window commits a calendar change. Mount once (App). */
export function useCalendarEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    let stop: (() => void) | undefined
    void listenForChange('calendar', () => client.invalidateQueries({ queryKey: calendarKey })).then(unlisten => {
      if (active) stop = unlisten
      else unlisten()
    }).catch(() => { /* Focus refetch and explicit retry still reconcile. */ })
    return () => {
      active = false
      stop?.()
    }
  }, [client])
}

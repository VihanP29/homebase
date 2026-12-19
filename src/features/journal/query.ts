// Owner: Agent O (M5). Journal queries and mutations. The Journal page and the
// Home widget read the same SQLite rows through these keys; the widget reads
// only the textless status.
import { useEffect } from 'react'
import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { journalClient, type JournalError } from './client'
import type {
  ArchiveChange, CreateResult, DayActivity, DayActivityQuery, DeleteRequest, DeleteResult, Entry, EntryEdit,
  JournalMonth, JournalStatus, LinkTarget, LinkTargetQuery, NewEntry, NewTemplate, SearchHit, Template,
  TemplateDelete, TemplateEdit,
} from './contracts'

export const journalKey = ['journal'] as const
export const monthKey = (month: string, includeArchived: boolean) => ['journal', 'month', month, includeArchived] as const
export const entryKey = (id: string) => ['journal', 'entry', id] as const
export const statusKey = (date: string) => ['journal', 'status', date] as const
export const templatesKey = ['journal', 'templates'] as const
export const searchKey = (query: string, includeArchived: boolean) => ['journal', 'search', query, includeArchived] as const
export const targetsKey = (query: string) => ['journal', 'targets', query] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: journalKey })

export const useJournalMonth = (month: string, includeArchived = false) => useQuery<JournalMonth, JournalError>({
  ...localReadOptions, queryKey: monthKey(month, includeArchived),
  queryFn: () => journalClient.month({ month, includeArchived }), placeholderData: keepPreviousData,
})

export const useJournalEntry = (id: string | null) => useQuery<Entry, JournalError>({
  ...localReadOptions, queryKey: entryKey(id ?? 'none'), queryFn: () => journalClient.entry(id!), enabled: id !== null,
})

/** Counts and dates only: the Home widget never receives entry text. */
export const useJournalStatus = (date: string) => useQuery<JournalStatus, JournalError>({
  ...localReadOptions, queryKey: statusKey(date), queryFn: () => journalClient.status(date),
})

export const useJournalTemplates = () => useQuery<Template[], JournalError>({
  ...localReadOptions, queryKey: templatesKey, queryFn: journalClient.templates,
})

/** In-page private search; idle until the query has text. */
export const useJournalSearch = (query: string, includeArchived = false) => useQuery<SearchHit[], JournalError>({
  ...localReadOptions, queryKey: searchKey(query.trim(), includeArchived),
  queryFn: () => journalClient.search({ query: query.trim(), includeArchived }),
  enabled: query.trim().length > 0, placeholderData: keepPreviousData,
})

export const useLinkTargets = (query: string, enabled: boolean) => useQuery<LinkTarget[], JournalError>({
  ...localReadOptions, queryKey: targetsKey(query.trim()),
  queryFn: () => journalClient.linkTargets({ query: query.trim() } satisfies LinkTargetQuery),
  enabled, placeholderData: keepPreviousData,
})

/** Fetched only when the user asks to insert a day's activity. */
export function useDayActivity() {
  return useMutation<DayActivity, JournalError, DayActivityQuery>({
    ...localWriteOptions, mutationFn: journalClient.dayActivity,
  })
}

function entryMutation<V>(client: QueryClient, fn: (value: V) => Promise<Entry>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (entry: Entry) => { client.setQueryData(entryKey(entry.id), entry) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => invalidate(client),
  }
}

export function useCreateEntry() {
  const client = useQueryClient()
  return useMutation<CreateResult, JournalError, NewEntry>({
    ...localWriteOptions,
    mutationFn: journalClient.create,
    onSuccess: result => { client.setQueryData(entryKey(result.entry.id), result.entry) },
    onSettled: () => invalidate(client),
  })
}

export const useEditEntry = () =>
  useMutation<Entry, JournalError, EntryEdit>(entryMutation(useQueryClient(), journalClient.edit))
export const useArchiveEntry = () =>
  useMutation<Entry, JournalError, ArchiveChange>(entryMutation(useQueryClient(), journalClient.archive))

export function useDeleteEntry() {
  const client = useQueryClient()
  return useMutation<DeleteResult, JournalError, DeleteRequest>({
    ...localWriteOptions,
    mutationFn: journalClient.delete,
    onSuccess: result => { client.removeQueries({ queryKey: entryKey(result.id) }) },
    onSettled: () => invalidate(client),
  })
}

function templateMutation<V, R>(client: QueryClient, fn: (value: V) => Promise<R>) {
  return { ...localWriteOptions, mutationFn: fn, onSettled: () => client.invalidateQueries({ queryKey: templatesKey }) }
}

export const useCreateTemplate = () =>
  useMutation<Template, JournalError, NewTemplate>(templateMutation(useQueryClient(), journalClient.createTemplate))
export const useEditTemplate = () =>
  useMutation<Template, JournalError, TemplateEdit>(templateMutation(useQueryClient(), journalClient.editTemplate))
export const useDeleteTemplate = () =>
  useMutation<boolean, JournalError, TemplateDelete>(templateMutation(useQueryClient(), journalClient.deleteTemplate))

/**
 * Refetch on change events (journal; link targets' workspaces for resolved
 * titles), focus and reconnection. Mounted once in App.tsx.
 */
export function useJournalEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidate(client) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const scope of ['journal', 'tasks', 'projects', 'learning', 'resources', 'calendar', 'goals'] satisfies ChangeScope[]) {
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

// Owner: Agent L (M4). Shared Explore queries and mutations. The Explore page,
// the saved-places widget and the Inbox conversion read and update the same
// cache entry.
import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { captureKey } from '../capture/query'
import { projectsKey } from '../projects/query'
import { resourcesKey } from '../resources/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { exploreClient, type ExploreError } from './client'
import type {
  ArchiveChange, BookmarkChange, ConversionResult, ConvertExplore, CreateResult, ExploreEdit, ExploreInboxConversion,
  ExploreItem, ExploreOverview, InboxToExplore, LibrarySave, NewExploreItem, SaveResult, StateChange,
} from './contracts'
import { mergeItem } from './logic'

export const exploreKey = ['explore'] as const
export const overviewKey = ['explore', 'overview'] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: exploreKey })
const merge = (client: QueryClient, item: ExploreItem) =>
  client.setQueryData<ExploreOverview>(overviewKey, current => mergeItem(current, item))

export const useExplore = () => useQuery<ExploreOverview, ExploreError>({
  ...localReadOptions, queryKey: overviewKey, queryFn: exploreClient.overview,
})

function itemMutation<V>(client: QueryClient, fn: (value: V) => Promise<ExploreItem>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (item: ExploreItem) => { merge(client, item) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => invalidate(client),
  }
}

export function useCreateExplore() {
  const client = useQueryClient()
  return useMutation<CreateResult, ExploreError, NewExploreItem>({
    ...localWriteOptions,
    mutationFn: exploreClient.create,
    onSuccess: result => { merge(client, result.item) },
    onSettled: (_result, _error, request) => {
      void invalidate(client)
      if (request.libraryResourceId) void client.invalidateQueries({ queryKey: resourcesKey })
    },
  })
}

export const useEditExplore = () =>
  useMutation<ExploreItem, ExploreError, ExploreEdit>(itemMutation(useQueryClient(), exploreClient.edit))
export const useBookmarkExplore = () =>
  useMutation<ExploreItem, ExploreError, BookmarkChange>(itemMutation(useQueryClient(), exploreClient.setBookmarked))
export const useExploreState = () =>
  useMutation<ExploreItem, ExploreError, StateChange>(itemMutation(useQueryClient(), exploreClient.setState))
export const useArchiveExplore = () =>
  useMutation<ExploreItem, ExploreError, ArchiveChange>(itemMutation(useQueryClient(), exploreClient.archive))

/** Last viewed. Merged quietly; it never changes the revision. */
export function useRecordViewed() {
  const client = useQueryClient()
  return useMutation<ExploreItem, ExploreError, string>({
    ...localWriteOptions,
    mutationFn: exploreClient.recordViewed,
    onSuccess: item => { merge(client, item) },
  })
}

export function useSaveToLibrary() {
  const client = useQueryClient()
  return useMutation<SaveResult, ExploreError, LibrarySave>({
    ...localWriteOptions,
    mutationFn: exploreClient.saveToLibrary,
    onSuccess: result => { merge(client, result.item) },
    onSettled: () => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: resourcesKey })
    },
  })
}

export function useConvertExplore() {
  const client = useQueryClient()
  return useMutation<ConversionResult, ExploreError, ConvertExplore>({
    ...localWriteOptions,
    mutationFn: exploreClient.convert,
    onSuccess: result => { merge(client, result.item) },
    onSettled: (_result, _error, request) => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: request.target.type === 'task' ? tasksKey : projectsKey })
    },
  })
}

/** Inbox capture to Explore item. Refreshes both the Inbox and Explore. */
export function useConvertInboxToExplore() {
  const client = useQueryClient()
  return useMutation<ExploreInboxConversion, ExploreError, InboxToExplore>({
    ...localWriteOptions,
    mutationFn: exploreClient.convertInbox,
    onSuccess: result => { if (result.exploreItem) merge(client, result.exploreItem) },
    onSettled: () => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: captureKey })
    },
  })
}

/**
 * Refetch on change events (explore; resources for Library links; tasks and
 * projects for conversion targets), focus and reconnection. Mounted once in
 * App.tsx.
 */
export function useExploreEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidate(client) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const scope of ['explore', 'resources', 'tasks', 'projects'] satisfies ChangeScope[]) {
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

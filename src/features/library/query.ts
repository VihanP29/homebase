// Owner: Agent N (M4). Library enrichment queries and mutations. Keys live
// under `['resources']`, so Agent J's `useResourceEvents` (resources and
// projects change events, focus, reconnect) refreshes them too.
// `useLibraryEvents` adds learning topics and notes, which change elsewhere.
import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { resourcesKey } from '../resources/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { libraryClient, type LibraryError } from './client'
import type {
  Annotation, AnnotationEdit, AnnotationRef, Collection, CollectionArchive, CollectionEdit, DetailsEdit,
  DuplicateDismissal, Enrichment, MemberOrder, Membership, NewAnnotation, NewCollection, NoteLink, Overview,
  RecentResource, ResourceDetails, TopicLink,
} from './contracts'
import { mergeCollection, mergeDetails } from './logic'

export const overviewKey = ['resources', 'library-overview'] as const
export const enrichmentKey = (resourceId: string) => ['resources', 'enrichment', resourceId] as const
export const recentKey = (limit: number) => ['resources', 'recent', limit] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: resourcesKey })

export const useLibraryOverview = () => useQuery<Overview, LibraryError>({
  ...localReadOptions, queryKey: overviewKey, queryFn: libraryClient.overview,
})

export const useEnrichment = (resourceId: string) => useQuery<Enrichment, LibraryError>({
  ...localReadOptions, queryKey: enrichmentKey(resourceId), queryFn: () => libraryClient.enrichment(resourceId),
})

export const useRecentResources = (limit: number) => useQuery<RecentResource[], LibraryError>({
  ...localReadOptions, queryKey: recentKey(limit), queryFn: () => libraryClient.recent(limit),
})

/** Every write reconciles afterwards: a failure can follow a commit whose reply was lost. */
function write<V, R>(client: QueryClient, fn: (value: V) => Promise<R>, merge?: (result: R) => void) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (result: R) => merge?.(result),
    onSettled: () => invalidate(client),
  }
}

function collectionWrite<V>(client: QueryClient, fn: (value: V) => Promise<Collection>) {
  return write(client, fn, (collection: Collection) =>
    client.setQueryData<Overview>(overviewKey, current => mergeCollection(current, collection)))
}

export const useCreateCollection = () =>
  useMutation<Collection, LibraryError, NewCollection>(collectionWrite(useQueryClient(), libraryClient.createCollection))
export const useEditCollection = () =>
  useMutation<Collection, LibraryError, CollectionEdit>(collectionWrite(useQueryClient(), libraryClient.editCollection))
export const useArchiveCollection = () =>
  useMutation<Collection, LibraryError, CollectionArchive>(collectionWrite(useQueryClient(), libraryClient.archiveCollection))
export const useAddToCollection = () =>
  useMutation<Collection, LibraryError, Membership>(collectionWrite(useQueryClient(), libraryClient.addToCollection))
export const useRemoveFromCollection = () =>
  useMutation<Collection, LibraryError, Membership>(collectionWrite(useQueryClient(), libraryClient.removeFromCollection))
export const useReorderCollection = () =>
  useMutation<Collection, LibraryError, MemberOrder>(collectionWrite(useQueryClient(), libraryClient.reorderCollection))

export function useReorderCollections() {
  const client = useQueryClient()
  return useMutation<Collection[], LibraryError, string[]>(write(client, libraryClient.reorderCollections, collections =>
    client.setQueryData<Overview>(overviewKey, current => current && { ...current, collections })))
}

export function useSetDetails() {
  const client = useQueryClient()
  return useMutation<ResourceDetails, LibraryError, DetailsEdit>(write(client, libraryClient.setDetails, details =>
    client.setQueryData<Overview>(overviewKey, current => mergeDetails(current, details))))
}

export const useCreateAnnotation = () =>
  useMutation<Annotation, LibraryError, NewAnnotation>(write(useQueryClient(), libraryClient.createAnnotation))
export const useEditAnnotation = () =>
  useMutation<Annotation, LibraryError, AnnotationEdit>(write(useQueryClient(), libraryClient.editAnnotation))
export const useDeleteAnnotation = () =>
  useMutation<string, LibraryError, AnnotationRef>(write(useQueryClient(), libraryClient.deleteAnnotation))
export const useLinkTopic = () =>
  useMutation<boolean, LibraryError, TopicLink>(write(useQueryClient(), libraryClient.linkTopic))
export const useUnlinkTopic = () =>
  useMutation<boolean, LibraryError, TopicLink>(write(useQueryClient(), libraryClient.unlinkTopic))
export const useLinkNote = () =>
  useMutation<boolean, LibraryError, NoteLink>(write(useQueryClient(), libraryClient.linkNote))
export const useUnlinkNote = () =>
  useMutation<boolean, LibraryError, NoteLink>(write(useQueryClient(), libraryClient.unlinkNote))
export const useDismissHint = () =>
  useMutation<boolean, LibraryError, DuplicateDismissal>(write(useQueryClient(), libraryClient.dismissHint))

/**
 * Topic titles (learning) and note titles (capture) change outside the
 * Library. Mounted once in App.tsx's M4 listener block by the lead.
 */
export function useLibraryEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void client.invalidateQueries({ queryKey: overviewKey }) }
    for (const scope of ['learning', 'capture'] satisfies ChangeScope[]) {
      listenForChange(scope, refresh).then(unlisten => {
        if (disposed) unlisten()
        else removers.push(unlisten)
      }).catch(() => { /* Focus and explicit retry still reconcile. */ })
    }
    return () => {
      disposed = true
      removers.forEach(remove => remove())
    }
  }, [client])
}

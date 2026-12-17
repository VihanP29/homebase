// Owner: Agent J (M3). Shared Library queries and mutations. The Library page,
// the ResourcePicker, project link controls and the Inbox conversion all read
// and update the same cache entry.
import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { captureKey } from '../capture/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { resourceClient, type ResourceError } from './client'
import type {
  CreateResult, InboxConversion, InboxToResource, Library, NewResource, ProjectLink, Resource, ResourceArchive,
  ResourceEdit, ResourceFlags,
} from './contracts'
import { mergeResource } from './logic'

export const resourcesKey = ['resources'] as const
export const libraryKey = ['resources', 'library'] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: resourcesKey })

export const useLibrary = () => useQuery<Library, ResourceError>({
  ...localReadOptions, queryKey: libraryKey, queryFn: resourceClient.library,
})

/** Active resources linked to a project (for the project Resources tab). */
export function useProjectResources(projectId: string | null) {
  const query = useLibrary()
  const resources = projectId && query.data
    ? query.data.resources.filter(r => r.archivedAt === null && r.projectIds.includes(projectId))
    : undefined
  return { ...query, resources }
}

function resourceMutation<V>(client: QueryClient, fn: (value: V) => Promise<Resource>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (resource: Resource) => { client.setQueryData<Library>(libraryKey, current => mergeResource(current, resource)) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => invalidate(client),
  }
}

export function useCreateResource() {
  const client = useQueryClient()
  return useMutation<CreateResult, ResourceError, NewResource>({
    ...localWriteOptions,
    mutationFn: resourceClient.create,
    onSuccess: result => { client.setQueryData<Library>(libraryKey, current => mergeResource(current, result.resource)) },
    onSettled: () => invalidate(client),
  })
}

export const useEditResource = () =>
  useMutation<Resource, ResourceError, ResourceEdit>(resourceMutation(useQueryClient(), resourceClient.edit))
export const useResourceFlags = () =>
  useMutation<Resource, ResourceError, ResourceFlags>(resourceMutation(useQueryClient(), resourceClient.setFlags))
export const useArchiveResource = () =>
  useMutation<Resource, ResourceError, ResourceArchive>(resourceMutation(useQueryClient(), resourceClient.archive))
export const useRecordOpened = () =>
  useMutation<Resource, ResourceError, string>(resourceMutation(useQueryClient(), resourceClient.recordOpened))
export const useLinkProject = () =>
  useMutation<Resource, ResourceError, ProjectLink>(resourceMutation(useQueryClient(), resourceClient.linkProject))
export const useUnlinkProject = () =>
  useMutation<Resource, ResourceError, ProjectLink>(resourceMutation(useQueryClient(), resourceClient.unlinkProject))

/** Inbox capture to resource. Refreshes both the Inbox and the Library. */
export function useConvertToResource() {
  const client = useQueryClient()
  return useMutation<InboxConversion, ResourceError, InboxToResource>({
    ...localWriteOptions,
    mutationFn: resourceClient.convertInbox,
    onSuccess: result => {
      if (result.resource) client.setQueryData<Library>(libraryKey, current => mergeResource(current, result.resource!))
    },
    onSettled: () => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: captureKey })
    },
  })
}

/**
 * Refetch on change events (resources; projects for names and links;
 * capture for Inbox conversions), focus and reconnection. Mounted once in
 * App.tsx by the lead.
 */
export function useResourceEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidate(client) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const scope of ['resources', 'projects'] satisfies ChangeScope[]) {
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

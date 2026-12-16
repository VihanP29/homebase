import { useEffect } from 'react'
import { queryOptions, type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { layoutClient, type Layout, type LayoutDraft, type LayoutReset, type Navigation } from './contract'

export const layoutKey = ['layout'] as const
export const navigationKey = ['navigation'] as const

/** Never regress the cache to an older revision. */
export const newestLayout = (current: Layout | undefined, incoming: Layout) =>
  current && current.id === incoming.id && current.revision > incoming.revision ? current : incoming

export function layoutReadOptions() {
  return queryOptions<Layout, CommandError>({ ...localReadOptions, queryKey: layoutKey, queryFn: layoutClient.read })
}

export const useLayout = () => useQuery(layoutReadOptions())

function confirmLayout(client: QueryClient) {
  return {
    onSuccess: (layout: Layout) => { client.setQueryData<Layout>(layoutKey, current => newestLayout(current, layout)) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => client.invalidateQueries({ queryKey: layoutKey }),
  }
}

export function useSaveLayout() {
  const client = useQueryClient()
  return useMutation<Layout, CommandError, LayoutDraft>({ ...localWriteOptions, mutationFn: layoutClient.save, ...confirmLayout(client) })
}

export function useResetLayout() {
  const client = useQueryClient()
  return useMutation<Layout, CommandError, LayoutReset>({ ...localWriteOptions, mutationFn: layoutClient.reset, ...confirmLayout(client) })
}

export const useNavigation = () => useQuery(queryOptions<Navigation, CommandError>({
  ...localReadOptions, queryKey: navigationKey, queryFn: layoutClient.navigation,
}))

export function useSaveNavigation() {
  const client = useQueryClient()
  return useMutation<Navigation, CommandError, Navigation>({
    ...localWriteOptions,
    mutationFn: layoutClient.saveNavigation,
    onSuccess: navigation => { client.setQueryData(navigationKey, navigation) },
    onSettled: () => client.invalidateQueries({ queryKey: navigationKey }),
  })
}

/** Refetches layout and navigation after a `layout` change in any window. */
export function useLayoutEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    let remove: (() => void) | undefined
    const refresh = () => {
      void client.invalidateQueries({ queryKey: layoutKey })
      void client.invalidateQueries({ queryKey: navigationKey })
    }
    window.addEventListener('online', refresh)
    listenForChange('layout', refresh).then(unlisten => {
      if (disposed) unlisten()
      else remove = unlisten
    }).catch(() => { /* Focus refetch and explicit retry still reconcile. */ })
    return () => {
      disposed = true
      remove?.()
      window.removeEventListener('online', refresh)
    }
  }, [client])
}

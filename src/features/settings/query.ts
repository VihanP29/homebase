import { useEffect } from 'react'
import { mutationOptions, queryOptions, QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { isSettings, type CommandError, type Settings, type SettingsUpdate } from '../../lib/contracts'
import { listenForSettingsChange, settingsClient } from '../../lib/native'

export const settingsKey = ['settings'] as const
export const localReadOptions = {
  networkMode: 'always',
  retry: false,
  refetchOnWindowFocus: 'always',
  refetchOnReconnect: 'always',
  refetchOnMount: 'always',
} as const
export const localWriteOptions = { networkMode: 'always', retry: false } as const

export function newest(current: Settings | undefined, incoming: Settings): Settings {
  return current && current.revision > incoming.revision ? current : incoming
}

export function createQueryClient() {
  return new QueryClient({ defaultOptions: { queries: { retry: false } } })
}

export function settingsReadOptions() {
  return queryOptions<Settings, CommandError>({
    ...localReadOptions,
    queryKey: settingsKey,
    queryFn: settingsClient.read,
    structuralSharing: (previous, incoming) =>
      isSettings(previous) && isSettings(incoming) ? newest(previous, incoming) : incoming,
  })
}

export function settingsWriteOptions(client: QueryClient) {
  return mutationOptions<Settings, CommandError, SettingsUpdate>({
    ...localWriteOptions,
    mutationFn: settingsClient.update,
    onSuccess: value => {
      client.setQueryData<Settings>(settingsKey, current => newest(current, value))
    },
    // Errors can reflect a stale draft or a lost response after commit.
    onSettled: () => client.invalidateQueries({ queryKey: settingsKey }),
  })
}

export function useSettings() {
  return useQuery(settingsReadOptions())
}

export function useSaveSettings() {
  return useMutation(settingsWriteOptions(useQueryClient()))
}

export function useSettingsEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    let remove: (() => void) | undefined
    const refresh = () => { void client.invalidateQueries({ queryKey: settingsKey }) }
    // Always explicitly refresh on reconnection. Query's "always" network mode
    // intentionally ignores its default online-manager refetch behavior.
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    listenForSettingsChange(refresh).then(unlisten => {
      if (disposed) unlisten()
      else remove = unlisten
    }).catch(() => { /* Window focus and explicit retry still reconcile. */ })
    return () => {
      disposed = true
      remove?.()
      window.removeEventListener('online', refresh)
      window.removeEventListener('focus', refresh)
    }
  }, [client])
}

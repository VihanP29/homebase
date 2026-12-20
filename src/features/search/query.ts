// Search queries (owner: Agent D). Local reads: they run offline like every invoke.
import { useEffect, useState } from 'react'
import { keepPreviousData, queryOptions, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { localReadOptions } from '../settings/query'
import { boundedQuery, defaultLimit, hasTerms, searchClient, type SearchResult } from './contracts'

export const searchKey = ['search'] as const
export const searchDebounceMs = 120
/** Scopes whose commits can change indexed content. */
export const searchScopes: readonly ChangeScope[] = ['tasks', 'capture', 'search', 'finance', 'shopping']

export function searchReadOptions(text: string) {
  const query = boundedQuery(text)
  return queryOptions<SearchResult[], CommandError>({
    ...localReadOptions,
    queryKey: [...searchKey, query],
    queryFn: () => searchClient.search({ query, limit: defaultLimit }),
    enabled: hasTerms(query),
    placeholderData: keepPreviousData,
  })
}

export function useDebounced<T>(value: T, delay = searchDebounceMs): T {
  const [debounced, setDebounced] = useState(value)
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delay)
    return () => window.clearTimeout(timer)
  }, [value, delay])
  return debounced
}

export const useSearch = (text: string) => useQuery(searchReadOptions(text))

/** Keeps open searches current after commits in any window. */
export function useSearchEvents(active: boolean) {
  const client = useQueryClient()
  useEffect(() => {
    if (!active) return
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void client.invalidateQueries({ queryKey: searchKey }) }
    for (const scope of searchScopes) {
      listenForChange(scope, refresh).then(unlisten => {
        if (disposed) unlisten()
        else removers.push(unlisten)
      }).catch(() => { /* Reopening the palette refetches. */ })
    }
    return () => {
      disposed = true
      for (const remove of removers) remove()
    }
  }, [active, client])
}

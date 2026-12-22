import { useEffect } from 'react'
import { keepPreviousData, mutationOptions, queryOptions, type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { recommendClient } from './client'
import type {
  EntityRef, FeedbackInput, FeedbackResult, HiddenItem, HistoryReset, RecommendationSettings, Rediscovery, ResetResult,
  SettingsUpdate, Suggestion, SuggestionSet, SuggestQuery,
} from './contracts'

/** Every recommendation query lives under this key. */
export const recommendationsKey = ['recommendations'] as const
export const suggestionsKey = (query: SuggestQuery) => [...recommendationsKey, 'suggest', query] as const
export const rediscoveryKey = (all: boolean) => [...recommendationsKey, 'rediscovery', all] as const
export const recommendationSettingsKey = [...recommendationsKey, 'settings'] as const
export const hiddenKey = [...recommendationsKey, 'hidden'] as const
export const relatedKey = (entity: EntityRef) => [...recommendationsKey, 'related', entity.entityType, entity.entityId] as const

export const suggestionsOptions = (query: SuggestQuery) => queryOptions<SuggestionSet, CommandError>({
  ...localReadOptions,
  // Keep the last card on screen while "Another" loads the next one.
  placeholderData: keepPreviousData,
  queryKey: suggestionsKey(query),
  queryFn: () => recommendClient.suggest(query),
})
export const rediscoveryOptions = (all: boolean) => queryOptions<Rediscovery, CommandError>({
  ...localReadOptions, queryKey: rediscoveryKey(all), queryFn: () => recommendClient.rediscovery(all),
})
export const settingsOptions = () => queryOptions<RecommendationSettings, CommandError>({
  ...localReadOptions, queryKey: recommendationSettingsKey, queryFn: recommendClient.settings,
})
export const hiddenOptions = () => queryOptions<HiddenItem[], CommandError>({
  ...localReadOptions, queryKey: hiddenKey, queryFn: recommendClient.hidden,
})
export const relatedOptions = (entity: EntityRef) => queryOptions<Suggestion[], CommandError>({
  ...localReadOptions, queryKey: relatedKey(entity), queryFn: () => recommendClient.related(entity),
})

export const useSuggestions = (query: SuggestQuery) => useQuery(suggestionsOptions(query))
export const useRediscovery = (all: boolean) => useQuery(rediscoveryOptions(all))
export const useRecommendationSettings = () => useQuery(settingsOptions())
export const useHiddenRecommendations = (enabled = true) => useQuery({ ...hiddenOptions(), enabled })
export const useRelated = (entity: EntityRef | null) =>
  useQuery({ ...relatedOptions(entity ?? { entityType: 'project', entityId: '' }), enabled: entity !== null })

export const refreshRecommendations = (client: QueryClient) => client.invalidateQueries({ queryKey: recommendationsKey })

export function feedbackOptions(client: QueryClient) {
  return mutationOptions<FeedbackResult, CommandError, FeedbackInput>({
    ...localWriteOptions, mutationFn: recommendClient.feedback, onSettled: () => refreshRecommendations(client),
  })
}
export function undoOptions(client: QueryClient) {
  return mutationOptions<FeedbackResult, CommandError, string>({
    ...localWriteOptions, mutationFn: recommendClient.undo, onSettled: () => refreshRecommendations(client),
  })
}
export function updateSettingsOptions(client: QueryClient) {
  return mutationOptions<RecommendationSettings, CommandError, SettingsUpdate>({
    ...localWriteOptions,
    mutationFn: recommendClient.updateSettings,
    onSuccess: saved => client.setQueryData<RecommendationSettings>(recommendationSettingsKey, current =>
      current && current.revision > saved.revision ? current : saved),
    onSettled: () => refreshRecommendations(client),
  })
}
export function resetOptions(client: QueryClient) {
  return mutationOptions<ResetResult, CommandError, HistoryReset>({
    ...localWriteOptions, mutationFn: recommendClient.reset, onSettled: () => refreshRecommendations(client),
  })
}
export function restoreOptions(client: QueryClient) {
  return mutationOptions<FeedbackResult, CommandError, EntityRef>({
    ...localWriteOptions, mutationFn: recommendClient.restore, onSettled: () => refreshRecommendations(client),
  })
}

export const useFeedback = () => useMutation(feedbackOptions(useQueryClient()))
export const useUndoFeedback = () => useMutation(undoOptions(useQueryClient()))
export const useUpdateRecommendationSettings = () => useMutation(updateSettingsOptions(useQueryClient()))
export const useResetHistory = () => useMutation(resetOptions(useQueryClient()))
export const useRestoreRecommendation = () => useMutation(restoreOptions(useQueryClient()))

/** Sources feed suggestions, so their changes refresh them too. */
export const recommendationScopes: readonly ChangeScope[] = ['recommendations', 'explore', 'resources', 'learning', 'projects', 'journal']

/** Refresh recommendations on feedback and source changes. Mount once (App). */
export function useRecommendationEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    const stops: (() => void)[] = []
    const refresh = () => { void refreshRecommendations(client) }
    for (const scope of recommendationScopes) {
      void listenForChange(scope, refresh).then(unlisten => {
        if (active) stops.push(unlisten)
        else unlisten()
      }).catch(() => { /* Focus refresh and explicit retry still reconcile. */ })
    }
    return () => {
      active = false
      stops.forEach(stop => stop())
    }
  }, [client])
}

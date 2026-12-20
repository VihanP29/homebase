// Owner: Agent Q (M5). Shared Weekly Reset queries and mutations. The page,
// the `weekly-objectives` widget and the Planner's `DailyReviewExtras` read
// the same native data; every mutation reconciles with a refetch because a
// failure can follow a commit whose reply was lost.
import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { systemZone } from '../../lib/time'
import { captureKey } from '../capture/query'
import { exploreKey } from '../explore/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { reviewsClient, type ReviewError } from './client'
import type {
  ArchiveTarget, Comparison, CompleteReview, DailyExtras, JournalSave, Objectives, Overview, Priority, PriorityDone,
  RescheduleTask, Review, ReviewEdit, ReviewSettings, ReviewView, SettingsUpdate, StartResult, StartReview,
} from './contracts'

export const reviewsKey = ['reviews'] as const
export const overviewKey = (zone: string) => [...reviewsKey, 'overview', zone] as const
export const viewKey = (id: string) => [...reviewsKey, 'view', id] as const
export const objectivesKey = (zone: string) => [...reviewsKey, 'objectives', zone] as const
export const compareKey = (id: string, otherId: string) => [...reviewsKey, 'compare', id, otherId] as const
export const dailyKey = (date: string) => [...reviewsKey, 'daily', date] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: reviewsKey })

/** Keeps a returned review in its open view without waiting for the refetch. */
function mergeReview(client: QueryClient, review: Review) {
  client.setQueryData<ReviewView>(viewKey(review.id), current =>
    current && current.review.revision <= review.revision ? { ...current, review } : current)
}

export const useReviewOverview = (zone = systemZone()) => useQuery<Overview, ReviewError>({
  ...localReadOptions, queryKey: overviewKey(zone), queryFn: () => reviewsClient.overview(zone),
})

export const useReviewView = (id: string | null, zone = systemZone()) => useQuery<ReviewView, ReviewError>({
  ...localReadOptions, queryKey: viewKey(id ?? ''), queryFn: () => reviewsClient.view(id!, zone), enabled: id !== null,
})

export const useObjectives = (zone = systemZone()) => useQuery<Objectives, ReviewError>({
  ...localReadOptions, queryKey: objectivesKey(zone), queryFn: () => reviewsClient.objectives(zone),
})

export const useComparison = (id: string | null, otherId: string | null) => useQuery<Comparison, ReviewError>({
  ...localReadOptions, queryKey: compareKey(id ?? '', otherId ?? ''),
  queryFn: () => reviewsClient.compare(id!, otherId!), enabled: id !== null && otherId !== null && id !== otherId,
})

export const useDailyExtras = (date: string, zone = systemZone()) => useQuery<DailyExtras, ReviewError>({
  ...localReadOptions, queryKey: dailyKey(date), queryFn: () => reviewsClient.dailyExtras(date, zone),
})

export function useStartReview() {
  const client = useQueryClient()
  return useMutation<StartResult, ReviewError, StartReview>({
    ...localWriteOptions, mutationFn: reviewsClient.start, onSettled: () => invalidate(client),
  })
}

function reviewMutation<V>(client: QueryClient, fn: (value: V) => Promise<Review>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (review: Review) => { mergeReview(client, review) },
    onSettled: () => invalidate(client),
  }
}

export const useEditReview = () =>
  useMutation<Review, ReviewError, ReviewEdit>(reviewMutation(useQueryClient(), reviewsClient.edit))
export const useCompleteReview = () =>
  useMutation<Review, ReviewError, CompleteReview>(reviewMutation(useQueryClient(), reviewsClient.complete))

export function useSaveToJournal() {
  const client = useQueryClient()
  return useMutation<Review, ReviewError, JournalSave>({
    ...reviewMutation(client, reviewsClient.saveToJournal),
    onSettled: () => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: ['journal'] })
    },
  })
}

export function usePriorityDone() {
  const client = useQueryClient()
  return useMutation<Priority, ReviewError, PriorityDone>({
    ...localWriteOptions, mutationFn: reviewsClient.setPriorityDone, onSettled: () => invalidate(client),
  })
}

export function useRescheduleTask() {
  const client = useQueryClient()
  return useMutation<boolean, ReviewError, RescheduleTask>({
    ...localWriteOptions, mutationFn: reviewsClient.reschedule,
    onSettled: () => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: tasksKey })
    },
  })
}

export function useArchiveFromReview(kind: 'capture' | 'explore') {
  const client = useQueryClient()
  return useMutation<boolean, ReviewError, ArchiveTarget>({
    ...localWriteOptions,
    mutationFn: kind === 'capture' ? reviewsClient.archiveCapture : reviewsClient.archiveExplore,
    onSettled: () => {
      void invalidate(client)
      void client.invalidateQueries({ queryKey: kind === 'capture' ? captureKey : exploreKey })
    },
  })
}

export function useUpdateReviewSettings() {
  const client = useQueryClient()
  return useMutation<ReviewSettings, ReviewError, SettingsUpdate>({
    ...localWriteOptions, mutationFn: reviewsClient.updateSettings, onSettled: () => invalidate(client),
  })
}

/** Scopes whose data appears in a draft's live sections. */
export const reviewScopes = [
  'reviews', 'tasks', 'projects', 'learning', 'capture', 'explore', 'calendar', 'reminders', 'recommendations',
  'journal', 'planner', 'shopping', 'finance',
] as const satisfies readonly ChangeScope[]

/**
 * Refetch on change events from every module a review reads, focus and
 * reconnection. Mounted once in App.tsx.
 */
export function useReviewEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidate(client) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const scope of reviewScopes) {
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

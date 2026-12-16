import { useEffect } from 'react'
import { mutationOptions, queryOptions, type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange } from '../../lib/native'
import { systemZone } from '../../lib/time'
import { createBlockOptions, deleteBlockOptions, editBlockOptions, rescheduleBlockOptions } from '../schedule/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { plannerClient } from './client'
import type { DailyPlan, DayOverview, FocusChange, FocusResult, FocusStart, PlanUpdate, ReviewResult, ReviewSubmit } from './contracts'

/** Every planner query lives under this key. */
export const plannerKey = ['planner'] as const
export const plannerDayKey = (date: string, zone: string) => [...plannerKey, 'day', date, zone] as const

export function plannerDayOptions(date: string, zone = systemZone()) {
  return queryOptions<DayOverview, CommandError>({
    ...localReadOptions,
    queryKey: plannerDayKey(date, zone),
    queryFn: () => plannerClient.day({ date, timeZone: zone }),
  })
}

export const usePlannerDay = (date: string) => useQuery(plannerDayOptions(date))

const refreshPlanner = (client: QueryClient) => client.invalidateQueries({ queryKey: plannerKey })

/** Patch a confirmed focus session into cached days (never regressing revision). */
export function mergeSession(day: DayOverview | undefined, result: FocusResult): DayOverview | undefined {
  if (!day) return day
  const { session } = result
  const newer = (current: { id: string; revision: number } | null) => !current || current.id !== session.id || current.revision <= session.revision
  const active = session.state === 'running' || session.state === 'paused'
    ? (newer(day.focus.active) ? session : day.focus.active)
    : (day.focus.active?.id === session.id && newer(day.focus.active) ? null : day.focus.active)
  const known = day.focus.sessions.some(item => item.id === session.id)
  const sessions = known
    ? day.focus.sessions.map(item => item.id === session.id && newer(item) ? session : item)
    : session.localDate === day.date ? [session, ...day.focus.sessions] : day.focus.sessions
  return { ...day, focus: { active, sessions } }
}

export function startFocusOptions(client: QueryClient) {
  return mutationOptions<FocusResult, CommandError, FocusStart>({
    ...localWriteOptions,
    mutationFn: plannerClient.startFocus,
    onSuccess: result => client.setQueriesData<DayOverview>({ queryKey: plannerKey }, day => mergeSession(day, result)),
    onSettled: () => refreshPlanner(client),
  })
}

export function changeFocusOptions(client: QueryClient) {
  return mutationOptions<FocusResult, CommandError, FocusChange>({
    ...localWriteOptions,
    mutationFn: plannerClient.changeFocus,
    onSuccess: result => client.setQueriesData<DayOverview>({ queryKey: plannerKey }, day => mergeSession(day, result)),
    onSettled: () => refreshPlanner(client),
  })
}

export function savePlanOptions(client: QueryClient) {
  return mutationOptions<DailyPlan, CommandError, PlanUpdate>({
    ...localWriteOptions,
    mutationFn: plannerClient.savePlan,
    onSuccess: plan => client.setQueriesData<DayOverview>({ queryKey: plannerKey }, day =>
      day && day.date === plan.date && day.plan.revision <= plan.revision ? { ...day, plan } : day),
    onSettled: () => refreshPlanner(client),
  })
}

export function submitReviewOptions(client: QueryClient) {
  return mutationOptions<ReviewResult, CommandError, ReviewSubmit>({
    ...localWriteOptions,
    mutationFn: plannerClient.submitReview,
    onSettled: async (result) => {
      if (!result || result.tasksChanged) void client.invalidateQueries({ queryKey: tasksKey })
      await refreshPlanner(client)
    },
  })
}

export const useStartFocus = () => useMutation(startFocusOptions(useQueryClient()))
export const useChangeFocus = () => useMutation(changeFocusOptions(useQueryClient()))
export const useSavePlan = () => useMutation(savePlanOptions(useQueryClient()))
export const useSubmitReview = () => useMutation(submitReviewOptions(useQueryClient()))

/**
 * The lead's block mutations, composed so a confirmed block change also
 * refreshes the planner's totals. The block options themselves are reused
 * unchanged (one implementation of every block operation).
 */
function withPlanner<T extends { onSettled?: (...args: never[]) => unknown }>(client: QueryClient, options: T): T {
  const settled = options.onSettled as ((...args: unknown[]) => unknown) | undefined
  return {
    ...options,
    onSettled: (...args: unknown[]) => {
      void refreshPlanner(client)
      return settled?.(...args)
    },
  } as T
}

export function useBlockMutations() {
  const client = useQueryClient()
  return {
    create: useMutation(withPlanner(client, createBlockOptions(client))),
    edit: useMutation(withPlanner(client, editBlockOptions(client))),
    reschedule: useMutation(withPlanner(client, rescheduleBlockOptions(client))),
    remove: useMutation(withPlanner(client, deleteBlockOptions(client))),
  }
}

/** Refresh planner days on planner, task and schedule changes. Mount once (App). */
export function usePlannerEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    const stops: (() => void)[] = []
    const refresh = () => { void refreshPlanner(client) }
    for (const scope of ['planner', 'tasks', 'schedule'] as const) {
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


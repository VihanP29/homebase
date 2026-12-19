// Owner: Agent R (M5). Shared goal and habit queries and mutations. The
// Goals page and the `habits-today` and `goals` Home widgets read and update
// the same cache entry.
import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { remindersKey } from '../reminders/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { goalsClient, type GoalsError } from './client'
import type {
  ArchiveChange, DayLog, DayUnlog, Goal, GoalCreateResult, GoalEdit, GoalLinkChange, GoalProgressChange,
  GoalsOverview, GoalStateChange, HabitEdit, HabitHistory, HabitResult, NewGoal, NewHabit, PauseChange,
} from './contracts'
import { mergeGoal, mergeHabit } from './logic'

export const goalsKey = ['goals'] as const
export const overviewKey = ['goals', 'overview'] as const
export const historyKey = (habitId: string, from: string, to: string) => ['goals', 'history', habitId, from, to] as const

const invalidate = (client: QueryClient) => client.invalidateQueries({ queryKey: goalsKey })

export const useGoals = () => useQuery<GoalsOverview, GoalsError>({
  ...localReadOptions, queryKey: overviewKey, queryFn: goalsClient.overview,
})

export const useHabitHistory = (habitId: string, from: string, to: string) => useQuery<HabitHistory, GoalsError>({
  ...localReadOptions, queryKey: historyKey(habitId, from, to),
  queryFn: () => goalsClient.history({ habitId, from, to }),
})

function goalMutation<V>(client: QueryClient, fn: (value: V) => Promise<Goal>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (goal: Goal) => { client.setQueryData<GoalsOverview>(overviewKey, current => mergeGoal(current, goal)) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => invalidate(client),
  }
}

function habitMutation<V>(client: QueryClient, fn: (value: V) => Promise<HabitResult>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (result: HabitResult) => {
      client.setQueryData<GoalsOverview>(overviewKey, current => mergeHabit(current, result.habit))
    },
    onSettled: (result?: HabitResult) => {
      void invalidate(client)
      if (result?.remindersChanged) void client.invalidateQueries({ queryKey: remindersKey })
    },
  }
}

export function useCreateGoal() {
  const client = useQueryClient()
  return useMutation<GoalCreateResult, GoalsError, NewGoal>({
    ...localWriteOptions,
    mutationFn: goalsClient.createGoal,
    onSuccess: result => { client.setQueryData<GoalsOverview>(overviewKey, current => mergeGoal(current, result.goal)) },
    onSettled: () => invalidate(client),
  })
}

export const useEditGoal = () => useMutation<Goal, GoalsError, GoalEdit>(goalMutation(useQueryClient(), goalsClient.editGoal))
export const useGoalState = () =>
  useMutation<Goal, GoalsError, GoalStateChange>(goalMutation(useQueryClient(), goalsClient.setGoalState))
export const useGoalProgress = () =>
  useMutation<Goal, GoalsError, GoalProgressChange>(goalMutation(useQueryClient(), goalsClient.setGoalProgress))
export const useArchiveGoal = () =>
  useMutation<Goal, GoalsError, ArchiveChange>(goalMutation(useQueryClient(), goalsClient.archiveGoal))
export const useGoalLink = () =>
  useMutation<Goal, GoalsError, GoalLinkChange>(goalMutation(useQueryClient(), goalsClient.setGoalLink))

export const useCreateHabit = () =>
  useMutation<HabitResult, GoalsError, NewHabit>(habitMutation(useQueryClient(), goalsClient.createHabit))
export const useEditHabit = () =>
  useMutation<HabitResult, GoalsError, HabitEdit>(habitMutation(useQueryClient(), goalsClient.editHabit))
export const usePauseHabit = () =>
  useMutation<HabitResult, GoalsError, PauseChange>(habitMutation(useQueryClient(), goalsClient.setHabitPaused))
export const useArchiveHabit = () =>
  useMutation<HabitResult, GoalsError, ArchiveChange>(habitMutation(useQueryClient(), goalsClient.archiveHabit))
export const useLogDay = () =>
  useMutation<HabitResult, GoalsError, DayLog>(habitMutation(useQueryClient(), goalsClient.logDay))
export const useUnlogDay = () =>
  useMutation<HabitResult, GoalsError, DayUnlog>(habitMutation(useQueryClient(), goalsClient.unlogDay))

/**
 * Refetch on change events (goals; tasks, projects and reminders, whose
 * changes move linked progress and habit reminders), focus and reconnection.
 * Mounted once in App.tsx.
 */
export function useGoalEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidate(client) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const scope of ['goals', 'tasks', 'projects', 'reminders'] satisfies ChangeScope[]) {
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

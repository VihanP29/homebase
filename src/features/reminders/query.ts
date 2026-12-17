import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { recurrenceClient, reminderClient } from './client'
import type { NotificationPreferences, Reminder, ReminderResult, SeriesResult, TaskRecurrence } from './contracts'
import { mergeReminder } from './logic'

/** Every reminder and recurrence query lives under this key. */
export const remindersKey = ['reminders'] as const
export const reminderListKey = [...remindersKey, 'list'] as const
export const taskRemindersKey = (taskId: string) => [...remindersKey, 'task', taskId] as const
export const recurrenceKey = (taskId: string) => [...remindersKey, 'recurrence', taskId] as const
export const preferencesKey = [...remindersKey, 'preferences'] as const

export const useReminders = () => useQuery<Reminder[], CommandError>({
  ...localReadOptions, queryKey: reminderListKey, queryFn: reminderClient.list,
})
export const useTaskReminders = (taskId: string) => useQuery<Reminder[], CommandError>({
  ...localReadOptions, queryKey: taskRemindersKey(taskId), queryFn: () => reminderClient.forTask(taskId),
})
export const useTaskRecurrence = (taskId: string) => useQuery<TaskRecurrence | null, CommandError>({
  ...localReadOptions, queryKey: recurrenceKey(taskId), queryFn: () => recurrenceClient.forTask(taskId),
})
export const useNotificationPreferences = () => useQuery<NotificationPreferences, CommandError>({
  ...localReadOptions, queryKey: preferencesKey, queryFn: reminderClient.preferences,
})

const reconcile = (client: QueryClient) => client.invalidateQueries({ queryKey: remindersKey })

/** A reminder write: patch the list on success, always reconcile after. */
export function useReminderWrite<V>(mutationFn: (value: V) => Promise<ReminderResult>) {
  const client = useQueryClient()
  return useMutation<ReminderResult, CommandError, V>({
    ...localWriteOptions, mutationFn,
    onSuccess: result => { client.setQueryData<Reminder[]>(reminderListKey, current => mergeReminder(current, result.reminder)) },
    onSettled: () => reconcile(client),
  })
}

/** Any other reminder or recurrence write that returns a plain value. */
export function useRemindersMutation<V, T>(mutationFn: (value: V) => Promise<T>, touchesTasks = false) {
  const client = useQueryClient()
  return useMutation<T, CommandError, V>({
    ...localWriteOptions, mutationFn,
    onSettled: () => {
      void reconcile(client)
      if (touchesTasks) void client.invalidateQueries({ queryKey: tasksKey })
    },
  })
}

export function useSeriesWrite<V>(mutationFn: (value: V) => Promise<SeriesResult>) {
  return useRemindersMutation<V, SeriesResult>(mutationFn, true)
}

/** Refresh reminders (and task recurrence, which depends on tasks) on change. Mount once (App). */
export function useReminderEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    const stops: (() => void)[] = []
    const refresh = () => { void reconcile(client) }
    for (const scope of ['reminders', 'tasks'] as const) {
      void listenForChange(scope, refresh).then(unlisten => {
        if (active) stops.push(unlisten)
        else unlisten()
      }).catch(() => { /* Focus refresh still reconciles. */ })
    }
    return () => {
      active = false
      stops.forEach(stop => stop())
    }
  }, [client])
}

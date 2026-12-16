import { useEffect, useState } from 'react'
import { mutationOptions, queryOptions, type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError, NewTask, StatusChange, Task, TaskArchive, TaskEdit, TaskOverview } from '../../lib/contracts'
import { listenForChange, taskClient } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { localDate } from './views'

export const tasksKey = ['tasks'] as const

/** Merge a confirmed task into the overview, never regressing to an older revision. */
export function mergeTask(overview: TaskOverview | undefined, task: Task): TaskOverview | undefined {
  if (!overview) return overview
  const index = overview.tasks.findIndex(item => item.id === task.id)
  if (index === -1) return { ...overview, tasks: [...overview.tasks, task] }
  if (overview.tasks[index].revision > task.revision) return overview
  const tasks = overview.tasks.slice()
  tasks[index] = task
  return { ...overview, tasks }
}

export function tasksReadOptions() {
  return queryOptions<TaskOverview, CommandError>({ ...localReadOptions, queryKey: tasksKey, queryFn: taskClient.overview })
}

function confirm(client: QueryClient) {
  return {
    onSuccess: (task: Task) => { client.setQueryData<TaskOverview>(tasksKey, current => mergeTask(current, task)) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => client.invalidateQueries({ queryKey: tasksKey }),
  }
}

export function statusOptions(client: QueryClient) {
  return mutationOptions<Task, CommandError, StatusChange, { previous?: TaskOverview }>({
    ...localWriteOptions,
    mutationFn: taskClient.setStatus,
    onMutate: async change => {
      await client.cancelQueries({ queryKey: tasksKey })
      const previous = client.getQueryData<TaskOverview>(tasksKey)
      client.setQueryData<TaskOverview>(tasksKey, current => current && {
        ...current,
        tasks: current.tasks.map(task => task.id === change.id
          ? { ...task, status: change.status, completedAt: change.status === 'completed' ? Date.now() : null }
          : task),
      })
      return { previous }
    },
    onError: (_error, _change, context) => {
      if (context?.previous) client.setQueryData(tasksKey, context.previous)
    },
    ...confirm(client),
  })
}

export const useTasks = () => useQuery(tasksReadOptions())

export function useCreateTask() {
  const client = useQueryClient()
  return useMutation<Task, CommandError, NewTask>({ ...localWriteOptions, mutationFn: taskClient.create, ...confirm(client) })
}

export function useEditTask() {
  const client = useQueryClient()
  return useMutation<Task, CommandError, TaskEdit>({ ...localWriteOptions, mutationFn: taskClient.edit, ...confirm(client) })
}

export function useArchiveTask() {
  const client = useQueryClient()
  return useMutation<null, CommandError, TaskArchive>({
    ...localWriteOptions,
    mutationFn: taskClient.archive,
    onSettled: () => client.invalidateQueries({ queryKey: tasksKey }),
  })
}

export function useTaskStatus() {
  const mutation = useMutation(statusOptions(useQueryClient()))
  return {
    ...mutation,
    toggle: (task: Task) => mutation.mutate({
      id: task.id,
      status: task.status === 'open' ? 'completed' : 'open',
      operationId: crypto.randomUUID(),
    }),
  }
}

export function useTaskEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    let remove: (() => void) | undefined
    const refresh = () => { void client.invalidateQueries({ queryKey: tasksKey }) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    listenForChange('tasks', refresh).then(unlisten => {
      if (disposed) unlisten()
      else remove = unlisten
    }).catch(() => { /* Focus and explicit retry still reconcile. */ })
    return () => {
      disposed = true
      remove?.()
      window.removeEventListener('online', refresh)
      window.removeEventListener('focus', refresh)
    }
  }, [client])
}

/** Today's local date, refreshed when the day changes while the app is open. */
export function useToday(): string {
  const [today, setToday] = useState(() => localDate())
  useEffect(() => {
    const timer = window.setInterval(() => setToday(localDate()), 60_000)
    return () => window.clearInterval(timer)
  }, [])
  return today
}

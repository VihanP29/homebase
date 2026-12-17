import { useEffect } from 'react'
import { mutationOptions, queryOptions, type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError, Task } from '../../lib/contracts'
import { listenForChange, taskClient, type ChangeScope } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { projectClient } from './client'
import type { ActivityItem, CalendarMilestone, ProjectDetail, ProjectsOverview } from './contracts'

/** Every project query lives under this key. */
export const projectsKey = ['projects'] as const
export const overviewKey = [...projectsKey, 'overview'] as const
export const detailKey = (id: string) => [...projectsKey, 'detail', id] as const
export const activityKey = (projectId: string | null, limit: number) => [...projectsKey, 'activity', projectId, limit] as const
export const rangeKey = (from: string, to: string) => [...projectsKey, 'milestones', from, to] as const

export function projectsOptions() {
  return queryOptions<ProjectsOverview, CommandError>({ ...localReadOptions, queryKey: overviewKey, queryFn: projectClient.overview })
}

export function projectOptions(id: string) {
  return queryOptions<ProjectDetail, CommandError>({
    ...localReadOptions, queryKey: detailKey(id), queryFn: () => projectClient.detail(id),
  })
}

export const useProjects = () => useQuery(projectsOptions())
export const useProject = (id: string) => useQuery({ ...projectOptions(id), enabled: id !== '' })

/** Recent project activity, newest first, across projects or for one. */
export const useProjectActivity = (limit: number, projectId: string | null = null) =>
  useQuery<ActivityItem[], CommandError>({
    ...localReadOptions,
    queryKey: activityKey(projectId, limit),
    queryFn: () => projectClient.activity({ projectId, limit }),
  })

/**
 * Dated milestones of unarchived projects due in `[from, to)` (local dates).
 * Built for the calendar's milestone layer; the lead wires it into Calendar.
 */
export function milestonesInRangeOptions(from: string, to: string) {
  return queryOptions<CalendarMilestone[], CommandError>({
    ...localReadOptions,
    queryKey: rangeKey(from, to),
    queryFn: () => projectClient.milestonesInRange({ from, to }),
    enabled: from < to,
  })
}
export const useMilestonesInRange = (from: string, to: string) => useQuery(milestonesInRangeOptions(from, to))

export const refreshProjects = (client: QueryClient) => client.invalidateQueries({ queryKey: projectsKey })

/**
 * A project write. Always reconciled by refetch (a failure can follow a
 * commit whose reply was lost). `tasks` also refreshes every task view.
 */
export function projectWriteOptions<V, T>(client: QueryClient, mutationFn: (value: V) => Promise<T>, tasks = false) {
  return mutationOptions<T, CommandError, V>({
    ...localWriteOptions,
    mutationFn,
    onSettled: async () => {
      if (tasks) void client.invalidateQueries({ queryKey: tasksKey })
      await refreshProjects(client)
    },
  })
}

export function useProjectWrite<V, T>(mutationFn: (value: V) => Promise<T>, options: { tasks?: boolean } = {}) {
  return useMutation(projectWriteOptions(useQueryClient(), mutationFn, options.tasks))
}

type Toggle = { id: string; completed: boolean }

/** Patch a task's completion into a cached project (optimistic). */
export function markTask(detail: ProjectDetail | undefined, change: Toggle): ProjectDetail | undefined {
  if (!detail || !detail.tasks.some(task => task.id === change.id)) return detail
  return {
    ...detail,
    tasks: detail.tasks.map(task => task.id === change.id
      ? { ...task, completed: change.completed, completedAt: change.completed ? Date.now() : null }
      : task),
  }
}

/**
 * Completes or reopens a project task through the shared task command, so
 * the Tasks workspace, widgets and boards see the same change.
 */
export function projectTaskStatusOptions(client: QueryClient) {
  return mutationOptions<Task, CommandError, Toggle, { previous: [readonly unknown[], ProjectDetail | undefined][] }>({
    ...localWriteOptions,
    mutationFn: change => taskClient.setStatus({
      id: change.id, status: change.completed ? 'completed' : 'open', operationId: crypto.randomUUID(),
    }),
    onMutate: async change => {
      await client.cancelQueries({ queryKey: [...projectsKey, 'detail'] })
      const previous = client.getQueriesData<ProjectDetail>({ queryKey: [...projectsKey, 'detail'] })
      client.setQueriesData<ProjectDetail>({ queryKey: [...projectsKey, 'detail'] }, detail => markTask(detail, change))
      return { previous }
    },
    onError: (_error, _change, context) => {
      context?.previous.forEach(([key, value]) => client.setQueryData(key, value))
    },
    onSettled: async () => {
      void client.invalidateQueries({ queryKey: tasksKey })
      await refreshProjects(client)
    },
  })
}

export const useProjectTaskStatus = () => useMutation(projectTaskStatusOptions(useQueryClient()))

/** Scopes whose changes show up in project views. */
export const projectScopes: readonly ChangeScope[] = ['projects', 'tasks', 'resources', 'capture', 'boards', 'settings']

/** Refresh project queries on project, task, resource, note, board and settings changes. Mount once (App). */
export function useProjectEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    const stops: (() => void)[] = []
    const refresh = () => { void refreshProjects(client) }
    for (const scope of projectScopes) {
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

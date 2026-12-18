import { useEffect } from 'react'
import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange } from '../../lib/native'
import { captureKey } from '../capture/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { boardClient } from './client'
import type { BoardView, BoardsOverview, ItemChange, ItemGeometry, ItemsUpdate, TaskStatusChange } from './contracts'

/** Every board query lives under this key. */
export const boardsKey = ['boards'] as const
export const overviewKey = ['boards', 'overview'] as const
export const boardKey = (id: string) => ['boards', 'board', id] as const

export const boardsOverviewOptions = () => queryOptions<BoardsOverview, CommandError>({
  ...localReadOptions, queryKey: overviewKey, queryFn: boardClient.overview,
})
export const boardOptions = (id: string) => queryOptions<BoardView, CommandError>({
  ...localReadOptions, queryKey: boardKey(id), queryFn: () => boardClient.view(id),
})

export const useBoards = () => useQuery(boardsOverviewOptions())
export const useBoard = (id: string) => useQuery(boardOptions(id))

const refresh = (client: QueryClient) => client.invalidateQueries({ queryKey: boardsKey })

/** Applies requested geometry to a cached board (optimistic move). */
export function applyChanges(view: BoardView | undefined, changes: readonly ItemChange[]): BoardView | undefined {
  if (!view) return view
  const byId = new Map(changes.map(change => [change.id, change]))
  return {
    ...view,
    items: view.items.map(item => {
      const change = byId.get(item.id)
      if (!change) return item
      return {
        ...item,
        x: change.x ?? item.x, y: change.y ?? item.y, width: change.width ?? item.width, height: change.height ?? item.height,
        z: change.z ?? item.z, parentItemId: change.parentItemId === undefined ? item.parentItemId : change.parentItemId,
      }
    }),
  }
}

/** Merges confirmed geometry, never regressing to an older revision. */
export function mergeGeometry(view: BoardView | undefined, confirmed: readonly ItemGeometry[]): BoardView | undefined {
  if (!view) return view
  const byId = new Map(confirmed.map(geometry => [geometry.id, geometry]))
  return {
    ...view,
    items: view.items.map(item => {
      const next = byId.get(item.id)
      return next && next.revision >= item.revision ? { ...item, ...next } : item
    }),
  }
}

/** Every placement of a task shows the same status. */
export function withTaskStatus(view: BoardView | undefined, taskId: string, status: 'open' | 'completed'): BoardView | undefined {
  if (!view || !view.items.some(item => item.entity?.type === 'task' && item.entity.id === taskId)) return view
  return {
    ...view,
    items: view.items.map(item => item.entity?.type === 'task' && item.entity.id === taskId
      ? { ...item, entity: { ...item.entity, status } }
      : item),
  }
}

/** Batched move/resize/regroup: optimistic, rolled back on error, always reconciled. */
export function useUpdateItems(boardId: string) {
  const client = useQueryClient()
  return useMutation<ItemGeometry[], CommandError, ItemsUpdate, { previous?: BoardView }>({
    ...localWriteOptions,
    mutationFn: boardClient.updateItems,
    onMutate: async update => {
      await client.cancelQueries({ queryKey: boardKey(boardId) })
      const previous = client.getQueryData<BoardView>(boardKey(boardId))
      client.setQueryData<BoardView>(boardKey(boardId), view => applyChanges(view, update.changes))
      return { previous }
    },
    onError: (_error, _update, context) => {
      if (context?.previous) client.setQueryData(boardKey(boardId), context.previous)
    },
    onSuccess: confirmed => client.setQueryData<BoardView>(boardKey(boardId), view => mergeGeometry(view, confirmed)),
    onSettled: () => refresh(client),
  })
}

/** Completing a task from a card: optimistic on every cached board; tasks reconcile too. */
export function useBoardTaskStatus() {
  const client = useQueryClient()
  return useMutation<unknown, CommandError, TaskStatusChange, { previous: [readonly unknown[], BoardView | undefined][] }>({
    ...localWriteOptions,
    mutationFn: boardClient.setTaskStatus,
    onMutate: async change => {
      await client.cancelQueries({ queryKey: ['boards', 'board'] })
      const previous = client.getQueriesData<BoardView>({ queryKey: ['boards', 'board'] })
      client.setQueriesData<BoardView>({ queryKey: ['boards', 'board'] }, view => withTaskStatus(view, change.taskId, change.status))
      return { previous }
    },
    onError: (_error, _change, context) => {
      for (const [key, view] of context?.previous ?? []) client.setQueryData(key, view)
    },
    onSettled: () => {
      void client.invalidateQueries({ queryKey: tasksKey })
      return refresh(client)
    },
  })
}

/** Any other board write: reconciled by refetch (and tasks/notes when they change). */
export function useBoardWrite<V, T = unknown>(mutationFn: (value: V) => Promise<T>, also: { tasks?: boolean; capture?: boolean } = {}) {
  const client = useQueryClient()
  return useMutation<T, CommandError, V>({
    ...localWriteOptions,
    mutationFn,
    onSettled: () => {
      if (also.tasks) void client.invalidateQueries({ queryKey: tasksKey })
      if (also.capture) void client.invalidateQueries({ queryKey: captureKey })
      return refresh(client)
    },
  })
}

/** Refresh boards on board, task, capture, project and resource changes. Mount once (App). */
export function useBoardEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    const stops: (() => void)[] = []
    const update = () => { void refresh(client) }
    for (const scope of ['boards', 'tasks', 'capture', 'projects', 'resources'] as const) {
      void listenForChange(scope, update).then(unlisten => {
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

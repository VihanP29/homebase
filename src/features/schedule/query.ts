import { useEffect } from 'react'
import { mutationOptions, queryOptions, type QueryClient, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange } from '../../lib/native'
import { systemZone } from '../../lib/time'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { scheduleClient } from './client'
import type { BlockEdit, BlockReschedule, BlockResult, NewBlock, TimeBlock } from './contracts'

/** Every time block query lives under this key (lead-owned contract). */
export const blocksKey = ['schedule', 'blocks'] as const
export const blocksRangeKey = (from: string, to: string, zone: string) => [...blocksKey, from, to, zone] as const

/** Blocks overlapping local dates `[from, to)` in the system zone. */
export function blocksReadOptions(from: string, to: string, zone = systemZone()) {
  return queryOptions<TimeBlock[], CommandError>({
    ...localReadOptions,
    queryKey: blocksRangeKey(from, to, zone),
    queryFn: () => scheduleClient.range({ from, to, timeZone: zone }),
  })
}

export const useTimeBlocks = (from: string, to: string) => useQuery(blocksReadOptions(from, to))

/** Patch a confirmed block into every cached range, never regressing revision. */
export function mergeBlock(blocks: TimeBlock[] | undefined, block: TimeBlock): TimeBlock[] | undefined {
  if (!blocks) return blocks
  const index = blocks.findIndex(item => item.id === block.id)
  if (index === -1) return blocks
  if (blocks[index].revision > block.revision) return blocks
  const next = blocks.slice()
  next[index] = block
  return next.sort((a, b) => a.startMs - b.startMs || a.id.localeCompare(b.id))
}

function settle(client: QueryClient) {
  return {
    onSuccess: (result: BlockResult) => {
      client.setQueriesData<TimeBlock[]>({ queryKey: blocksKey }, current => mergeBlock(current, result.block))
      if (result.taskChanged) void client.invalidateQueries({ queryKey: tasksKey })
    },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => client.invalidateQueries({ queryKey: blocksKey }),
  }
}

export const createBlockOptions = (client: QueryClient) =>
  mutationOptions<BlockResult, CommandError, NewBlock>({ ...localWriteOptions, mutationFn: scheduleClient.create, ...settle(client) })

export const editBlockOptions = (client: QueryClient) =>
  mutationOptions<BlockResult, CommandError, BlockEdit>({ ...localWriteOptions, mutationFn: scheduleClient.edit, ...settle(client) })

/** Move or resize with an optimistic placement (drag, keyboard). */
export function rescheduleBlockOptions(client: QueryClient) {
  return mutationOptions<BlockResult, CommandError, BlockReschedule & { preview?: Pick<TimeBlock, 'startMs' | 'endMs'> }, { previous: [readonly unknown[], TimeBlock[] | undefined][] }>({
    ...localWriteOptions,
    mutationFn: ({ preview: _preview, ...change }) => scheduleClient.reschedule(change),
    onMutate: async change => {
      await client.cancelQueries({ queryKey: blocksKey })
      const previous = client.getQueriesData<TimeBlock[]>({ queryKey: blocksKey })
      if (change.preview) {
        const { startMs, endMs } = change.preview
        client.setQueriesData<TimeBlock[]>({ queryKey: blocksKey }, current => current?.map(block => block.id === change.id
          ? { ...block, startMs, endMs, localDate: change.date, startTime: change.startTime, durationMinutes: change.durationMinutes }
          : block))
      }
      return { previous }
    },
    onError: (_error, _change, context) => context?.previous.forEach(([key, data]) => client.setQueryData(key, data)),
    ...settle(client),
  })
}

export const deleteBlockOptions = (client: QueryClient) =>
  mutationOptions<boolean, CommandError, string>({
    ...localWriteOptions,
    mutationFn: scheduleClient.remove,
    onSuccess: (_removed, id) => client.setQueriesData<TimeBlock[]>({ queryKey: blocksKey }, current => current?.filter(block => block.id !== id)),
    onSettled: () => client.invalidateQueries({ queryKey: blocksKey }),
  })

/** Refresh blocks when any window commits a schedule change. Mount once (App). */
export function useScheduleEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    let stop: (() => void) | undefined
    void listenForChange('schedule', () => client.invalidateQueries({ queryKey: blocksKey })).then(unlisten => {
      if (active) stop = unlisten
      else unlisten()
    })
    return () => {
      active = false
      stop?.()
    }
  }, [client])
}

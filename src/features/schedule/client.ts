import { command } from '../../lib/native'
import { isBlockResult, isTimeBlocks, type BlockEdit, type BlockReschedule, type BlockResult, type NewBlock, type RangeQuery, type TimeBlock } from './contracts'

const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'

/** Time block commands (lead-owned). Used by Planner, Calendar and Home. */
export const scheduleClient = {
  range: (query: RangeQuery) => command<TimeBlock[]>('get_time_blocks', { query }, isTimeBlocks),
  forTask: (taskId: string) => command<TimeBlock[]>('get_task_time_blocks', { taskId }, isTimeBlocks),
  create: (block: NewBlock) => command<BlockResult>('create_time_block', { block }, isBlockResult),
  edit: (edit: BlockEdit) => command<BlockResult>('edit_time_block', { edit }, isBlockResult),
  reschedule: (change: BlockReschedule) => command<BlockResult>('reschedule_time_block', { change }, isBlockResult),
  remove: (id: string) => command<boolean>('delete_time_block', { id }, isBoolean),
}

/** Time block contract (lead-owned, mirrors `src-tauri/src/schedule.rs`). */
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isLocalDate, isWallTime } from '../../lib/time'

export const blockKinds = ['task', 'focus', 'personal', 'routine', 'break'] as const
export type BlockKind = typeof blockKinds[number]
export const blockStatuses = ['planned', 'done', 'skipped'] as const
export type BlockStatus = typeof blockStatuses[number]

export type TimeBlock = {
  id: string
  title: string
  taskId: string | null
  areaId: string | null
  kind: BlockKind
  startMs: number
  endMs: number
  timeZone: string
  localDate: string
  startTime: string
  durationMinutes: number
  notes: string
  status: BlockStatus
  revision: number
}

export type Placement = { date: string; startTime: string; durationMinutes: number; timeZone: string }
export type NewBlock = Placement & {
  id: string
  title?: string
  taskId?: string
  areaId?: string
  kind: BlockKind
  notes?: string
}
export type BlockEdit = {
  id: string
  expectedRevision: number
  title: string
  areaId: string | null
  kind: BlockKind
  notes: string
  status: BlockStatus
}
export type BlockReschedule = Placement & { id: string; expectedRevision: number }
export type RangeQuery = { from: string; to: string; timeZone: string }
export type BlockResult = { block: TimeBlock; conflicts: string[]; changed: boolean; taskChanged: boolean }

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)

export function isTimeBlock(value: unknown): value is TimeBlock {
  if (!object(value)) return false
  const block = value
  return isId(block.id) && typeof block.title === 'string'
    && nullable(isId)(block.taskId) && nullable(isId)(block.areaId)
    && oneOf(blockKinds)(block.kind)
    && isInstant(block.startMs) && isInstant(block.endMs) && (block.endMs as number) > (block.startMs as number)
    && typeof block.timeZone === 'string' && isLocalDate(block.localDate) && isWallTime(block.startTime)
    && Number.isInteger(block.durationMinutes) && typeof block.notes === 'string'
    && oneOf(blockStatuses)(block.status) && isRevision(block.revision)
}

export const isTimeBlocks = (value: unknown): value is TimeBlock[] => Array.isArray(value) && value.every(isTimeBlock)

export function isBlockResult(value: unknown): value is BlockResult {
  if (!object(value)) return false
  const result = value
  return isTimeBlock(result.block)
    && Array.isArray(result.conflicts) && result.conflicts.every(isId)
    && typeof result.changed === 'boolean' && typeof result.taskChanged === 'boolean'
}

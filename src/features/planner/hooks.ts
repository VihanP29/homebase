import { useEffect, useMemo, useState } from 'react'
import type { AreaColor, TaskOverview } from '../../lib/contracts'
import type { TimeBlock } from '../schedule/contracts'

/** Current time, refreshed every `intervalMs` (timers and the now-line). */
export function useNow(intervalMs = 1000): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), intervalMs)
    return () => window.clearInterval(timer)
  }, [intervalMs])
  return now
}

export type AreaLookup = {
  color: (areaId: string | null | undefined) => AreaColor | null
  name: (areaId: string | null | undefined) => string | null
  /** A block's category: its own area, else its task's area. */
  blockArea: (block: Pick<TimeBlock, 'areaId' | 'taskId'>) => string | null
}

/** Category colors and names from the shared task overview (areas are categories). */
export function useAreaLookup(overview: TaskOverview | undefined): AreaLookup {
  return useMemo(() => {
    const areas = new Map(overview?.areas.map(area => [area.id, area]))
    const listArea = new Map(overview?.lists.map(list => [list.id, list.areaId]))
    const taskArea = new Map(overview?.tasks.map(task => [task.id, listArea.get(task.listId) ?? null]))
    return {
      color: id => (id && areas.get(id)?.color) || null,
      name: id => (id && areas.get(id)?.name) || null,
      blockArea: block => block.areaId ?? (block.taskId ? taskArea.get(block.taskId) ?? null : null),
    }
  }, [overview])
}

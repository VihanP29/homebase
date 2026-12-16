import { useMemo, type ReactNode } from 'react'
import type { Area, Task, TaskList, TaskOverview } from '../../lib/contracts'
import { TaskRow } from './TaskRow'
import { nest, subtaskProgress } from './views'

/** Everything a task row needs from its workspace, shared by all list-like views. */
export type RowContext = {
  overview: TaskOverview
  today: string
  onOpen: (task: Task) => void
  openId: string | null
  focusId: string | null
  selection: Set<string> | null
  toggleSelection: (id: string) => void
  /** Enables drag handles and drop-before targets. */
  onMove?: (taskId: string, listId: string, beforeId?: string) => void
  /** Hide the list chip when the section already names the list. */
  hideList?: boolean
}

export function useLookups(overview: TaskOverview) {
  return useMemo(() => {
    const status = new Map(overview.tasks.map(task => [task.id, task.status]))
    const blocked = new Map<string, number>()
    for (const d of overview.dependencies) {
      if (status.get(d.dependsOnTaskId) === 'open') blocked.set(d.taskId, (blocked.get(d.taskId) ?? 0) + 1)
    }
    return {
      blocked,
      lists: new Map<string, TaskList>(overview.lists.map(list => [list.id, list])),
      areas: new Map<string, Area>(overview.areas.map(area => [area.id, area])),
    }
  }, [overview])
}

/** Rows with their subtasks nested beneath, in the given order. */
export function TaskRows({ tasks, context, empty }: { tasks: Task[]; context: RowContext; empty?: ReactNode }) {
  const { lists, areas, blocked } = useLookups(context.overview)
  if (tasks.length === 0) return empty ? <>{empty}</> : null
  const row = (task: Task, subtask: boolean) => {
    const list = lists.get(task.listId)
    const progress = subtask ? undefined : subtaskProgress(context.overview.tasks, task.id)
    return <TaskRow key={task.id} task={task} today={context.today} onOpen={context.onOpen}
      selected={task.id === context.openId} focusable tabStop={task.id === context.focusId}
      list={context.hideList ? undefined : list} area={list ? areas.get(list.areaId) : undefined}
      selection={context.selection ? { selected: context.selection.has(task.id), onToggle: () => context.toggleSelection(task.id) } : undefined}
      draggable={context.onMove !== undefined && !subtask} subtask={subtask}
      subtasks={progress} blocked={blocked.get(task.id)}
      onDropBefore={context.onMove && !subtask ? id => context.onMove!(id, task.listId, task.id) : undefined} />
  }
  return <ul className="task-list">
    {nest(tasks).flatMap(({ task, subtasks }) => [row(task, false), ...subtasks.map(child => row(child, true))])}
  </ul>
}

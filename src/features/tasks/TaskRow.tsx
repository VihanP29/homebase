import { useState, type DragEvent, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Area, Task, TaskList } from '../../lib/contracts'
import { useCreateTask, useTaskStatus } from './query'
import { dateLabel, estimateLabel, type CreateDefaults } from './views'

const priorityNames = { 1: 'High priority', 2: 'Medium priority', 3: 'Low priority' } as const
/** HTML drag-and-drop payload type for a task id. */
export const taskDragType = 'application/x-homebase-task'

export function dragTask(event: DragEvent, task: Task) {
  event.dataTransfer.setData(taskDragType, task.id)
  event.dataTransfer.effectAllowed = 'move'
  const row = (event.currentTarget as HTMLElement).closest('li')
  if (row) event.dataTransfer.setDragImage(row, 12, 12)
}

export const draggedTask = (event: DragEvent) =>
  event.dataTransfer.types.includes(taskDragType) ? event.dataTransfer.getData(taskDragType) : ''

/**
 * One task: checkbox completes without navigation, title opens the inspector.
 * Widgets use only `task`, `today`, `list` and `onOpen`; the Tasks workspace adds
 * keyboard focus, selection, drag and detail chips through optional props.
 */
export function TaskRow({ task, today, list, onOpen, selected, area, focusable, tabStop, selection, draggable,
  subtasks, blocked, subtask, onDropBefore }: {
  task: Task; today: string; list?: TaskList; onOpen?: (task: Task) => void; selected?: boolean
  /** Shows the area color marker next to the list chip. */
  area?: Area
  /** Row is a keyboard focus target (`data-task-row`), with a roving tab stop. */
  focusable?: boolean; tabStop?: boolean
  selection?: { selected: boolean; onToggle: () => void }
  draggable?: boolean
  subtasks?: { done: number; total: number }
  /** Number of open tasks blocking this one. */
  blocked?: number
  subtask?: boolean
  /** Dropping another task on this row places it before this one. */
  onDropBefore?: (taskId: string) => void
}) {
  const status = useTaskStatus()
  const [over, setOver] = useState(false)
  const done = task.status === 'completed'
  const overdue = !done && task.dueDate !== null && task.dueDate < today
  const classes = ['task-row', done && 'done', selected && 'selected', subtask && 'subtask', over && 'drop-before']
    .filter(Boolean).join(' ')
  return <li className={classes} data-task-row={focusable ? task.id : undefined}
    tabIndex={focusable ? (tabStop ? 0 : -1) : undefined}
    aria-label={focusable ? `${task.title}${done ? ', completed' : ''}` : undefined}
    onDragOver={onDropBefore ? event => {
      if (!event.dataTransfer.types.includes(taskDragType)) return
      event.preventDefault()
      event.stopPropagation()
      setOver(true)
    } : undefined}
    onDragLeave={onDropBefore ? () => setOver(false) : undefined}
    onDrop={onDropBefore ? event => {
      const id = draggedTask(event)
      setOver(false)
      if (!id || id === task.id) return
      event.preventDefault()
      event.stopPropagation()
      onDropBefore(id)
    } : undefined}>
    {draggable && <span className="drag-handle" draggable aria-hidden="true" title="Drag to another list"
      onDragStart={event => dragTask(event, task)}>⠿</span>}
    {selection && <input type="checkbox" className="select-box" checked={selection.selected}
      aria-label={`Select ${task.title}`} onChange={selection.onToggle} />}
    <input type="checkbox" checked={done} aria-label={`${done ? 'Reopen' : 'Complete'} ${task.title}`}
      onChange={() => status.toggle(task)} tabIndex={focusable ? -1 : undefined} />
    {onOpen
      ? <button type="button" className="task-title" onClick={() => onOpen(task)} tabIndex={focusable ? -1 : undefined}>{task.title}</button>
      : <span className="task-title">{task.title}</span>}
    <span className="task-meta">
      {task.priority !== null && <span className={`flag p${task.priority}`} title={priorityNames[task.priority]}
        aria-label={priorityNames[task.priority]}>⚑</span>}
      {blocked !== undefined && blocked > 0 && <span className="chip blocked" title="Waiting on other tasks">Blocked · {blocked}</span>}
      {subtasks && subtasks.total > 0 && <span className="chip" title="Subtasks done">☑ {subtasks.done}/{subtasks.total}</span>}
      {task.stage === 'doing' && !done && <span className="chip doing">In progress</span>}
      {task.estimateMinutes !== null && <span className="chip" title="Estimate">◷ {estimateLabel(task.estimateMinutes)}</span>}
      {task.tags.map(tag => <span key={tag} className="chip tag">#{tag}</span>)}
      {list && <span className="chip">{area && <i className="area-dot" data-color={area.color ?? 'none'} aria-hidden="true" />}{list.name}</span>}
      {task.someday && !done && <span className="chip" title="Deferred without a date">Someday</span>}
      {task.plannedDate && <span className="chip" title="Planned work date">Plan · {dateLabel(task.plannedDate, today)}</span>}
      {task.dueDate && <span className={`chip${overdue ? ' overdue' : ''}`} title="Deadline">
        Due · {dateLabel(task.dueDate, today)}{overdue ? ' (overdue)' : ''}</span>}
    </span>
    {status.error && <span className="row-error" role="alert">Not saved. Try again.</span>}
  </li>
}

/** Inline creation. Keeps the same client id until success so a retry can't duplicate. */
export function QuickAdd({ defaults, label = 'Add a task', compact }: {
  defaults: CreateDefaults; label?: string; compact?: boolean
}) {
  const [title, setTitle] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const create = useCreateTask()
  const submit = (event: FormEvent) => {
    event.preventDefault()
    const trimmed = title.trim()
    if (!trimmed || create.isPending) return
    create.mutate({ id, title: trimmed, ...defaults }, {
      onSuccess: () => { setTitle(''); setId(crypto.randomUUID()) },
    })
  }
  return <form className={`quick-add${compact ? ' compact' : ''}`} onSubmit={submit}>
    <input aria-label={label} placeholder={`${label}…`} value={title} maxLength={500}
      onChange={event => { setTitle(event.target.value); if (create.isError) create.reset() }} />
    <Button type="submit" disabled={!title.trim() || create.isPending}>{create.isPending ? 'Adding…' : 'Add'}</Button>
    {create.error && <ErrorNotice error={create.error} />}
  </form>
}

import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Task, TaskList } from '../../lib/contracts'
import { useCreateTask, useTaskStatus } from './query'
import { dateLabel } from './views'

const priorityNames = { 1: 'High priority', 2: 'Medium priority', 3: 'Low priority' } as const

export function TaskRow({ task, today, list, onOpen, selected }: {
  task: Task; today: string; list?: TaskList; onOpen?: (task: Task) => void; selected?: boolean
}) {
  const status = useTaskStatus()
  const done = task.status === 'completed'
  const overdue = !done && task.dueDate !== null && task.dueDate < today
  return <li className={`task-row${done ? ' done' : ''}${selected ? ' selected' : ''}`}>
    <input type="checkbox" checked={done} aria-label={`${done ? 'Reopen' : 'Complete'} ${task.title}`}
      onChange={() => status.toggle(task)} />
    {onOpen
      ? <button type="button" className="task-title" onClick={() => onOpen(task)}>{task.title}</button>
      : <span className="task-title">{task.title}</span>}
    <span className="task-meta">
      {task.priority !== null && <span className={`flag p${task.priority}`} title={priorityNames[task.priority]}
        aria-label={priorityNames[task.priority]}>⚑</span>}
      {list && <span className="chip">{list.name}</span>}
      {task.plannedDate && <span className="chip" title="Planned work date">Plan · {dateLabel(task.plannedDate, today)}</span>}
      {task.dueDate && <span className={`chip${overdue ? ' overdue' : ''}`} title="Deadline">
        Due · {dateLabel(task.dueDate, today)}{overdue ? ' (overdue)' : ''}</span>}
    </span>
    {status.error && <span className="row-error" role="alert">Not saved. Try again.</span>}
  </li>
}

export function QuickAdd({ defaults, label = 'Add a task' }: {
  defaults: { plannedDate?: string; listId?: string }; label?: string
}) {
  const [title, setTitle] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const create = useCreateTask()
  const submit = (event: FormEvent) => {
    event.preventDefault()
    const trimmed = title.trim()
    if (!trimmed || create.isPending) return
    // Keep the same id until success so a retry cannot create a duplicate.
    create.mutate({ id, title: trimmed, ...defaults }, {
      onSuccess: () => { setTitle(''); setId(crypto.randomUUID()) },
    })
  }
  return <form className="quick-add" onSubmit={submit}>
    <input aria-label={label} placeholder={`${label}…`} value={title} maxLength={500}
      onChange={event => { setTitle(event.target.value); if (create.isError) create.reset() }} />
    <Button type="submit" disabled={!title.trim() || create.isPending}>{create.isPending ? 'Adding…' : 'Add'}</Button>
    {create.error && <ErrorNotice error={create.error} />}
  </form>
}

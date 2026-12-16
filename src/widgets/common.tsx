import { useMemo, useState, type FormEvent, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../components/ui'
import type { NewTask, TaskList, TaskOverview } from '../lib/contracts'
import { useCreateTask, useTasks, useToday } from '../features/tasks/query'
import { TaskRow } from '../features/tasks/TaskRow'
import type { Task } from '../lib/contracts'

/** Loading and error states shared by task widgets over the one task query. */
export function WithTasks({ children }: {
  children: (data: { overview: TaskOverview; lists: ReadonlyMap<string, TaskList>; today: string }) => ReactNode
}) {
  const query = useTasks()
  const today = useToday()
  const lists = useMemo(() => new Map(query.data?.lists.map(list => [list.id, list])), [query.data])
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading tasks…</p>
  return <>{children({ overview: query.data, lists, today })}</>
}

export function TaskRows({ tasks, lists, today, label }: { tasks: Task[]; lists: ReadonlyMap<string, TaskList>; today: string; label: string }) {
  return <ul className="task-list compact" aria-label={label}>
    {tasks.map(task => <TaskRow key={task.id} task={task} today={today} list={lists.get(task.listId)} />)}
  </ul>
}

export function MoreLink({ hidden }: { hidden: number }) {
  return hidden > 0 ? <a className="muted small" href="#tasks">{hidden} more in Tasks</a> : null
}

/**
 * Inline task creation with fixed defaults (priority, list) and an optional
 * required deadline. Keeps the same client id until success so a retry
 * cannot create a duplicate.
 */
export function AddTask({ defaults, label, withDueDate }: {
  defaults: Omit<NewTask, 'id' | 'title'>; label: string; withDueDate?: { min: string }
}) {
  const [title, setTitle] = useState('')
  const [due, setDue] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const create = useCreateTask()
  const ready = title.trim() !== '' && (!withDueDate || due !== '')
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!ready || create.isPending) return
    create.mutate({ ...defaults, id, title: title.trim(), ...(withDueDate ? { dueDate: due } : {}) }, {
      onSuccess: () => { setTitle(''); setDue(''); setId(crypto.randomUUID()) },
    })
  }
  return <form className="quick-add" onSubmit={submit}>
    <input aria-label={label} placeholder={`${label}…`} value={title} maxLength={500}
      onChange={event => { setTitle(event.target.value); if (create.isError) create.reset() }} />
    {withDueDate && <input type="date" aria-label="Deadline" value={due} min={withDueDate.min}
      onChange={event => setDue(event.target.value)} />}
    <Button type="submit" disabled={!ready || create.isPending}>{create.isPending ? 'Adding…' : 'Add'}</Button>
    {create.error && <ErrorNotice error={create.error} />}
  </form>
}

// ---- Settings form fields ----

export function TitleField({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const invalid = value.trim() === '' || value.length > 60
  return <label className="w-field">Title
    <input value={value} maxLength={60} required aria-invalid={invalid} onChange={event => onChange(event.target.value)} />
    {invalid && <span className="w-field-error">Enter a title of up to 60 characters.</span>}
  </label>
}

export function NumberField({ label, value, min, max, onChange }: {
  label: string; value: number; min: number; max: number; onChange: (value: number) => void
}) {
  const invalid = !Number.isInteger(value) || value < min || value > max
  return <label className="w-field">{label}
    <input type="number" inputMode="numeric" min={min} max={max} step={1} value={Number.isFinite(value) ? value : ''}
      aria-invalid={invalid} onChange={event => onChange(event.target.value === '' ? NaN : Number(event.target.value))} />
    {invalid && <span className="w-field-error">Enter a whole number from {min} to {max}.</span>}
  </label>
}

export function CheckField({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return <label className="w-check"><input type="checkbox" checked={checked} onChange={event => onChange(event.target.checked)} />{label}</label>
}

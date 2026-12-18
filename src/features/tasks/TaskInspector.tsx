import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from 'react'
import { TaskProjectPicker } from '../projects/TaskProjectPicker'
import { Button, ErrorNotice } from '../../components/ui'
import {
  isLocalDate, type CommandError, type Priority, type Stage, type Task, type TaskOverview,
} from '../../lib/contracts'
import { taskClient } from '../../lib/native'
import { QuickAdd, TaskRow } from './TaskRow'
import { RecurrenceEditor, TaskReminders } from '../reminders'
import { useArchiveTask, useEditTask, useTaskHistory, useTaskMutation, useTaskStatus, useTasksWrite } from './query'
import { estimateLabel, parseEstimate, parseTags, postpone, subtaskProgress, type Postpone } from './views'

const fields = (task: Task) => ({
  title: task.title, notes: task.notes, listId: task.listId, parentTaskId: task.parentTaskId ?? '',
  priority: task.priority ?? 0, dueDate: task.dueDate ?? '', plannedDate: task.plannedDate ?? '',
  someday: task.someday, stage: task.stage as Stage,
  estimate: task.estimateMinutes === null ? '' : estimateLabel(task.estimateMinutes), tags: task.tags.join(', '),
})
type Fields = ReturnType<typeof fields>
const same = (a: Fields, b: Fields) => (Object.keys(a) as (keyof Fields)[]).every(key => a[key] === b[key])

const fieldMessages: Record<string, string> = {
  someday: 'Someday tasks have no planned date. Clear the date or Someday.',
  parentTaskId: 'That parent isn’t available. Subtasks are one level deep, and a task with subtasks can’t become one.',
  listId: 'Choose an active list. A subtask stays in its parent’s list.',
  dependsOnTaskId: 'That would create a circular dependency.',
  estimateMinutes: 'Estimates are between 1 minute and 7 days.',
  tags: 'Tags are up to 60 characters, without commas, and at most 20 per task.',
}
export const fieldMessage = (error: CommandError & { field?: string }) =>
  error.code === 'validation' && error.field ? fieldMessages[error.field] : undefined

function Problem({ error, children }: { error: CommandError; children?: ReactNode }) {
  const detail = fieldMessage(error)
  return <ErrorNotice error={error}>{detail && <p className="muted">{detail}</p>}{children}</ErrorNotice>
}

export function TaskInspector({ task, overview, today, onClose, onOpen }: {
  task: Task; overview: TaskOverview; today: string; onClose: () => void; onOpen: (id: string) => void
}) {
  const [draft, setDraft] = useState(() => fields(task))
  const [base, setBase] = useState(() => ({ revision: task.revision, fields: fields(task) }))
  // A change elsewhere: adopt it when there are no local edits; when only
  // untouched fields changed (completion, stage), rebase silently. Otherwise
  // keep the base so saving reports a conflict.
  useEffect(() => {
    if (task.revision === base.revision) return
    if (same(draft, base.fields)) {
      setDraft(fields(task))
      setBase({ revision: task.revision, fields: fields(task) })
    } else if (same(fields(task), base.fields)) setBase(current => ({ ...current, revision: task.revision }))
  }, [task, base, draft])
  const edit = useEditTask()
  const archive = useArchiveTask()
  const status = useTaskStatus()
  const reload = () => { setDraft(fields(task)); setBase({ revision: task.revision, fields: fields(task) }); edit.reset() }
  const stale = edit.error?.code === 'conflict' || archive.error?.code === 'conflict'
  const estimate = parseEstimate(draft.estimate)
  const parent = overview.tasks.find(item => item.id === draft.parentTaskId)
  const listId = parent ? parent.listId : draft.listId
  const invalid = !draft.title.trim() || estimate === undefined
    || (draft.dueDate !== '' && !isLocalDate(draft.dueDate))
    || (!draft.someday && draft.plannedDate !== '' && !isLocalDate(draft.plannedDate))
  const set = (patch: Partial<Fields>) => { setDraft(current => ({ ...current, ...patch })); edit.reset() }
  const hasSubtasks = overview.tasks.some(item => item.parentTaskId === task.id)
  const parents = useMemo(() => overview.tasks.filter(item => item.parentTaskId === null && item.id !== task.id
    && item.status === 'open'), [overview.tasks, task.id])
  const lists = new Map(overview.lists.map(list => [list.id, list]))

  const save = (event: FormEvent) => {
    event.preventDefault()
    if (invalid) return
    edit.mutate({
      id: task.id, expectedRevision: base.revision, listId,
      title: draft.title.trim(), notes: draft.notes,
      priority: draft.priority === 0 ? null : draft.priority as Priority,
      dueDate: draft.dueDate || null, plannedDate: draft.someday ? null : draft.plannedDate || null,
      parentTaskId: draft.parentTaskId || null, estimateMinutes: estimate ?? null,
      someday: draft.someday, stage: draft.stage, tags: parseTags(draft.tags),
    }, { onSuccess: saved => { setDraft(fields(saved)); setBase({ revision: saved.revision, fields: fields(saved) }) } })
  }

  return <aside className="inspector card" aria-label="Task details"
    onKeyDown={event => { if (event.key === 'Escape') { event.stopPropagation(); onClose() } }}>
    <div className="widget-header">
      <h2>Task details</h2>
      <Button aria-label="Close task details" onClick={onClose}>Close</Button>
    </div>
    <div className="inspector-status">
      <Button className={task.status === 'open' ? 'primary' : ''} disabled={status.isPending}
        onClick={() => status.toggle(task)}>{task.status === 'open' ? 'Complete' : 'Reopen'}</Button>
      {task.parentTaskId && <span className="muted small">Subtask of{' '}
        <button type="button" className="link-button" onClick={() => onOpen(task.parentTaskId!)}>
          {overview.tasks.find(item => item.id === task.parentTaskId)?.title ?? 'its parent'}</button></span>}
    </div>
    {status.error && <ErrorNotice error={status.error} />}
    <form className="inspector-form" onSubmit={save}>
      <label>Title<input value={draft.title} maxLength={500} required onChange={e => set({ title: e.target.value })} /></label>
      <label>List<select value={listId} disabled={parent !== undefined} onChange={e => set({ listId: e.target.value })}>
        {overview.lists.map(list => <option key={list.id} value={list.id}>{list.areaName} · {list.name}</option>)}
      </select></label>
      <label>Subtask of<select value={draft.parentTaskId} disabled={hasSubtasks}
        onChange={e => set({ parentTaskId: e.target.value })}>
        <option value="">None (top-level task)</option>
        {parents.map(item => <option key={item.id} value={item.id}>{item.title} · {lists.get(item.listId)?.name}</option>)}
      </select></label>
      {parent && <p className="muted small">Subtasks stay in their parent’s list and move with it.</p>}
      {hasSubtasks && <p className="muted small">This task has subtasks, so it can’t become a subtask.</p>}
      <div className="date-pair">
        <label>Priority<select value={draft.priority} onChange={e => set({ priority: Number(e.target.value) })}>
          <option value={0}>None</option><option value={1}>High</option><option value={2}>Medium</option><option value={3}>Low</option>
        </select></label>
        <label>Board column<select value={draft.stage} onChange={e => set({ stage: e.target.value as Stage })}>
          <option value="todo">To do</option><option value="doing">In progress</option>
        </select></label>
      </div>
      <div className="date-pair">
        <label>Planned for<input type="date" value={draft.someday ? '' : draft.plannedDate} disabled={draft.someday}
          onChange={e => set({ plannedDate: e.target.value })} /></label>
        <label>Deadline<input type="date" value={draft.dueDate} onChange={e => set({ dueDate: e.target.value })} /></label>
      </div>
      <label className="check-label"><input type="checkbox" checked={draft.someday}
        onChange={e => set({ someday: e.target.checked, plannedDate: e.target.checked ? '' : draft.plannedDate })} />
        Someday (deferred, no planned date)</label>
      <p className="muted small">The planned date is when you intend to work on it. Changing it never moves the deadline.</p>
      <div className="date-pair">
        <label>Estimate<input value={draft.estimate} placeholder="e.g. 45m or 1h 30m" aria-invalid={estimate === undefined}
          onChange={e => set({ estimate: e.target.value })} /></label>
        <label>Tags<input value={draft.tags} placeholder="Comma separated" list="task-tag-options"
          onChange={e => set({ tags: e.target.value })} /></label>
      </div>
      <datalist id="task-tag-options">{overview.tags.map(tag => <option key={tag.id} value={tag.name} />)}</datalist>
      {estimate === undefined && <p className="field-error" role="alert">Enter minutes (90), or hours and minutes (1h 30m), up to 7 days.</p>}
      <label>Notes<textarea rows={4} value={draft.notes} maxLength={20000} onChange={e => set({ notes: e.target.value })} /></label>
      <div className="form-actions">
        <Button type="submit" className="primary" disabled={invalid || edit.isPending || same(draft, base.fields)}>
          {edit.isPending ? 'Saving…' : 'Save'}</Button>
        {edit.isSuccess && same(draft, base.fields) && <span className="muted" role="status">Saved</span>}
      </div>
      {(edit.error || archive.error) && <Problem error={(edit.error ?? archive.error)!}>
        {stale && <><p className="muted">This task changed elsewhere. Your edits are still here.</p>
          <Button onClick={reload}>Discard my edits and load latest</Button></>}
      </Problem>}
    </form>
    <TaskActions task={task} today={today} onOpen={onOpen} onArchive={() => archive.mutate(
      { id: task.id, expectedRevision: base.revision }, { onSuccess: onClose })} archiving={archive.isPending} />
    {task.parentTaskId === null && <Subtasks task={task} overview={overview} today={today} onOpen={onOpen} />}
    <Dependencies task={task} overview={overview} onOpen={onOpen} />
    <TaskProjectPicker taskId={task.id} />
    <RecurrenceEditor task={task} today={today} /><TaskReminders task={task} />
    <History taskId={task.id} />
  </aside>
}

function TaskActions({ task, today, onOpen, onArchive, archiving }: {
  task: Task; today: string; onOpen: (id: string) => void; onArchive: () => void; archiving: boolean
}) {
  const [copyId, setCopyId] = useState(() => crypto.randomUUID())
  const [copied, setCopied] = useState<string | null>(null)
  const duplicate = useTaskMutation(taskClient.duplicate)
  const reschedule = useTasksWrite(taskClient.reschedule)
  const later = (option: Postpone) => reschedule.mutate({ ids: [task.id], ...postpone(option, today) })
  return <section className="inspector-section" aria-label="Task actions">
    <div className="form-actions">
      <span className="muted small">Postpone</span>
      <Button disabled={reschedule.isPending} onClick={() => later('tomorrow')}>Tomorrow</Button>
      <Button disabled={reschedule.isPending} onClick={() => later('next_week')}>Next week</Button>
      <Button disabled={reschedule.isPending || task.someday} onClick={() => later('someday')}>Someday</Button>
    </div>
    <div className="form-actions">
      <Button disabled={duplicate.isPending} onClick={() => duplicate.mutate({ id: task.id, newId: copyId }, {
        onSuccess: copy => { setCopied(copy.id); setCopyId(crypto.randomUUID()) },
      })}>{duplicate.isPending ? 'Duplicating…' : 'Duplicate'}</Button>
      <Button disabled={archiving} onClick={onArchive}>Archive</Button>
      {copied && <span role="status" className="small">Copy created. <button type="button" className="link-button"
        onClick={() => onOpen(copied)}>Open copy</button></span>}
    </div>
    {(duplicate.error || reschedule.error) && <Problem error={(duplicate.error ?? reschedule.error)!} />}
  </section>
}

function Subtasks({ task, overview, today, onOpen }: {
  task: Task; overview: TaskOverview; today: string; onOpen: (id: string) => void
}) {
  const subtasks = overview.tasks.filter(item => item.parentTaskId === task.id)
  const { done, total } = subtaskProgress(overview.tasks, task.id)
  return <section className="inspector-section" aria-label="Subtasks">
    <h3 className="section-label">Subtasks {total > 0 && <span className="muted">{done}/{total}</span>}</h3>
    {subtasks.length > 0 && <ul className="task-list compact">
      {subtasks.map(item => <TaskRow key={item.id} task={item} today={today} onOpen={next => onOpen(next.id)} />)}
    </ul>}
    <QuickAdd key={task.id} compact label="Add a subtask" defaults={{ parentTaskId: task.id }} />
  </section>
}

function Dependencies({ task, overview, onOpen }: { task: Task; overview: TaskOverview; onOpen: (id: string) => void }) {
  const [choice, setChoice] = useState('')
  const add = useTasksWrite(taskClient.addDependency)
  const remove = useTasksWrite(taskClient.removeDependency)
  const byId = new Map(overview.tasks.map(item => [item.id, item]))
  const blockers = overview.dependencies.filter(d => d.taskId === task.id).map(d => byId.get(d.dependsOnTaskId))
    .filter((item): item is Task => item !== undefined)
  const blocking = overview.dependencies.filter(d => d.dependsOnTaskId === task.id).map(d => byId.get(d.taskId))
    .filter((item): item is Task => item !== undefined)
  const candidates = overview.tasks.filter(item => item.id !== task.id && item.status === 'open'
    && !blockers.some(blocker => blocker.id === item.id))
  return <section className="inspector-section" aria-label="Dependencies">
    <h3 className="section-label">Blocked by</h3>
    {blockers.length === 0 ? <p className="muted small">Not waiting on other tasks.</p>
      : <ul className="plain-list">{blockers.map(item => <li key={item.id}>
        <button type="button" className={`link-button${item.status === 'completed' ? ' done' : ''}`}
          onClick={() => onOpen(item.id)}>{item.title}</button>
        {item.status === 'completed' && <span className="muted small"> (done)</span>}
        <Button className="ghost" aria-label={`Remove dependency on ${item.title}`} disabled={remove.isPending}
          onClick={() => remove.mutate({ taskId: task.id, dependsOnTaskId: item.id })}>Remove</Button>
      </li>)}</ul>}
    <form className="inline-form" onSubmit={event => {
      event.preventDefault()
      if (choice) add.mutate({ taskId: task.id, dependsOnTaskId: choice }, { onSuccess: () => setChoice('') })
    }}>
      <select aria-label="Add a task this one waits on" value={choice} onChange={e => { setChoice(e.target.value); add.reset() }}>
        <option value="">Waits on…</option>
        {candidates.map(item => <option key={item.id} value={item.id}>{item.title}</option>)}
      </select>
      <Button type="submit" disabled={!choice || add.isPending}>Add</Button>
    </form>
    {(add.error || remove.error) && <Problem error={(add.error ?? remove.error)!} />}
    {blocking.length > 0 && <>
      <h3 className="section-label">Blocking</h3>
      <ul className="plain-list">{blocking.map(item => <li key={item.id}>
        <button type="button" className="link-button" onClick={() => onOpen(item.id)}>{item.title}</button></li>)}</ul>
    </>}
  </section>
}

const timeFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })

export function History({ taskId }: { taskId: string }) {
  const history = useTaskHistory(taskId)
  return <section className="inspector-section" aria-label="Completion history">
    <h3 className="section-label">Completion history</h3>
    {!history.data ? history.error
      ? <ErrorNotice error={history.error}><Button onClick={() => void history.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading history…</p>
      : history.data.length === 0 ? <p className="muted small">Not completed yet.</p>
        : <ol className="plain-list history">{history.data.map(entry => <li key={entry.id}>
          <span>{entry.toStatus === 'completed' ? 'Completed' : 'Reopened'}</span>
          <time className="muted small" dateTime={new Date(entry.changedAt).toISOString()}>{timeFormat.format(entry.changedAt)}</time>
        </li>)}</ol>}
  </section>
}

import { useState, type FormEvent, type ReactNode } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { Priority } from '../../lib/contracts'
import { taskClient } from '../../lib/native'
import { Dialog, Menu } from '../home/Dialog'
import { useToday } from '../tasks/query'
import { projectClient } from './client'
import { limits, type Milestone, type ProjectDetail, type ProjectTask } from './contracts'
import { useProjectTaskStatus, useProjectWrite } from './query'
import { dueLabel, editFrom } from './rules'

const priorityNames = { 1: 'High priority', 2: 'Medium priority', 3: 'Low priority' } as const

/**
 * One project task: the checkbox completes the canonical task (every view
 * updates), the title opens it in the Tasks workspace.
 */
export function ProjectTaskRow({ task, detail, milestones, next, controls = true }: {
  task: ProjectTask; detail?: ProjectDetail; milestones?: Milestone[]; next?: boolean; controls?: boolean
}) {
  const status = useProjectTaskStatus()
  const today = useToday()
  const readOnly = detail?.summary.archivedAt !== null && detail !== undefined
  const milestone = milestones?.find(item => item.id === task.milestoneId)
  const overdue = !task.completed && task.dueDate !== null && task.dueDate < today
  return <li className={`task-row project-task${task.completed ? ' done' : ''}${next ? ' next' : ''}`}>
    {/* An archived project is read-only (ADR-043); its tasks stay editable from Tasks. */}
    <input type="checkbox" checked={task.completed} disabled={status.isPending || readOnly}
      aria-label={`${task.completed ? 'Reopen' : 'Complete'} ${task.title}`}
      onChange={() => status.mutate({ id: task.id, completed: !task.completed })} />
    <a className="task-title" href={href('tasks', task.id)}>{task.title}</a>
    <span className="task-meta">
      {next && <span className="chip accent-chip">{detail?.summary.pinnedTaskId === task.id ? 'Pinned next' : 'Next'}</span>}
      {task.priority && <span className="flag" title={priorityNames[task.priority]} aria-label={priorityNames[task.priority]}>⚑{task.priority}</span>}
      {milestone && <span className="chip">◇ {milestone.title}</span>}
      {task.dueDate && <span className={`chip${overdue ? ' overdue' : ''}`}>{dueLabel(task.dueDate, today)}</span>}
      {task.plannedDate && <span className="chip">Plan {task.plannedDate}</span>}
      {task.someday && <span className="chip">Someday</span>}
      {task.blockedBy.length > 0 && <span className="chip" title={task.blockedBy.map(item => item.title).join(', ')}>
        Blocked by {task.blockedBy.length === 1 ? task.blockedBy[0].title : `${task.blockedBy.length} tasks`}</span>}
    </span>
    {controls && detail && !readOnly && !task.completed && <TaskMenu task={task} detail={detail} />}
    {status.error && <span className="row-error" role="alert">Couldn’t update this task. Try again.</span>}
  </li>
}

function TaskMenu({ task, detail }: { task: ProjectTask; detail: ProjectDetail }) {
  const edit = useProjectWrite(projectClient.edit)
  const move = useProjectWrite(projectClient.setTaskProject, { tasks: true })
  const depend = useProjectWrite(taskClient.addDependency, { tasks: true })
  const [dialog, setDialog] = useState<'milestone' | 'dependency' | null>(null)
  const pinned = detail.summary.pinnedTaskId === task.id
  const error = edit.error ?? move.error ?? depend.error
  return <>
    <Menu label={`Actions for ${task.title}`}>{close => <>
      <button type="button" onClick={() => {
        close()
        edit.mutate({ ...editFrom(detail.summary), pinnedTaskId: pinned ? null : task.id })
      }}>{pinned ? 'Unpin next action' : 'Pin as next action'}</button>
      <button type="button" onClick={() => { close(); setDialog('milestone') }}>Set milestone…</button>
      <button type="button" onClick={() => { close(); setDialog('dependency') }}>Add dependency…</button>
      <button type="button" className="danger-text" onClick={() => {
        close()
        move.mutate({ taskId: task.id, expectedRevision: task.revision, projectId: null, milestoneId: null })
      }}>Remove from project</button>
    </>}</Menu>
    {error && <span className="row-error" role="alert">That change couldn’t be saved. It may have changed elsewhere; try again.</span>}
    {dialog === 'milestone' && <ChoiceDialog title={`Milestone for ${task.title}`} label="Milestone" initial={task.milestoneId ?? ''}
      options={[{ value: '', label: 'No milestone' },
        ...detail.milestones.filter(item => item.archivedAt === null).map(item => ({ value: item.id, label: item.title }))]}
      onClose={() => setDialog(null)}
      onChoose={value => move.mutate({ taskId: task.id, expectedRevision: task.revision, projectId: detail.summary.id, milestoneId: value || null })} />}
    {dialog === 'dependency' && <ChoiceDialog title={`${task.title} depends on`} label="Task" initial=""
      options={detail.tasks.filter(item => item.id !== task.id && !task.blockedBy.some(blocker => blocker.id === item.id))
        .map(item => ({ value: item.id, label: `${item.title}${item.completed ? ' (completed)' : ''}` }))}
      onClose={() => setDialog(null)}
      onChoose={value => value && depend.mutate({ taskId: task.id, dependsOnTaskId: value })} />}
  </>
}

function ChoiceDialog({ title, label, options, initial, onChoose, onClose }: {
  title: string; label: string; options: { value: string; label: string }[]; initial: string
  onChoose: (value: string) => void; onClose: () => void
}) {
  const [value, setValue] = useState(initial || options[0]?.value || '')
  return <FormDialog title={title} onClose={onClose} onSubmit={() => { onChoose(value); onClose() }} disabled={options.length === 0}>
    {options.length === 0
      ? <p className="muted">Nothing to choose from yet.</p>
      : <label>{label}
        <select value={value} autoFocus onChange={event => setValue(event.target.value)}>
          {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
        </select>
      </label>}
  </FormDialog>
}


export function FormDialog({ title, children, onClose, onSubmit, disabled }: {
  title: string; children: ReactNode; onClose: () => void; onSubmit: () => void; disabled?: boolean
}) {
  return <Dialog title={title} onClose={onClose}>
    <form className="project-form" onSubmit={event => { event.preventDefault(); onSubmit() }}>
      {children}
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={disabled}>Save</button>
      </div>
    </form>
  </Dialog>
}

/** Inline create for a project task, optionally under a milestone. */
export function AddProjectTask({ detail, milestoneId = null, compact = false }: {
  detail: ProjectDetail; milestoneId?: string | null; compact?: boolean
}) {
  const create = useProjectWrite(projectClient.createTask, { tasks: true })
  const [title, setTitle] = useState('')
  const [priority, setPriority] = useState<Priority | ''>('')
  const [due, setDue] = useState('')
  const [milestone, setMilestone] = useState(milestoneId ?? '')
  const [id, setId] = useState(() => crypto.randomUUID())
  if (detail.summary.archivedAt !== null) return null
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!title.trim() || create.isPending) return
    create.mutate({
      projectId: detail.summary.id, milestoneId: milestone || null,
      task: { id, title: title.trim(), priority: priority || null, dueDate: due || null },
    }, { onSuccess: () => { setTitle(''); setDue(''); setPriority(''); setId(crypto.randomUUID()) } })
  }
  const open = detail.milestones.filter(item => item.archivedAt === null && item.status === 'open')
  return <form className="quick-add project-quick-add" onSubmit={submit} aria-label="Add a project task">
    <input value={title} maxLength={limits.taskTitle} placeholder="Add a task to this project"
      aria-label="New task title" onChange={event => setTitle(event.target.value)} />
    {!compact && <>
      <select aria-label="Priority" value={priority} onChange={event => setPriority(event.target.value ? Number(event.target.value) as Priority : '')}>
        <option value="">No priority</option><option value="1">High</option><option value="2">Medium</option><option value="3">Low</option>
      </select>
      <input type="date" aria-label="Deadline" value={due} onChange={event => setDue(event.target.value)} />
      {open.length > 0 && <select aria-label="Milestone" value={milestone} onChange={event => setMilestone(event.target.value)}>
        <option value="">No milestone</option>
        {open.map(item => <option key={item.id} value={item.id}>{item.title}</option>)}
      </select>}
    </>}
    <button type="submit" className="button primary" disabled={!title.trim() || create.isPending}>Add</button>
    {create.error && <ErrorNotice error={create.error} />}
  </form>
}

/** Tasks tab: next action, backlog, planned work and completed tasks. */
export function ProjectTasksTab({ detail }: { detail: ProjectDetail }) {
  const nextId = detail.summary.nextAction?.taskId
  const backlog = new Set(detail.backlog)
  const open = detail.tasks.filter(task => !task.completed)
  const planned = open.filter(task => !backlog.has(task.id))
  const unplanned = open.filter(task => backlog.has(task.id))
  const done = detail.tasks.filter(task => task.completed)
  const [showDone, setShowDone] = useState(false)
  const section = (label: string, tasks: ProjectTask[], empty: string) => <section className="task-section" aria-label={label}>
    <h2 className="section-label">{label} <span className="tab-count">{tasks.length}</span></h2>
    {tasks.length === 0
      ? <p className="muted small">{empty}</p>
      : <ul className="task-list">{tasks.map(task =>
        <ProjectTaskRow key={task.id} task={task} detail={detail} milestones={detail.milestones} next={task.id === nextId} />)}</ul>}
  </section>
  return <div className="project-tasks">
    <AddProjectTask detail={detail} />
    {detail.tasks.length === 0
      ? <p className="empty-state muted">No tasks yet. Add the first step above; it also appears in Tasks and on Home.</p>
      : <>
        {section('Planned', planned, 'Nothing has a planned work date. Plan tasks from the Tasks workspace or Planner.')}
        {section('Backlog', unplanned, 'The backlog is clear.')}
        <section className="task-section" aria-label="Completed">
          <h2 className="section-label">Completed <span className="tab-count">{done.length}</span>
            {done.length > 0 && <Button className="project-link" aria-expanded={showDone} onClick={() => setShowDone(value => !value)}>
              {showDone ? 'Hide' : 'Show'}</Button>}
          </h2>
          {showDone && <ul className="task-list">{done.map(task => <ProjectTaskRow key={task.id} task={task} detail={detail} milestones={detail.milestones} />)}</ul>}
        </section>
      </>}
  </div>
}

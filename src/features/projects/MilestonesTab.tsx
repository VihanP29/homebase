import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { Menu } from '../home/Dialog'
import { useToday } from '../tasks/query'
import { projectClient } from './client'
import { limits, type Milestone, type ProjectDetail } from './contracts'
import { AddProjectTask, FormDialog, ProjectTaskRow } from './ProjectTasks'
import { useProjectWrite } from './query'
import { dueLabel } from './rules'

/** A milestone with its completion checkbox (shared by Overview and Milestones). */
export function MilestoneRow({ milestone, readOnly, menu = false }: { milestone: Milestone; readOnly: boolean; menu?: boolean }) {
  const today = useToday()
  const status = useProjectWrite(projectClient.setMilestoneStatus)
  const done = milestone.status === 'done'
  const total = milestone.openTasks + milestone.completedTasks
  const overdue = !done && milestone.dueDate !== null && milestone.dueDate < today
  return <li className={`milestone-row${done ? ' done' : ''}`}>
    <input type="checkbox" checked={done} disabled={readOnly || status.isPending || milestone.archivedAt !== null}
      aria-label={`${done ? 'Reopen' : 'Complete'} milestone ${milestone.title}`}
      onChange={() => status.mutate({ id: milestone.id, expectedRevision: milestone.revision, status: done ? 'open' : 'done' })} />
    <span className="milestone-title">{milestone.title}</span>
    <span className="task-meta">
      {total > 0 && <span className="chip">{milestone.completedTasks} / {total} tasks</span>}
      {milestone.dueDate && <span className={`chip${overdue ? ' overdue' : ''}`}>{dueLabel(milestone.dueDate, today)}</span>}
    </span>
    {menu && !readOnly && <MilestoneMenu milestone={milestone} />}
    {status.error && <span className="row-error" role="alert">Couldn’t update this milestone. It may have changed elsewhere; try again.</span>}
  </li>
}

function MilestoneMenu({ milestone }: { milestone: Milestone }) {
  const archive = useProjectWrite(projectClient.setMilestoneArchived, { tasks: true })
  const [editing, setEditing] = useState(false)
  const archived = milestone.archivedAt !== null
  return <>
    <Menu label={`Actions for milestone ${milestone.title}`}>{close => <>
      {!archived && <button type="button" onClick={() => { close(); setEditing(true) }}>Edit…</button>}
      <button type="button" onClick={() => {
        close()
        archive.mutate({ id: milestone.id, expectedRevision: milestone.revision, archived: !archived })
      }}>{archived ? 'Restore' : 'Archive'}</button>
    </>}</Menu>
    {archive.error && <span className="row-error" role="alert">Couldn’t change this milestone. Try again.</span>}
    {editing && <EditMilestone milestone={milestone} onClose={() => setEditing(false)} />}
  </>
}

function EditMilestone({ milestone, onClose }: { milestone: Milestone; onClose: () => void }) {
  const edit = useProjectWrite(projectClient.editMilestone)
  const [title, setTitle] = useState(milestone.title)
  const [notes, setNotes] = useState(milestone.notes)
  const [due, setDue] = useState(milestone.dueDate ?? '')
  return <FormDialog title="Edit milestone" onClose={onClose} disabled={!title.trim() || edit.isPending}
    onSubmit={() => edit.mutate({ id: milestone.id, expectedRevision: milestone.revision, title: title.trim(), notes, dueDate: due || null },
      { onSuccess: onClose })}>
    <label>Title<input value={title} maxLength={limits.milestoneTitle} required autoFocus onChange={event => setTitle(event.target.value)} /></label>
    <label>Due date<input type="date" value={due} onChange={event => setDue(event.target.value)} /></label>
    <label>Notes<textarea rows={4} value={notes} maxLength={limits.milestoneNotes} onChange={event => setNotes(event.target.value)} /></label>
    {edit.error && <ErrorNotice error={edit.error} />}
  </FormDialog>
}

export function MilestonesTab({ detail }: { detail: ProjectDetail }) {
  const readOnly = detail.summary.archivedAt !== null
  const create = useProjectWrite(projectClient.createMilestone)
  const [title, setTitle] = useState('')
  const [due, setDue] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const [showArchived, setShowArchived] = useState(false)
  const active = detail.milestones.filter(item => item.archivedAt === null)
  const archived = detail.milestones.filter(item => item.archivedAt !== null)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!title.trim()) return
    create.mutate({ id, projectId: detail.summary.id, title: title.trim(), dueDate: due || null },
      { onSuccess: () => { setTitle(''); setDue(''); setId(crypto.randomUUID()) } })
  }
  return <div className="project-milestones">
    {!readOnly && <form className="quick-add" onSubmit={submit} aria-label="Add a milestone">
      <input value={title} maxLength={limits.milestoneTitle} placeholder="Add a milestone" aria-label="Milestone title"
        onChange={event => setTitle(event.target.value)} />
      <input type="date" value={due} aria-label="Due date" onChange={event => setDue(event.target.value)} />
      <button type="submit" className="button primary" disabled={!title.trim() || create.isPending}>Add</button>
      {create.error && <ErrorNotice error={create.error} />}
    </form>}
    {active.length === 0
      ? <p className="empty-state muted">No milestones yet. Add checkpoints with due dates; they also appear in the calendar.</p>
      : <ul className="milestone-cards">{active.map(milestone => <li key={milestone.id} className="card milestone-card">
        <ul className="milestone-list"><MilestoneRow milestone={milestone} readOnly={readOnly} menu /></ul>
        {milestone.notes && <p className="small muted milestone-notes">{milestone.notes}</p>}
        <MilestoneTasks detail={detail} milestone={milestone} />
      </li>)}</ul>}
    {archived.length > 0 && <section className="task-section">
      <h2 className="section-label">Archived <span className="tab-count">{archived.length}</span>
        <Button className="project-link" aria-expanded={showArchived} onClick={() => setShowArchived(value => !value)}>{showArchived ? 'Hide' : 'Show'}</Button>
      </h2>
      {showArchived && <ul className="milestone-list">{archived.map(milestone =>
        <MilestoneRow key={milestone.id} milestone={milestone} readOnly={readOnly} menu />)}</ul>}
    </section>}
  </div>
}

function MilestoneTasks({ detail, milestone }: { detail: ProjectDetail; milestone: Milestone }) {
  const tasks = detail.tasks.filter(task => task.milestoneId === milestone.id)
  const [adding, setAdding] = useState(false)
  return <div className="milestone-tasks">
    {tasks.length > 0 && <ul className="task-list plain">{tasks.map(task =>
      <ProjectTaskRow key={task.id} task={task} detail={detail} milestones={detail.milestones} />)}</ul>}
    {detail.summary.archivedAt === null && milestone.status === 'open' && (adding
      ? <AddProjectTask detail={detail} milestoneId={milestone.id} compact />
      : <Button className="project-link" onClick={() => setAdding(true)}>+ Add task</Button>)}
  </div>
}

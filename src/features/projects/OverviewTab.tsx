import { useState, type FormEvent } from 'react'
import { ProjectTopics } from '../learning/wiring'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { projectClient } from './client'
import { limits, type CaptureKind, type ObjectiveKind, type ProjectDetail } from './contracts'
import { MilestoneRow } from './MilestonesTab'
import { AddProjectTask, ProjectTaskRow } from './ProjectTasks'
import { useProjectWrite } from './query'
import { activityLabel, progressLabel, statusLabels, type ProjectTab } from './rules'

/** The project at a glance: what it is for, what's next and what changed. */
export function OverviewTab({ detail, onShow }: { detail: ProjectDetail; onShow: (tab: ProjectTab) => void }) {
  const project = detail.summary
  const nextId = project.nextAction?.taskId
  const open = detail.tasks.filter(task => !task.completed)
  // The next action first, then the rest in task order.
  const upcoming = [...open.filter(task => task.id === nextId), ...open.filter(task => task.id !== nextId)].slice(0, 6)
  const milestones = detail.milestones.filter(item => item.archivedAt === null)
  return <div className="project-overview">
    <section className="card project-panel-card" aria-labelledby="overview-heading">
      <h2 id="overview-heading">Overview</h2>
      <span className="chip accent-chip">{project.archivedAt !== null ? 'Archived' : statusLabels[project.status]}</span>
      {project.description
        ? <p className="project-description-full">{project.description}</p>
        : <p className="muted small">No description yet. Use Edit project to say what this project is for.</p>}
      <div className="project-progress-block">
        <div className="project-progress-label">
          <span className="small muted">{project.progress.mode === 'manual' ? 'Progress (set manually)'
            : project.progress.mode === 'tasks' ? 'Task progress' : 'Milestone progress'}</span>
          <strong>{progressLabel(project)}</strong>
        </div>
        <span className="bar" role="progressbar" aria-label="Project progress" aria-valuemin={0} aria-valuemax={100}
          aria-valuenow={project.progress.percent}><span style={{ width: `${project.progress.percent}%` }} /></span>
      </div>
      <Objectives detail={detail} kind="objective" title="Objectives" empty="What should this project achieve?" />
      <Objectives detail={detail} kind="criterion" title="Success criteria" empty="How will you know it worked?" />
    </section>

    <section className="card project-panel-card" aria-labelledby="next-heading">
      <div className="card-heading">
        <h2 id="next-heading">Next actions</h2>
        <Button className="project-link" onClick={() => onShow('tasks')}>All tasks</Button>
      </div>
      {upcoming.length === 0
        ? <p className="muted small">No open tasks. Add the next step below.</p>
        : <ul className="task-list plain">{upcoming.map(task =>
          <ProjectTaskRow key={task.id} task={task} detail={detail} milestones={detail.milestones} next={task.id === nextId} />)}</ul>}
      <AddProjectTask detail={detail} compact />
    </section>

    <section className="card project-panel-card" aria-labelledby="milestones-heading">
      <div className="card-heading">
        <h2 id="milestones-heading">Milestones</h2>
        <Button className="project-link" onClick={() => onShow('milestones')}>Manage</Button>
      </div>
      {milestones.length === 0
        ? <p className="muted small">No milestones yet. Milestones mark meaningful checkpoints.</p>
        : <ul className="milestone-list">{milestones.map(item =>
          <MilestoneRow key={item.id} milestone={item} readOnly={project.archivedAt !== null} />)}</ul>}
    </section>

    <section className="card project-panel-card" aria-labelledby="capture-heading">
      <h2 id="capture-heading">Notes</h2>
      <ProjectCapture detail={detail} />
      {detail.notes.length > 0 && <ul className="project-notes">
        {detail.notes.slice(0, 5).map(note => <li key={note.id}>
          <a href={href('notes', note.id)}>{note.title}</a>
          {note.excerpt && note.excerpt !== note.title && <p className="small muted">{note.excerpt}</p>}
        </li>)}
      </ul>}
    </section>

    <ProjectTopics projectId={project.id} archived={project.archivedAt !== null} />

    <section className="card project-panel-card" aria-labelledby="activity-heading">
      <h2 id="activity-heading">Recent activity</h2>
      <ActivityList items={detail.activity.slice(0, 8)} />
    </section>
  </div>
}

export function ActivityList({ items, showProject = false }: { items: ProjectDetail['activity']; showProject?: boolean }) {
  if (items.length === 0) {
    return <p className="muted small">No recorded activity yet. Activity appears here while activity recording is on in <a href={href('settings')}>Settings</a>.</p>
  }
  return <ol className="activity-list">{items.map(item => <li key={item.id}>
    <span>{activityLabel(item)} <strong>{item.title}</strong>
      {showProject && item.entityType !== 'project' && <span className="muted"> · <a href={href('projects', item.projectId)}>{item.projectName}</a></span>}</span>
    <time className="small muted" dateTime={new Date(item.occurredAt).toISOString()}>
      {new Date(item.occurredAt).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })}
    </time>
  </li>)}</ol>
}

function Objectives({ detail, kind, title, empty }: { detail: ProjectDetail; kind: ObjectiveKind; title: string; empty: string }) {
  const items = detail.objectives.filter(item => item.kind === kind)
  const readOnly = detail.summary.archivedAt !== null
  const create = useProjectWrite(projectClient.createObjective)
  const edit = useProjectWrite(projectClient.editObjective)
  const remove = useProjectWrite(projectClient.deleteObjective)
  const [text, setText] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!text.trim()) return
    create.mutate({ id, projectId: detail.summary.id, kind, text: text.trim() },
      { onSuccess: () => { setText(''); setId(crypto.randomUUID()) } })
  }
  const error = create.error ?? edit.error ?? remove.error
  return <div className="objectives">
    <h3 className="section-label">{title}</h3>
    {items.length === 0 && <p className="muted small">{empty}</p>}
    <ul>{items.map(item => <li key={item.id} className={item.metAt ? 'done' : ''}>
      <label>
        <input type="checkbox" checked={item.metAt !== null} disabled={readOnly || edit.isPending}
          onChange={() => edit.mutate({ id: item.id, expectedRevision: item.revision, text: item.text, met: item.metAt === null })} />
        <span>{item.text}</span>
      </label>
      {!readOnly && <button type="button" className="button home-icon" aria-label={`Remove “${item.text}”`}
        onClick={() => remove.mutate({ id: item.id, expectedRevision: item.revision })}>×</button>}
    </li>)}</ul>
    {!readOnly && <form className="inline-add" onSubmit={submit}>
      <input value={text} maxLength={limits.objective} aria-label={`Add ${kind === 'objective' ? 'an objective' : 'a success criterion'}`}
        placeholder={kind === 'objective' ? 'Add an objective' : 'Add a success criterion'} onChange={event => setText(event.target.value)} />
      <button type="submit" className="button" disabled={!text.trim() || create.isPending}>Add</button>
    </form>}
    {error && <ErrorNotice error={error} />}
  </div>
}

/** Quick capture into the project: a canonical task or note linked to it. */
function ProjectCapture({ detail }: { detail: ProjectDetail }) {
  const capture = useProjectWrite(projectClient.capture, { tasks: true })
  const [text, setText] = useState('')
  const [kind, setKind] = useState<CaptureKind>('note')
  const [id, setId] = useState(() => crypto.randomUUID())
  if (detail.summary.archivedAt !== null) {
    return detail.notes.length === 0 ? <p className="muted small">No notes.</p> : null
  }
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!text.trim()) return
    capture.mutate({ id, projectId: detail.summary.id, kind, text },
      { onSuccess: () => { setText(''); setId(crypto.randomUUID()) } })
  }
  return <form className="project-capture" onSubmit={submit}>
    <textarea rows={3} value={text} aria-label="Capture into this project" placeholder="Jot a note or a task for this project"
      onChange={event => setText(event.target.value)}
      onKeyDown={event => { if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) submit(event) }} />
    <div className="form-actions">
      <div className="project-segmented" role="radiogroup" aria-label="Save as">
        {(['note', 'task'] as const).map(value => <label key={value}>
          <input type="radio" name={`capture-kind-${detail.summary.id}`} checked={kind === value} onChange={() => setKind(value)} />
          <span>{value === 'note' ? 'Note' : 'Task'}</span>
        </label>)}
      </div>
      <button type="submit" className="button primary" disabled={!text.trim() || capture.isPending}>Save</button>
      <span className="small muted">⌘↵ saves. Resources are linked from the Library.</span>
    </div>
    {capture.error && <ErrorNotice error={capture.error} />}
  </form>
}

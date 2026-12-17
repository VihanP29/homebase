import { useState } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { openExternal } from '../../lib/native'
import { Menu } from '../home/Dialog'
import { projectClient } from './client'
import {
  decisionStatuses, limits, phaseStatuses, type Decision, type DecisionStatus, type Phase, type PhaseStatus, type ProjectDetail,
} from './contracts'
import { MilestoneRow } from './MilestonesTab'
import { FormDialog } from './ProjectTasks'
import { useProjectWrite } from './query'
import { roadmap } from './rules'

const phaseLabels: Record<PhaseStatus, string> = { planned: 'Planned', active: 'In progress', done: 'Done' }
const decisionLabels: Record<DecisionStatus, string> = { proposed: 'Proposed', accepted: 'Accepted', superseded: 'Superseded' }

const range = (start: string | null, end: string | null) =>
  start && end ? `${start} – ${end}` : start ? `From ${start}` : end ? `Until ${end}` : 'Undated'

// ---- Roadmap ----

export function RoadmapTab({ detail }: { detail: ProjectDetail }) {
  const readOnly = detail.summary.archivedAt !== null
  const [editing, setEditing] = useState<Phase | 'new' | null>(null)
  const groups = roadmap(detail.phases, detail.milestones)
  return <div className="project-roadmap">
    <div className="card-heading">
      <p className="muted small">Phases in order. Milestones fall into the phase whose dates contain their due date.</p>
      {!readOnly && <Button className="primary" onClick={() => setEditing('new')}>+ Phase</Button>}
    </div>
    {detail.phases.length === 0 && <p className="empty-state muted">No phases yet. Break the project into stages, each with an optional date range.</p>}
    <ol className="roadmap">{groups.map(group => <li key={group.phase?.id ?? 'unscheduled'}
      className={`card roadmap-phase${group.phase ? ` phase-${group.phase.status}` : ' unscheduled'}`}>
      <div className="card-heading">
        <div>
          <h2>{group.phase?.title ?? 'Unscheduled milestones'}</h2>
          {group.phase && <p className="small muted">{phaseLabels[group.phase.status]} · {range(group.phase.startDate, group.phase.endDate)}</p>}
        </div>
        {group.phase && !readOnly && <PhaseMenu phase={group.phase} onEdit={() => setEditing(group.phase)} />}
      </div>
      {group.phase?.notes && <p className="small">{group.phase.notes}</p>}
      {group.milestones.length > 0
        ? <ul className="milestone-list">{group.milestones.map(item => <MilestoneRow key={item.id} milestone={item} readOnly={readOnly} />)}</ul>
        : group.phase && <p className="small muted">No milestones due in this phase.</p>}
    </li>)}</ol>
    {editing && <PhaseDialog projectId={detail.summary.id} phase={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />}
  </div>
}

function PhaseMenu({ phase, onEdit }: { phase: Phase; onEdit: () => void }) {
  const remove = useProjectWrite(projectClient.deletePhase)
  const [confirming, setConfirming] = useState(false)
  return <>
    <Menu label={`Actions for phase ${phase.title}`}>{close => <>
      <button type="button" onClick={() => { close(); onEdit() }}>Edit…</button>
      <button type="button" className="danger-text" onClick={() => { close(); setConfirming(true) }}>Delete phase…</button>
    </>}</Menu>
    {confirming && <FormDialog title={`Delete ${phase.title}?`} onClose={() => setConfirming(false)}
      onSubmit={() => remove.mutate({ id: phase.id, expectedRevision: phase.revision }, { onSuccess: () => setConfirming(false) })}>
      <p>The phase is removed from the roadmap. Its milestones stay and move to another phase or Unscheduled.</p>
      {remove.error && <ErrorNotice error={remove.error} />}
    </FormDialog>}
  </>
}

function PhaseDialog({ projectId, phase, onClose }: { projectId: string; phase: Phase | null; onClose: () => void }) {
  const create = useProjectWrite(projectClient.createPhase)
  const edit = useProjectWrite(projectClient.editPhase)
  const [id] = useState(() => crypto.randomUUID())
  const [title, setTitle] = useState(phase?.title ?? '')
  const [notes, setNotes] = useState(phase?.notes ?? '')
  const [start, setStart] = useState(phase?.startDate ?? '')
  const [end, setEnd] = useState(phase?.endDate ?? '')
  const [status, setStatus] = useState<PhaseStatus>(phase?.status ?? 'planned')
  const invalid = !title.trim() || (start !== '' && end !== '' && end < start)
  const error = create.error ?? edit.error
  const submit = () => {
    const fields = { title: title.trim(), notes, startDate: start || null, endDate: end || null, status }
    if (phase) edit.mutate({ id: phase.id, expectedRevision: phase.revision, ...fields }, { onSuccess: onClose })
    else create.mutate({ id, projectId, ...fields }, { onSuccess: onClose })
  }
  return <FormDialog title={phase ? 'Edit phase' : 'New phase'} onClose={onClose} onSubmit={submit}
    disabled={invalid || create.isPending || edit.isPending}>
    <label>Title<input value={title} maxLength={limits.phaseTitle} required autoFocus onChange={event => setTitle(event.target.value)} /></label>
    <div className="date-pair">
      <label>Starts<input type="date" value={start} onChange={event => setStart(event.target.value)} /></label>
      <label>Ends<input type="date" value={end} min={start || undefined} onChange={event => setEnd(event.target.value)} /></label>
    </div>
    {start !== '' && end !== '' && end < start && <p role="alert" className="small danger-text">The end date is before the start date.</p>}
    <label>Status<select value={status} onChange={event => setStatus(event.target.value as PhaseStatus)}>
      {phaseStatuses.map(value => <option key={value} value={value}>{phaseLabels[value]}</option>)}
    </select></label>
    <label>Notes<textarea rows={3} value={notes} maxLength={limits.phaseNotes} onChange={event => setNotes(event.target.value)} /></label>
    {error && <ErrorNotice error={error} />}
  </FormDialog>
}

// ---- Decisions ----

export function DecisionsTab({ detail }: { detail: ProjectDetail }) {
  const readOnly = detail.summary.archivedAt !== null
  const [editing, setEditing] = useState<Decision | 'new' | null>(null)
  return <div className="project-decisions">
    <div className="card-heading">
      <p className="muted small">Decision history, newest first. Mark a reversed decision superseded instead of deleting it.</p>
      {!readOnly && <Button className="primary" onClick={() => setEditing('new')}>+ Decision</Button>}
    </div>
    {detail.decisions.length === 0
      ? <p className="empty-state muted">No decisions recorded. Capture the why behind important choices so you don’t have to rediscover it.</p>
      : <ol className="decision-list">{detail.decisions.map(decision => <li key={decision.id}
        className={`card decision${decision.status === 'superseded' ? ' superseded' : ''}`}>
        <div className="card-heading">
          <div>
            <h2>{decision.title}</h2>
            <p className="small muted">{decisionLabels[decision.status]}{decision.decidedOn && ` · ${decision.decidedOn}`}</p>
          </div>
          {!readOnly && <Button onClick={() => setEditing(decision)} aria-label={`Edit decision ${decision.title}`}>Edit</Button>}
        </div>
        {decision.decision && <p className="decision-text">{decision.decision}</p>}
        {decision.context && <details><summary className="small">Context</summary><p className="small">{decision.context}</p></details>}
      </li>)}</ol>}
    {editing && <DecisionDialog projectId={detail.summary.id} decision={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />}
  </div>
}

function DecisionDialog({ projectId, decision, onClose }: { projectId: string; decision: Decision | null; onClose: () => void }) {
  const create = useProjectWrite(projectClient.createDecision)
  const edit = useProjectWrite(projectClient.editDecision)
  const [id] = useState(() => crypto.randomUUID())
  const [title, setTitle] = useState(decision?.title ?? '')
  const [body, setBody] = useState(decision?.decision ?? '')
  const [context, setContext] = useState(decision?.context ?? '')
  const [status, setStatus] = useState<DecisionStatus>(decision?.status ?? 'accepted')
  const [date, setDate] = useState(decision?.decidedOn ?? '')
  const error = create.error ?? edit.error
  const submit = () => {
    const fields = { title: title.trim(), decision: body, context, status, decidedOn: date || null }
    if (decision) edit.mutate({ id: decision.id, expectedRevision: decision.revision, ...fields }, { onSuccess: onClose })
    else create.mutate({ id, projectId, ...fields }, { onSuccess: onClose })
  }
  return <FormDialog title={decision ? 'Edit decision' : 'Record a decision'} onClose={onClose} onSubmit={submit}
    disabled={!title.trim() || create.isPending || edit.isPending}>
    <label>Title<input value={title} maxLength={limits.decisionTitle} required autoFocus onChange={event => setTitle(event.target.value)} /></label>
    <label>Decision<textarea rows={3} value={body} maxLength={limits.decisionText} onChange={event => setBody(event.target.value)} /></label>
    <label>Context <span className="small muted">(why, alternatives)</span>
      <textarea rows={3} value={context} maxLength={limits.decisionText} onChange={event => setContext(event.target.value)} /></label>
    <div className="date-pair">
      <label>Status<select value={status} onChange={event => setStatus(event.target.value as DecisionStatus)}>
        {decisionStatuses.map(value => <option key={value} value={value}>{decisionLabels[value]}</option>)}
      </select></label>
      <label>Decided on<input type="date" value={date} onChange={event => setDate(event.target.value)} /></label>
    </div>
    {error && <ErrorNotice error={error} />}
  </FormDialog>
}

// ---- Resources ----

/**
 * Linked library resources. Linking and unlinking belong to the Library's
 * resource picker (Agent J); until it is mounted here this list is read-only.
 */
export function ResourcesTab({ detail }: { detail: ProjectDetail }) {
  const [failed, setFailed] = useState(false)
  const open = (url: string) => { setFailed(false); openExternal(url).catch(() => setFailed(true)) }
  return <div className="project-resources">
    <p className="muted small">Resources stay in the Library, shared by every project that links them. <a href={href('library')}>Open Library</a></p>
    {detail.resources.length === 0
      ? <p className="empty-state muted">No linked resources yet. Link articles, videos and files to this project from the Library.</p>
      : <ul className="task-list">{detail.resources.map(resource => <li key={resource.id} className="task-row">
        <span aria-hidden="true">{resource.kind === 'link' ? '↗' : '▤'}</span>
        <a className="task-title" href={href('library', resource.id)}>{resource.title}</a>
        {resource.url && <span className="task-meta">
          <span className="chip">{hostOf(resource.url)}</span>
          <Button onClick={() => open(resource.url!)} aria-label={`Open ${resource.title} in the browser`}>Open</Button>
        </span>}
      </li>)}</ul>}
    {failed && <p role="alert" className="small danger-text">That link couldn’t be opened.</p>}
  </div>
}

export function hostOf(url: string): string {
  try { return new URL(url).host } catch { return url }
}


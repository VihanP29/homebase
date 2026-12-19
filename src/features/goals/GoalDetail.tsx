// Owner: Agent R (M5). Goal inspector at `#goals/<goalId>`: edit every field,
// quick progress, state (active, paused, reached, set aside), archive and
// restore, and links to projects, tasks, milestones and habits. A goal is an
// intention, not a deadline: no overdue state and no failure wording.
import { useState, type FormEvent, type KeyboardEvent } from 'react'
import { Button } from '../../components/ui'
import { useProject, useProjects } from '../projects/query'
import { useTasks } from '../tasks/query'
import { linkTypes, type Goal, type GoalState, type Habit, type LinkType } from './contracts'
import { goalDraftOf, goalFields, GoalFieldsEditor, type GoalDraft } from './forms'
import { categoryGlyphs, formatInstant, goalsMessage, goalSubtitle, linkTypeLabels, stateLabels } from './logic'
import { linkHref, ProgressBar } from './parts'
import { useArchiveGoal, useEditGoal, useGoalLink, useGoalProgress, useGoalState } from './query'

const same = (a: GoalDraft, b: GoalDraft) => (Object.keys(a) as (keyof GoalDraft)[]).every(key => a[key] === b[key])

export function GoalDetail({ goal, habits, onClose }: { goal: Goal; habits: Habit[]; onClose: () => void }) {
  const [draft, setDraft] = useState(() => goalDraftOf(goal))
  const [base, setBase] = useState(() => goalDraftOf(goal))
  const edit = useEditGoal()
  const state = useGoalState()
  const progress = useGoalProgress()
  const archive = useArchiveGoal()
  const link = useGoalLink()
  const archived = goal.archivedAt !== null
  const dirty = !same(draft, base)
  // Another window saved while this draft was untouched: show the new values.
  const saved = goalDraftOf(goal)
  if (!dirty && !same(saved, base)) { setBase(saved); setDraft(saved) }

  const save = (event: FormEvent) => {
    event.preventDefault()
    if (!dirty || edit.isPending) return
    edit.mutate({ id: goal.id, expectedRevision: goal.revision, ...goalFields(draft, goal.areaId) },
      { onSuccess: next => { const fresh = goalDraftOf(next); setBase(fresh); setDraft(fresh) } })
  }
  const setState = (next: GoalState) => state.mutate({ id: goal.id, expectedRevision: goal.revision, state: next })
  const failure = edit.error ?? state.error ?? progress.error ?? archive.error ?? link.error
  const keyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape' && !dirty) { event.stopPropagation(); onClose() }
  }

  return <aside className="card inspector goal-detail" aria-labelledby="goal-detail-title" onKeyDown={keyDown}>
    <div className="goals-detail-head">
      <h2 id="goal-detail-title"><span className="goal-glyph" aria-hidden="true">{categoryGlyphs[goal.category]}</span> {goal.title}</h2>
      <Button aria-label="Close goal" onClick={onClose}>✕</Button>
    </div>
    <p className="muted small">{goalSubtitle(goal)} · Started {formatInstant(goal.createdAt)}
      {goal.achievedAt !== null && <> · Reached {formatInstant(goal.achievedAt)}</>}</p>
    <ProgressBar goal={goal} />
    {archived && <p className="notice" role="status">Archived. Restore it to change it; nothing was lost.</p>}

    {!archived && <QuickProgress goal={goal} pending={progress.isPending}
      onSet={value => progress.mutate({ id: goal.id, expectedRevision: goal.revision, value })} />}

    <div className="form-actions" role="group" aria-label="Goal state">
      {!archived && goal.state !== 'achieved' && <Button className="primary" disabled={state.isPending}
        onClick={() => setState('achieved')}>Mark reached</Button>}
      {!archived && goal.state === 'active' && <Button disabled={state.isPending} onClick={() => setState('paused')}>Pause</Button>}
      {!archived && goal.state === 'active' && <Button disabled={state.isPending} onClick={() => setState('dropped')}>Set aside</Button>}
      {!archived && goal.state !== 'active' && <Button disabled={state.isPending} onClick={() => setState('active')}>
        {goal.state === 'paused' ? 'Resume' : 'Make active again'}</Button>}
      <Button disabled={archive.isPending}
        onClick={() => archive.mutate({ id: goal.id, expectedRevision: goal.revision, archived: !archived })}>
        {archived ? 'Restore' : 'Archive'}</Button>
    </div>
    {goal.state !== 'active' && <p className="muted small">{stateLabels[goal.state]}. Links and history stay as they are.</p>}
    {failure && <p className="notice" role="alert">{goalsMessage(failure)}</p>}

    <section aria-labelledby="goal-links-title" className="goal-links">
      <h3 id="goal-links-title">Linked</h3>
      {goal.links.length === 0
        ? <p className="muted small">Nothing linked yet. Link the projects, tasks, milestones and habits that move this goal.</p>
        : <ul>{goal.links.map(entry => <li key={`${entry.targetType}-${entry.id}`}>
          <span className="goals-chip">{linkTypeLabels[entry.targetType]}</span>
          <a href={linkHref(entry.targetType, entry.id)}>{entry.title}</a>
          {entry.done && <span className="muted small"> · done</span>}
          {entry.archived && <span className="muted small"> · archived</span>}
          <Button className="ghost" aria-label={`Unlink ${entry.title}`} disabled={link.isPending}
            onClick={() => link.mutate({ goalId: goal.id, targetType: entry.targetType, targetId: entry.id, linked: false })}>✕</Button>
        </li>)}</ul>}
      {!archived && <LinkPicker goal={goal} habits={habits}
        onLink={(targetType, targetId) => link.mutate({ goalId: goal.id, targetType, targetId, linked: true })} />}
    </section>

    <form className="goals-form" aria-label="Edit goal" onSubmit={save}>
      <fieldset disabled={archived}>
        <GoalFieldsEditor draft={draft} onChange={setDraft} idPrefix={`goal-${goal.id}`} />
      </fieldset>
      {!archived && <div className="form-actions">
        <Button type="submit" className="primary" disabled={!dirty || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
        {dirty && <Button onClick={() => setDraft(base)}>Discard changes</Button>}
      </div>}
    </form>
  </aside>
}

/** A slider (manual) or a number (target value) that saves on release. */
function QuickProgress({ goal, pending, onSet }: { goal: Goal; pending: boolean; onSet: (value: number) => void }) {
  const current = goal.progressMode === 'manual' ? goal.manualProgress ?? 0 : goal.currentValue ?? 0
  const [value, setValue] = useState(current)
  const [seen, setSeen] = useState(current)
  if (seen !== current) { setSeen(current); setValue(current) }
  if (goal.progressMode === 'manual') return <label className="goals-quick">Progress {value}%
    <input type="range" min={0} max={100} step={5} value={value} disabled={pending}
      onChange={event => setValue(Number(event.target.value))}
      onPointerUp={() => value !== current && onSet(value)} onKeyUp={() => value !== current && onSet(value)} />
  </label>
  if (goal.progressMode === 'target') return <form className="goals-quick" aria-label="Update progress"
    onSubmit={event => { event.preventDefault(); if (value !== current) onSet(value) }}>
    <label>Now at <input type="number" min={0} value={value} onChange={event => setValue(Math.round(Number(event.target.value)) || 0)} />
      {goal.unit && <span className="muted"> {goal.unit}</span>} of {goal.targetValue}</label>
    <Button type="submit" disabled={pending || value === current}>Update</Button>
  </form>
  return null
}

function LinkPicker({ goal, habits, onLink }: { goal: Goal; habits: Habit[]; onLink: (type: LinkType, id: string) => void }) {
  const [type, setType] = useState<LinkType>('task')
  const [target, setTarget] = useState('')
  const [projectId, setProjectId] = useState('')
  const tasks = useTasks()
  const projects = useProjects()
  const project = useProject(type === 'milestone' ? projectId : '')
  const linked = new Set(goal.links.filter(entry => entry.targetType === type).map(entry => entry.id))
  const options: { id: string; title: string }[] = (() => {
    switch (type) {
      case 'task': return (tasks.data?.tasks ?? []).filter(task => task.status === 'open')
        .map(task => ({ id: task.id, title: task.title }))
      case 'project': return (projects.data?.projects ?? []).filter(entry => entry.archivedAt === null)
        .map(entry => ({ id: entry.id, title: entry.name }))
      case 'milestone': return (project.data?.milestones ?? []).filter(entry => entry.archivedAt === null)
        .map(entry => ({ id: entry.id, title: entry.title }))
      case 'habit': return habits.filter(habit => habit.archivedAt === null).map(habit => ({ id: habit.id, title: habit.name }))
    }
  })().filter(option => !linked.has(option.id))
  const loading = (type === 'task' && !tasks.data) || ((type === 'project' || type === 'milestone') && !projects.data)
  return <form className="goals-link-picker" aria-label="Link to this goal"
    onSubmit={event => { event.preventDefault(); if (target) { onLink(type, target); setTarget('') } }}>
    <select aria-label="Link type" value={type} onChange={event => { setType(event.target.value as LinkType); setTarget('') }}>
      {linkTypes.map(entry => <option key={entry} value={entry}>{linkTypeLabels[entry]}</option>)}
    </select>
    {type === 'milestone' && <select aria-label="Project" value={projectId} onChange={event => { setProjectId(event.target.value); setTarget('') }}>
      <option value="">Choose a project…</option>
      {(projects.data?.projects ?? []).filter(entry => entry.archivedAt === null)
        .map(entry => <option key={entry.id} value={entry.id}>{entry.name}</option>)}
    </select>}
    <select aria-label={`${linkTypeLabels[type]} to link`} value={target} onChange={event => setTarget(event.target.value)}
      disabled={loading || (type === 'milestone' && projectId === '')}>
      <option value="">{loading ? 'Loading…' : options.length === 0 ? 'Nothing left to link' : `Choose a ${linkTypeLabels[type].toLowerCase()}…`}</option>
      {options.map(option => <option key={option.id} value={option.id}>{option.title}</option>)}
    </select>
    <Button type="submit" disabled={target === ''}>Link</Button>
  </form>
}

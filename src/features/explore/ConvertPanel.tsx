// Owner: Agent L (M4). Intentional conversion of an Explore item into a task
// or a project: choose, review, then confirm. The item stays in Explore and
// the link is recorded. The new task gets no due date.
import { useState } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { useTasks } from '../tasks/query'
import type { ConversionResult, ConvertTarget, ExploreItem } from './contracts'
import { exploreMessage } from './logic'
import { useConvertExplore } from './query'

type Choice = 'task' | 'project'
type ProjectStatus = 'active' | 'planned' | 'someday'
const statusLabels: Record<ProjectStatus, string> = { active: 'Active', planned: 'Planned', someday: 'Someday' }

/** The ids of one attempt; kept until success so a retry never duplicates. */
type Attempt = { operationId: string; taskId: string; projectId: string; boardId: string }
const freshAttempt = (): Attempt => ({
  operationId: crypto.randomUUID(), taskId: crypto.randomUUID(), projectId: crypto.randomUUID(), boardId: crypto.randomUUID(),
})

export function conversionLink(result: { targetType: 'task' | 'project'; taskId: string | null; projectId: string | null }) {
  if (result.targetType === 'task') return result.taskId ? href('tasks', result.taskId) : null
  return result.projectId ? href('projects', result.projectId) : null
}

export function ConvertPanel({ item }: { item: ExploreItem }) {
  const convert = useConvertExplore()
  const tasks = useTasks()
  const [choice, setChoice] = useState<Choice | null>(null)
  const [listId, setListId] = useState('')
  const [status, setStatus] = useState<ProjectStatus>('planned')
  const [attempt, setAttempt] = useState(freshAttempt)
  const [done, setDone] = useState<ConversionResult>()
  const archived = item.archivedAt !== null
  const lists = tasks.data?.lists ?? []

  const start = (next: Choice) => { setChoice(next); setDone(undefined); convert.reset() }
  const confirm = () => {
    if (!choice || convert.isPending) return
    const target: ConvertTarget = choice === 'task'
      ? { type: 'task', taskId: attempt.taskId, ...(listId ? { listId } : {}) }
      : { type: 'project', projectId: attempt.projectId, boardId: attempt.boardId, status }
    convert.mutate({ id: item.id, operationId: attempt.operationId, confirmed: true, target }, {
      onSuccess: result => { setDone(result); setChoice(null); setAttempt(freshAttempt()) },
    })
  }

  return <section className="explore-convert" aria-labelledby={`convert-${item.id}`}>
    <h3 id={`convert-${item.id}`} className="explore-field-label">Pursue it</h3>
    {archived
      ? <p className="muted small">Restore this item to turn it into a task or project.</p>
      : choice === null && <div className="form-actions">
        <Button onClick={() => start('task')}>Make a task…</Button>
        <Button onClick={() => start('project')}>Make a project…</Button>
      </div>}
    {choice && !archived && <div className="explore-confirm" role="group" aria-label={`Confirm new ${choice}`}>
      {choice === 'task'
        ? <>
          <p className="small">Creates the task “{item.title}” with this item’s notes and link. It has no due date; plan it when you like.</p>
          <label className="explore-field">
            <span className="explore-field-label">List</span>
            <select value={listId} onChange={event => setListId(event.target.value)} disabled={!tasks.data}>
              <option value="">Default list</option>
              {lists.map(list => <option key={list.id} value={list.id}>{list.areaName} · {list.name}</option>)}
            </select>
          </label>
        </>
        : <>
          <p className="small">Creates the project “{item.title}” with its own board, using this item’s description and link.</p>
          <label className="explore-field">
            <span className="explore-field-label">Project status</span>
            <select value={status} onChange={event => setStatus(event.target.value as ProjectStatus)}>
              {(Object.keys(statusLabels) as ProjectStatus[]).map(entry => <option key={entry} value={entry}>{statusLabels[entry]}</option>)}
            </select>
          </label>
        </>}
      <p className="muted small">The Explore item stays here and keeps a link to the new {choice}.</p>
      <div className="form-actions">
        <Button className="primary" disabled={convert.isPending} onClick={confirm}>
          {convert.isPending ? 'Creating…' : choice === 'task' ? 'Create task' : 'Create project'}</Button>
        <Button disabled={convert.isPending} onClick={() => setChoice(null)}>Cancel</Button>
      </div>
    </div>}
    {convert.error && <p className="field-error" role="alert">{exploreMessage(convert.error)}</p>}
    {done && <p className="muted small" role="status">
      Created the {done.conversion.targetType}.{' '}
      {conversionLink(done.conversion) && <a href={conversionLink(done.conversion)!}>Open it</a>}
    </p>}
    {item.conversions.length > 0 && <ul className="explore-conversions" aria-label="Conversions">
      {item.conversions.map(entry => {
        const link = conversionLink(entry)
        const label = entry.targetType === 'task' ? 'Task' : 'Project'
        return <li key={entry.id} className="small">
          {link ? <a href={link}>{label}</a> : <span className="muted">{label} (deleted)</span>}
          <span className="muted"> · {new Date(entry.convertedAt).toLocaleDateString(undefined, { dateStyle: 'medium' })}</span>
        </li>
      })}
    </ul>}
  </section>
}

import { ErrorNotice } from '../../components/ui'
import type { TaskOverview } from '../../lib/contracts'
import { formatInstant } from '../../lib/time'
import type { TimeBlock } from '../schedule/contracts'
import { useTaskStatus } from '../tasks/query'
import type { AreaTime } from './contracts'
import { formatMinutes } from './geometry'
import { useBlockMutations } from './query'

/** Checklist of the day's blocks and priorities, sharing the block and task records. */
export function TodaysPlan({ blocks, priorities, tasks, limit }: {
  blocks: TimeBlock[]; priorities: string[]; tasks: TaskOverview | undefined; limit?: number
}) {
  const { edit } = useBlockMutations()
  const status = useTaskStatus()
  const items = blocks.filter(block => block.status !== 'skipped')
  const done = items.filter(block => block.status === 'done').length
  const byId = new Map(tasks?.tasks.map(task => [task.id, task]))
  const priorityTasks = priorities.flatMap(id => byId.get(id) ?? [])
  const toggle = (block: TimeBlock) => {
    const next = block.status === 'done' ? 'planned' : 'done'
    edit.mutate({ id: block.id, expectedRevision: block.revision, title: block.title, areaId: block.areaId, kind: block.kind, notes: block.notes, status: next })
    const task = block.taskId ? byId.get(block.taskId) : undefined
    // Checking a task block completes its task; unchecking reopens it.
    if (task && (next === 'done') === (task.status === 'open')) {
      status.mutate({ id: task.id, status: next === 'done' ? 'completed' : 'open', operationId: crypto.randomUUID() })
    }
  }
  const shown = limit ? items.slice(0, limit) : items
  const ratio = items.length === 0 ? 0 : done / items.length
  return <div className="pl-plan">
    <div className="pl-card-head">
      <span className="muted small">{items.length === 0 ? 'No blocks yet' : `${done} of ${items.length} done`}</span>
      <span className="chip" aria-hidden="true">{done} / {items.length}</span>
    </div>
    <div className="pl-progress" role="progressbar" aria-label="Plan progress" aria-valuemin={0} aria-valuemax={items.length} aria-valuenow={done}>
      <span style={{ width: `${ratio * 100}%` }} />
    </div>
    {priorityTasks.length > 0 && <>
      <h3 className="section-label">Priorities</h3>
      <ul className="pl-checklist">
        {priorityTasks.map(task => <li key={task.id} className={task.status === 'completed' ? 'done' : ''}>
          <label><input type="checkbox" checked={task.status === 'completed'}
            onChange={() => status.mutate({ id: task.id, status: task.status === 'open' ? 'completed' : 'open', operationId: crypto.randomUUID() })} />
            <span>★ {task.title}</span></label>
        </li>)}
      </ul>
    </>}
    {items.length === 0
      ? <p className="muted pl-empty">Drag tasks into the timeline or add a block to build the day.</p>
      : <ul className="pl-checklist" aria-label="Planned blocks">
        {shown.map(block => <li key={block.id} className={block.status === 'done' ? 'done' : ''}>
          <label><input type="checkbox" checked={block.status === 'done'} onChange={() => toggle(block)} />
            <span>{block.title}</span><span className="muted small">{formatInstant(block.startMs)}</span></label>
        </li>)}
      </ul>}
    {limit && items.length > limit && <a className="muted small" href="#planner">{items.length - limit} more in Planner</a>}
    {(edit.error ?? status.error) && <ErrorNotice error={(edit.error ?? status.error)!} />}
  </div>
}

/** Donut of planned time by area with actual time in the legend. */
export function Breakdown({ items }: { items: AreaTime[] }) {
  const total = items.reduce((sum, item) => sum + item.plannedMinutes, 0)
  const radius = 46
  const circumference = 2 * Math.PI * radius
  let offset = 0
  const summary = items.map(item => `${item.name} ${formatMinutes(item.plannedMinutes)} planned, ${formatMinutes(item.actualMinutes)} actual`).join('; ')
  if (items.length === 0) return <p className="muted pl-empty">Time by area appears once the day has blocks or focus sessions.</p>
  return <div className="pl-breakdown">
    <figure aria-label={`${formatMinutes(total)} planned. ${summary}`}>
      <svg viewBox="0 0 112 112" width="112" height="112" aria-hidden="true">
        <circle cx="56" cy="56" r={radius} className="w-ring-track" />
        {total > 0 && items.map(item => {
          const length = (item.plannedMinutes / total) * circumference
          const arc = <circle key={item.areaId ?? 'none'} cx="56" cy="56" r={radius} className="pl-arc" data-color={item.color ?? ''}
            strokeDasharray={`${length} ${circumference - length}`} strokeDashoffset={-offset} transform="rotate(-90 56 56)" />
          offset += length
          return arc
        })}
      </svg>
      <figcaption aria-hidden="true"><strong>{formatMinutes(total)}</strong></figcaption>
    </figure>
    <ul className="pl-legend">
      {items.map(item => <li key={item.areaId ?? 'none'} data-color={item.color ?? ''}>
        <span className="pl-swatch" aria-hidden="true" />
        <span>{item.name}</span>
        <span className="muted small" title="Planned / actual">{formatMinutes(item.plannedMinutes)} · {formatMinutes(item.actualMinutes)}</span>
      </li>)}
    </ul>
  </div>
}

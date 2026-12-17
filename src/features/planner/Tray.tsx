import type { KeyboardEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { formatDay } from '../../lib/time'
import { useTaskStatus } from '../tasks/query'
import { QuickAdd } from '../tasks/TaskRow'
import type { AreaGroup, TrayTask } from './contracts'
import { formatMinutes } from './geometry'
import { TASK_MIME } from './Timeline'

function reasonChip(task: TrayTask) {
  if (task.reason === 'overdue') return <span className="chip overdue">Overdue {task.dueDate && formatDay(task.dueDate)}</span>
  if (task.reason === 'carried') return <span className="chip">From {task.plannedDate && formatDay(task.plannedDate)}</span>
  if (task.reason === 'due_soon') return <span className="chip">Due {task.dueDate && formatDay(task.dueDate)}</span>
  return task.dueDate ? <span className="chip">Due {formatDay(task.dueDate)}</span> : null
}

/** Unscheduled work for the day, grouped by area. Drag a task onto the timeline, or press S. */
export function Tray({ date, groups, selectedId, priorities, onSelect, onSchedule, onTogglePriority, scheduling }: {
  date: string; groups: AreaGroup[]; selectedId: string | null; priorities: string[]
  onSelect: (id: string | null) => void; onSchedule: (task: TrayTask) => void; onTogglePriority: (taskId: string) => void
  scheduling: boolean
}) {
  const status = useTaskStatus()
  const count = groups.reduce((sum, group) => sum + group.tasks.length, 0)
  const key = (event: KeyboardEvent, task: TrayTask) => {
    if (event.key === 's' || event.key === 'S') {
      event.preventDefault()
      onSchedule(task)
    }
  }
  return <section className="pl-tray card" aria-labelledby="pl-tray-title">
    <div className="pl-card-head">
      <h2 id="pl-tray-title">Unscheduled Tasks</h2>
      <span className="chip" aria-label={`${count} unscheduled tasks`}>{count}</span>
    </div>
    <QuickAdd defaults={{ plannedDate: date }} label="Add a task" compact />
    <p className="muted small" id="pl-tray-help">Drag a task onto the timeline, or select it and press S to schedule it at the next free time.</p>
    {status.error && <ErrorNotice error={status.error} />}
    {count === 0 && <p className="muted pl-empty">Nothing waiting. Tasks planned for this day, carried over or due soon appear here.</p>}
    {groups.map(group => <details key={group.areaId} open className="pl-group" data-color={group.color ?? ''}>
      <summary><span className="pl-group-name">{group.name}</span><span className="chip">{group.tasks.length}</span></summary>
      <ul className="pl-tray-list">
        {group.tasks.map(task => {
          const starred = priorities.includes(task.id)
          return <li key={task.id} className={selectedId === task.id ? 'selected' : ''}>
            <input type="checkbox" aria-label={`Complete ${task.title}`} checked={false}
              onChange={() => status.mutate({ id: task.id, status: 'completed', operationId: crypto.randomUUID() })} />
            <button type="button" className="pl-tray-task" draggable aria-pressed={selectedId === task.id}
              aria-describedby="pl-tray-help" aria-keyshortcuts="S"
              onClick={() => onSelect(selectedId === task.id ? null : task.id)}
              onKeyDown={event => key(event, task)}
              onDragStart={event => {
                event.dataTransfer.setData(TASK_MIME, task.id)
                event.dataTransfer.setData('text/plain', task.title)
                event.dataTransfer.effectAllowed = 'copy'
              }}>
              <span>{task.title}</span>
              <span className="task-meta">
                {reasonChip(task)}
                {task.estimateMinutes !== null && <span className="chip">{formatMinutes(task.estimateMinutes)}</span>}
              </span>
            </button>
            <Button className="ghost icon" aria-pressed={starred} aria-label={starred ? `Remove ${task.title} from priorities` : `Make ${task.title} a priority`}
              onClick={() => onTogglePriority(task.id)}>{starred ? '★' : '☆'}</Button>
            <Button className="ghost icon" aria-label={`Schedule ${task.title} at the next free time`} disabled={scheduling}
              onClick={() => onSchedule(task)}>⏱</Button>
          </li>
        })}
      </ul>
    </details>)}
  </section>
}

import { useState, type FormEvent, type ReactNode } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { Area, CommandError, Task } from '../../lib/contracts'
import { formatInstant, formatWallTime, systemZone, today as todayOf } from '../../lib/time'
import { ConfirmDialog } from '../home/Dialog'
import type { TimeBlock } from '../schedule/contracts'
import { useTaskStatus } from '../tasks/query'
import type { Occurrence } from './contracts'
import { ScopeDialog } from './EventDialog'
import { formatLongDay, lengthOf, recurrenceSummary } from './grid'
import { useCalendarEvent, useDeleteEvent } from './query'

export type Selection =
  | { kind: 'event'; occurrence: Occurrence }
  | { kind: 'block'; block: TimeBlock }
  | { kind: 'task'; task: Task; reason: 'deadline' | 'planned' }

export const selectionKey = (selection: Selection | null) => !selection ? null
  : selection.kind === 'event' ? `event:${selection.occurrence.eventId}/${selection.occurrence.occurrenceDate}`
    : selection.kind === 'block' ? `block:${selection.block.id}` : `task:${selection.task.id}`

function timeText(occurrence: Occurrence): string {
  if (occurrence.allDay) {
    const days = lengthOf(occurrence)
    return days === 1 ? 'All day' : `All day · ${days} days`
  }
  return `${formatInstant(occurrence.startMs!)} – ${formatInstant(occurrence.endMs!)}`
}

function AreaChip({ area }: { area: Area | undefined }) {
  return area ? <span className="calendar-chip" data-color={area.color ?? undefined}>{area.name}</span> : null
}

function RelatedTask({ task }: { task: Task | undefined }) {
  const status = useTaskStatus()
  if (!task) return null
  return <section aria-label="Related task">
    <h3 className="section-label">Related task</h3>
    <div className="calendar-related">
      <input type="checkbox" aria-label={`Complete ${task.title}`} checked={task.status === 'completed'} onChange={() => status.toggle(task)} />
      <a href={href('tasks', task.id)}>{task.title}</a>
      {task.dueDate && <span className="chip">Due {task.dueDate}</span>}
    </div>
    {status.error && <ErrorNotice error={status.error} />}
  </section>
}

/** Keyboard alternative to dragging a task onto the grid: date, time and length. */
export function ScheduleForm({ task, defaultDate, onSchedule, pending }: {
  task: Task; defaultDate: string; pending: boolean
  onSchedule: (date: string, minutes: number, duration: number) => void
}) {
  const [date, setDate] = useState(defaultDate)
  const [time, setTime] = useState('09:00')
  const [duration, setDuration] = useState(task.estimateMinutes ?? 60)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!date || !time || !(duration >= 5 && duration <= 1440)) return
    onSchedule(date, Number(time.slice(0, 2)) * 60 + Number(time.slice(3, 5)), duration)
  }
  return <form className="calendar-form compact" onSubmit={submit} aria-label={`Schedule ${task.title}`}>
    <div className="calendar-form-row">
      <label>Date<input type="date" value={date} required onChange={event => setDate(event.target.value)} /></label>
      <label>Start<input type="time" step={900} value={time} required onChange={event => setTime(event.target.value)} /></label>
      <label>Minutes<input type="number" min={5} max={1440} step={5} value={duration} onChange={event => setDuration(Number(event.target.value))} /></label>
    </div>
    <Button type="submit" className="primary" disabled={pending}>{pending ? 'Scheduling…' : 'Schedule time block'}</Button>
    <p className="muted small">Scheduling sets the planned date. The deadline stays as it is.</p>
  </form>
}

export function EventPanel({ selection, areas, tasks, onClose, onEdit, onDuplicate, onDeleted, onScheduleTask, onDeleteBlock, scheduling, schedulingError }: {
  selection: Selection
  areas: Area[]
  tasks: Task[]
  onClose: () => void
  onEdit: (occurrence: Occurrence) => void
  onDuplicate: (occurrence: Occurrence) => void
  onDeleted: () => void
  onScheduleTask: (task: Task, date: string, minutes: number, duration: number) => void
  onDeleteBlock: (block: TimeBlock) => void
  scheduling: boolean
  schedulingError: CommandError | null
}) {
  const areaOf = (id: string | null) => areas.find(area => area.id === id)
  const taskOf = (id: string | null) => tasks.find(task => task.id === id)
  const close = <Button className="icon" aria-label="Close details" onClick={onClose}>×</Button>
  if (selection.kind === 'block') {
    const { block } = selection
    const area = areaOf(block.areaId)
    return <aside className="calendar-panel card" aria-label="Time block details">
      <header className="calendar-panel-header"><span className="calendar-mark block" data-color={area?.color ?? undefined} aria-hidden="true" />
        <h2>{block.title}</h2>{close}</header>
      <dl className="calendar-facts">
        <dt>Date</dt><dd>{formatLongDay(block.localDate)}</dd>
        <dt>Time</dt><dd>{formatInstant(block.startMs)} – {formatInstant(block.endMs)} · {block.durationMinutes} min</dd>
        <dt>Kind</dt><dd>Time block · {block.kind}{block.status !== 'planned' ? ` · ${block.status}` : ''}</dd>
      </dl>
      <AreaChip area={area} />
      {block.notes && <p className="calendar-notes">{block.notes}</p>}
      <RelatedTask task={taskOf(block.taskId)} />
      <p className="muted small">Drag the block in Day or Week, or use Alt+arrow keys, to move it. Edit details in the Planner.</p>
      <footer className="calendar-panel-actions">
        <a className="button" href={href('planner', block.localDate)}>Open in Planner</a>
        <Button className="danger" onClick={() => onDeleteBlock(block)}>Remove block</Button>
      </footer>
    </aside>
  }
  if (selection.kind === 'task') {
    const { task } = selection
    return <aside className="calendar-panel card" aria-label="Task details">
      <header className="calendar-panel-header"><span className="calendar-mark task" aria-hidden="true">◇</span><h2>{task.title}</h2>{close}</header>
      <dl className="calendar-facts">
        {task.dueDate && <><dt>Due</dt><dd>{formatLongDay(task.dueDate)}</dd></>}
        {task.plannedDate && <><dt>Planned</dt><dd>{formatLongDay(task.plannedDate)}</dd></>}
        {task.estimateMinutes && <><dt>Estimate</dt><dd>{task.estimateMinutes} min</dd></>}
      </dl>
      <ScheduleForm key={task.id} task={task} defaultDate={task.plannedDate ?? task.dueDate ?? todayOf()} pending={scheduling} onSchedule={(date, minutes, duration) => onScheduleTask(task, date, minutes, duration)} />
      {schedulingError && <ErrorNotice error={schedulingError} />}
      <footer className="calendar-panel-actions"><a className="button" href={href('tasks', task.id)}>Open in Tasks</a></footer>
    </aside>
  }
  return <OccurrencePanel occurrence={selection.occurrence} area={areaOf(selection.occurrence.areaId)} task={taskOf(selection.occurrence.taskId)}
    close={close} onEdit={onEdit} onDuplicate={onDuplicate} onDeleted={onDeleted} />
}

function OccurrencePanel({ occurrence, area, task, close, onEdit, onDuplicate, onDeleted }: {
  occurrence: Occurrence; area: Area | undefined; task: Task | undefined; close: ReactNode
  onEdit: (occurrence: Occurrence) => void; onDuplicate: (occurrence: Occurrence) => void; onDeleted: () => void
}) {
  const series = useCalendarEvent(occurrence.eventId)
  const remove = useDeleteEvent()
  const [confirm, setConfirm] = useState<'single' | 'scope' | null>(null)
  const zoneNote = !occurrence.allDay && occurrence.timeZone !== systemZone()
    ? `${formatWallTime(occurrence.startTime!)} in ${occurrence.timeZone}` : null
  const doDelete = (scope: 'series' | 'occurrence' | 'following') => {
    setConfirm(null)
    remove.mutate({
      id: occurrence.eventId, expectedRevision: occurrence.revision, scope,
      occurrenceDate: occurrence.recurring ? occurrence.occurrenceDate : null,
    }, { onSuccess: onDeleted })
  }
  const rule = series.data?.recurrence ?? null
  return <aside className="calendar-panel card" aria-label="Event details">
    <header className="calendar-panel-header">
      <span className="calendar-mark" data-color={area?.color ?? undefined} aria-hidden="true" />
      <h2>{occurrence.title}</h2>{close}
    </header>
    <dl className="calendar-facts">
      <dt>Date</dt><dd>{formatLongDay(occurrence.startDate)}</dd>
      <dt>Time</dt><dd>{timeText(occurrence)}{zoneNote && <span className="muted small"> ({zoneNote})</span>}</dd>
      {occurrence.externalSource && <><dt>Calendar</dt><dd>{occurrence.externalSource} · Read-only</dd></>}
      {occurrence.location && <><dt>Location</dt><dd>{occurrence.location}</dd></>}
      {rule && <><dt>Repeats</dt><dd>{recurrenceSummary(rule, series.data!.startDate)}{occurrence.overridden ? ' · this one changed' : ''}</dd></>}
    </dl>
    <AreaChip area={area} />
    {occurrence.notes && <p className="calendar-notes">{occurrence.notes}</p>}
    <RelatedTask task={task} />
    {series.data?.importedAt != null && <p className="muted small">Imported from a calendar file.</p>}
    {series.error && <ErrorNotice error={series.error}><Button onClick={() => void series.refetch()}>Retry</Button></ErrorNotice>}
    {remove.error && <ErrorNotice error={remove.error} />}
    <footer className="calendar-panel-actions">
      {!occurrence.externalSource && <Button aria-label="Edit event" disabled={!series.data} onClick={() => onEdit(occurrence)}>Edit</Button>}
      {!occurrence.externalSource && <Button aria-label="Duplicate event" disabled={!series.data} onClick={() => onDuplicate(occurrence)}>Duplicate</Button>}
      <a className="button" aria-label="Link to this day" href={href('calendar', occurrence.startDate)}>Link</a>
      <span className="spacer" />
      {!occurrence.externalSource && <Button className="danger" aria-label="Delete event" disabled={remove.isPending}
        onClick={() => setConfirm(occurrence.recurring ? 'scope' : 'single')}>Delete</Button>}
    </footer>
    {confirm === 'single' && <ConfirmDialog title="Delete event?" message={`“${occurrence.title}” will be removed. Its related task is kept.`}
      confirm="Delete" danger onConfirm={() => doDelete('series')} onClose={() => setConfirm(null)} />}
    {confirm === 'scope' && <ScopeDialog title={`Delete “${occurrence.title}”`}
      scopes={occurrence.overridden ? ['occurrence', 'series'] : ['occurrence', 'following', 'series']}
      onChoose={doDelete} onClose={() => setConfirm(null)} />}
  </aside>
}

import { useState, type ReactNode } from 'react'
import type { CalendarMilestone } from '../projects/contracts'
import { Button } from '../../components/ui'
import type { Area, Task } from '../../lib/contracts'
import { addDays, formatInstant } from '../../lib/time'
import type { TimeBlock } from '../schedule/contracts'
import { deadlineSelection } from '../../widgets/taskViews'
import type { Occurrence } from './contracts'
import type { Selection } from './EventPanel'
import {
  agendaDays, formatDayHeading, formatLongDay, localDateOf, monthCells, occurrenceKey, occursOn, weekdayHeaders,
} from './grid'
import { EVENT_MIME, keyShift, MilestonePill, TASK_MIME, TaskPill, type GridHandlers } from './TimeGrid'

type Layers = { events: boolean; deadlines: boolean; tasks: boolean }
type TaskLayers = { deadlines: (date: string) => Task[]; planned: (date: string) => Task[]; milestones: (date: string) => CalendarMilestone[] }
const color = (areas: ReadonlyMap<string, Area>, id: string | null) => (id && areas.get(id)?.color) || undefined
const MAX_CHIPS = 3

/** Month grid: six weeks; drag events between days, drop tasks to schedule at 09:00. */
export function MonthGrid({ focus, today, occurrences, blocks, tasks, layers, areas, selected, handlers, onOpenDay }: {
  focus: string; today: string; occurrences: Occurrence[]; blocks: TimeBlock[]; tasks: TaskLayers; layers: Layers
  areas: ReadonlyMap<string, Area>; selected: string | null; handlers: GridHandlers; onOpenDay: (date: string) => void
}) {
  const [over, setOver] = useState<string | null>(null)
  const cells = monthCells(focus)
  return <div className="calendar-month" role="grid" aria-label="Month">
    <div className="calendar-month-head" role="row">{weekdayHeaders().map(day => <span key={day} role="columnheader">{day}</span>)}</div>
    <div className="calendar-month-body">
      {cells.map(({ date, inMonth }) => {
        const chips: { key: string; node: ReactNode }[] = []
        if (layers.events) for (const item of occurrences.filter(o => occursOn(o, date))) {
          const key = `event:${occurrenceKey(item)}`
          chips.push({ key, node: <button type="button" draggable={!item.externalSource} className={`calendar-pill${item.externalSource ? ' external' : ''}${item.allDay ? '' : ' timed'}${selected === key ? ' selected' : ''}`}
            data-color={color(areas, item.areaId)} aria-pressed={selected === key}
            aria-label={item.externalSource ? `${item.title}, ${item.externalSource}, read-only` : undefined}
            onDragStart={item.externalSource ? undefined : event => { event.dataTransfer.setData(EVENT_MIME, occurrenceKey(item)); event.dataTransfer.effectAllowed = 'move' }}
            onKeyDown={item.externalSource ? undefined : event => { const shift = keyShift(event); if (shift) { event.preventDefault(); handlers.onShiftEvent(item, shift) } }}
            onClick={() => handlers.onSelect({ kind: 'event', occurrence: item })}>
            {!item.allDay && <span className="calendar-dot" aria-hidden="true" />}{item.title}</button> })
        }
        if (layers.tasks) for (const block of blocks.filter(b => b.localDate === date && b.status !== 'skipped')) {
          const key = `block:${block.id}`
          chips.push({ key, node: <button type="button" className={`calendar-pill block${selected === key ? ' selected' : ''}`}
            data-color={color(areas, block.areaId)} aria-pressed={selected === key}
            onKeyDown={event => { const shift = keyShift(event); if (shift) { event.preventDefault(); handlers.onShiftBlock(block, shift) } }}
            onClick={() => handlers.onSelect({ kind: 'block', block })}>{formatInstant(block.startMs)} {block.title}</button> })
        }
        if (layers.deadlines) for (const item of tasks.milestones(date)) chips.push({ key: `m:${item.id}`, node: <MilestonePill milestone={item} /> })
        if (layers.deadlines) for (const task of tasks.deadlines(date)) chips.push({ key: `d:${task.id}`,
          node: <TaskPill task={task} reason="deadline" selected={selected === `task:${task.id}`} onSelect={handlers.onSelect} /> })
        if (layers.tasks) for (const task of tasks.planned(date)) chips.push({ key: `p:${task.id}`,
          node: <TaskPill task={task} reason="planned" selected={selected === `task:${task.id}`} onSelect={handlers.onSelect} /> })
        const hidden = chips.length - MAX_CHIPS
        return <div key={date} role="gridcell" aria-label={formatLongDay(date)}
          className={`calendar-cell${inMonth ? '' : ' outside'}${date === today ? ' today' : ''}${over === date ? ' drop-target' : ''}`}
          onDragOver={event => {
            if (!event.dataTransfer.types.includes(EVENT_MIME) && !event.dataTransfer.types.includes(TASK_MIME)) return
            event.preventDefault()
            if (over !== date) setOver(date)
          }}
          onDragLeave={() => setOver(null)}
          onDrop={event => {
            setOver(null)
            event.preventDefault()
            const taskId = event.dataTransfer.getData(TASK_MIME)
            if (taskId) { handlers.onDropTask(taskId, date, null); return }
            const occurrence = occurrences.find(item => occurrenceKey(item) === event.dataTransfer.getData(EVENT_MIME))
            if (!occurrence) return
            const from = occurrence.allDay ? occurrence.startDate : localDateOf(occurrence.startMs!)
            const days = Math.round((Date.parse(date) - Date.parse(from)) / 86_400_000)
            if (days !== 0) handlers.onShiftEvent(occurrence, { days, minutes: 0, resize: 0 })
          }}
          onClick={event => { if (event.target === event.currentTarget) handlers.onCreate(date, 9 * 60) }}>
          <button type="button" className="calendar-cell-date" aria-label={`Open ${formatLongDay(date)}`} onClick={() => onOpenDay(date)}>
            {Number(date.slice(8))}</button>
          {chips.slice(0, hidden > 0 ? MAX_CHIPS - 1 : MAX_CHIPS).map(chip => <div key={chip.key} className="calendar-chip-slot">{chip.node}</div>)}
          {hidden > 0 && <button type="button" className="link-button muted small" onClick={() => onOpenDay(date)}>+{hidden + 1} more</button>}
        </div>
      })}
    </div>
  </div>
}

type AgendaRow =
  | { kind: 'event'; key: string; sort: number; occurrence: Occurrence }
  | { kind: 'block'; key: string; sort: number; block: TimeBlock }
  | { kind: 'task'; key: string; sort: number; task: Task; reason: 'deadline' | 'planned' }

/** Day-by-day list for the next 30 days from the focus date. */
export function AgendaList({ focus, occurrences, blocks, tasks, layers, areas, selected, onSelect, onCreate }: {
  focus: string; occurrences: Occurrence[]; blocks: TimeBlock[]; tasks: TaskLayers; layers: Layers
  areas: ReadonlyMap<string, Area>; selected: string | null; onSelect: (selection: Selection) => void; onCreate: () => void
}) {
  const days: { date: string; rows: AgendaRow[] }[] = []
  for (let index = 0; index < agendaDays; index++) {
    const date = addDays(focus, index)
    const rows: AgendaRow[] = []
    if (layers.events) for (const o of occurrences) {
      const starts = o.allDay ? o.startDate <= date && date < o.endDate : localDateOf(o.startMs!) === date || (index === 0 && occursOn(o, date))
      if (starts) rows.push({ kind: 'event', key: `event:${occurrenceKey(o)}`, sort: o.allDay ? -1 : o.startMs!, occurrence: o })
    }
    if (layers.tasks) {
      for (const b of blocks) if (b.localDate === date && b.status !== 'skipped') rows.push({ kind: 'block', key: `block:${b.id}`, sort: b.startMs, block: b })
      for (const t of tasks.planned(date)) rows.push({ kind: 'task', key: `task:${t.id}`, sort: -2, task: t, reason: 'planned' })
    }
    if (layers.deadlines) for (const t of tasks.deadlines(date)) rows.push({ kind: 'task', key: `task:${t.id}:due`, sort: -3, task: t, reason: 'deadline' })
    if (rows.length > 0) days.push({ date, rows: rows.sort((a, b) => a.sort - b.sort) })
  }
  if (days.length === 0) return <div className="empty-state card">
    <p>Nothing in the next {agendaDays} days for the selected layers.</p>
    <Button className="primary" onClick={onCreate}>+ Event</Button>
  </div>
  return <div className="calendar-agenda">
    {days.map(day => <section key={day.date} aria-label={formatLongDay(day.date)}>
      <h3 className="section-label">{formatDayHeading(day.date)}</h3>
      <ul className="calendar-agenda-list">
        {day.rows.map(row => {
          const key = row.kind === 'task' ? `task:${row.task.id}` : row.key
          const isSelected = selected === key
          const select = () => onSelect(row.kind === 'event' ? { kind: 'event', occurrence: row.occurrence }
            : row.kind === 'block' ? { kind: 'block', block: row.block } : { kind: 'task', task: row.task, reason: row.reason })
          const [time, title, detail, area] = row.kind === 'event'
            ? [row.occurrence.allDay ? 'All day' : formatInstant(row.occurrence.startMs!), row.occurrence.title, row.occurrence.externalSource ? `${row.occurrence.externalSource} · Read-only` : row.occurrence.location, row.occurrence.areaId]
            : row.kind === 'block' ? [formatInstant(row.block.startMs), row.block.title, 'Time block', row.block.areaId]
              : [row.reason === 'deadline' ? 'Due' : 'Planned', row.task.title, row.reason === 'deadline' ? 'Deadline' : 'Task', null]
          return <li key={row.key}>
            <button type="button" className={`calendar-agenda-row ${row.kind}${isSelected ? ' selected' : ''}`} aria-pressed={isSelected}
              data-color={color(areas, area)} onClick={select}>
              <span className="calendar-agenda-time">{time}</span>
              <span className="calendar-mark" aria-hidden="true" />
              <span className="calendar-agenda-title">{title}</span>
              {detail && <span className="muted small">{detail}</span>}
            </button>
          </li>
        })}
      </ul>
    </section>)}
  </div>
}

/** Upcoming deadlines by due date only (never the planned date), overdue first. */
export function DeadlinesView({ tasks, today, selected, onSelect }: {
  tasks: Task[]; today: string; selected: string | null; onSelect: (selection: Selection) => void
}) {
  const { overdue, upcoming } = deadlineSelection(tasks, today, agendaDays)
  const groups: { label: string; tasks: Task[] }[] = []
  if (overdue.length > 0) groups.push({ label: `Overdue · ${overdue.length}`, tasks: overdue })
  for (const task of upcoming) {
    const label = formatDayHeading(task.dueDate!)
    const last = groups[groups.length - 1]
    if (last?.label === label) last.tasks.push(task)
    else groups.push({ label, tasks: [task] })
  }
  if (groups.length === 0) return <div className="empty-state card"><p>No deadlines in the next {agendaDays} days.</p>
    <a className="button" href="#tasks">Open Tasks</a></div>
  return <div className="calendar-agenda">
    {groups.map(group => <section key={group.label} aria-label={group.label}>
      <h3 className={`section-label${group.label.startsWith('Overdue') ? ' w-overdue-label' : ''}`}>{group.label}</h3>
      <ul className="calendar-agenda-list">
        {group.tasks.map(task => <li key={task.id}>
          <button type="button" draggable className={`calendar-agenda-row task${selected === `task:${task.id}` ? ' selected' : ''}`}
            aria-pressed={selected === `task:${task.id}`}
            onDragStart={event => event.dataTransfer.setData(TASK_MIME, task.id)}
            onClick={() => onSelect({ kind: 'task', task, reason: 'deadline' })}>
            <span className="calendar-agenda-time">{task.dueDate}</span>
            <span className="calendar-agenda-title">{task.title}</span>
            <span className="muted small">{task.plannedDate ? `Planned ${task.plannedDate}` : 'Not scheduled'}</span>
          </button>
        </li>)}
      </ul>
    </section>)}
  </div>
}

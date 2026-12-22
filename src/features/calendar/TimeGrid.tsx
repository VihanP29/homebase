import { useEffect, useRef, useState, type CSSProperties, type DragEvent, type KeyboardEvent, type PointerEvent } from 'react'
import { href } from '../../app/routes'
import type { CalendarMilestone } from '../projects/contracts'
import type { Area, Task } from '../../lib/contracts'
import { formatInstant, timeOf } from '../../lib/time'
import type { TimeBlock } from '../schedule/contracts'
import type { Occurrence } from './contracts'
import type { Selection } from './EventPanel'
import { formatDayHeading, layoutLanes, occurrenceKey, occursOn, segmentOn, snapMinutes } from './grid'

export const HOUR_PX = 44
/** Drag payloads between calendar surfaces (HTML5 drag and drop). */
export const TASK_MIME = 'application/x-homebase-task'
export const EVENT_MIME = 'application/x-homebase-occurrence'

/** A move or resize result: whole days and minutes, plus a length change. */
export type Shift = { days: number; minutes: number; resize: number }

export type GridHandlers = {
  onSelect: (selection: Selection) => void
  onCreate: (date: string, minutes: number | null) => void
  onShiftEvent: (occurrence: Occurrence, shift: Shift) => void
  onShiftBlock: (block: TimeBlock, shift: Shift) => void
  onDropTask: (taskId: string, date: string, minutes: number | null) => void
}

type Item =
  | { kind: 'event'; key: string; occurrence: Occurrence; start: number; end: number; date: string }
  | { kind: 'block'; key: string; block: TimeBlock; start: number; end: number; date: string }

type Drag = { key: string; mode: 'move' | 'resize'; x: number; y: number; width: number; days: number; minutes: number; moved: boolean }

/** Keyboard move/resize: Alt+↑/↓ 15 minutes, Alt+←/→ a day, Alt+Shift+↑/↓ resize. */
export function keyShift(event: Pick<KeyboardEvent, 'key' | 'altKey' | 'shiftKey'>): Shift | null {
  if (!event.altKey) return null
  const step = { ArrowUp: -15, ArrowDown: 15 }[event.key as 'ArrowUp' | 'ArrowDown']
  if (step !== undefined) return event.shiftKey ? { days: 0, minutes: 0, resize: step } : { days: 0, minutes: step, resize: 0 }
  const day = { ArrowLeft: -1, ArrowRight: 1 }[event.key as 'ArrowLeft' | 'ArrowRight']
  return day !== undefined && !event.shiftKey ? { days: day, minutes: 0, resize: 0 } : null
}

function color(areas: ReadonlyMap<string, Area>, id: string | null) {
  return (id && areas.get(id)?.color) || undefined
}

export function TimeGrid({ dates, today, nowMs, occurrences, blocks, tasks, layers, areas, selected, handlers }: {
  dates: string[]; today: string; nowMs: number
  occurrences: Occurrence[]; blocks: TimeBlock[]; tasks: { deadlines: (date: string) => Task[]; planned: (date: string) => Task[]; milestones: (date: string) => CalendarMilestone[] }
  layers: { events: boolean; deadlines: boolean; tasks: boolean }
  areas: ReadonlyMap<string, Area>; selected: string | null; handlers: GridHandlers
}) {
  const scroller = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<Drag | null>(null)
  const [dropAt, setDropAt] = useState<{ date: string; minutes: number } | null>(null)
  useEffect(() => { if (scroller.current) scroller.current.scrollTop = 7 * HOUR_PX }, [])

  const items: Item[] = []
  for (const date of dates) {
    if (layers.events) for (const occurrence of occurrences) {
      if (occurrence.allDay) continue
      const segment = segmentOn(occurrence.startMs!, occurrence.endMs!, date)
      if (segment) items.push({ kind: 'event', key: `event:${occurrenceKey(occurrence)}@${date}`, occurrence, date, ...segment })
    }
    if (layers.tasks) for (const block of blocks) {
      if (block.status === 'skipped') continue
      const segment = segmentOn(block.startMs, block.endMs, date)
      if (segment) items.push({ kind: 'block', key: `block:${block.id}@${date}`, block, date, ...segment })
    }
  }
  const lanes = new Map<string, { lane: number; lanes: number }>()
  for (const date of dates) {
    for (const [key, value] of layoutLanes(items.filter(item => item.date === date))) lanes.set(key, value)
  }

  const minutesAt = (element: HTMLElement, clientY: number) =>
    Math.max(0, Math.min(1425, snapMinutes(((clientY - element.getBoundingClientRect().top) / HOUR_PX) * 60)))

  const shiftOf = (item: Item, shift: Shift) => item.kind === 'event'
    ? handlers.onShiftEvent(item.occurrence, shift) : handlers.onShiftBlock(item.block, shift)
  const select = (item: Item) => handlers.onSelect(item.kind === 'event'
    ? { kind: 'event', occurrence: item.occurrence } : { kind: 'block', block: item.block })

  const pointerDown = (item: Item, mode: Drag['mode']) => (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0) return
    event.stopPropagation()
    const column = (event.currentTarget.closest('.calendar-column') as HTMLElement | null)
    event.currentTarget.setPointerCapture(event.pointerId)
    setDrag({ key: item.key, mode, x: event.clientX, y: event.clientY, width: column?.getBoundingClientRect().width ?? 1, days: 0, minutes: 0, moved: false })
  }
  const pointerMove = (event: PointerEvent<HTMLElement>) => {
    if (!drag) return
    const minutes = snapMinutes(((event.clientY - drag.y) / HOUR_PX) * 60)
    const days = drag.mode === 'move' ? Math.round((event.clientX - drag.x) / drag.width) : 0
    const moved = drag.moved || Math.abs(event.clientY - drag.y) > 4 || Math.abs(event.clientX - drag.x) > 4
    if (minutes !== drag.minutes || days !== drag.days || moved !== drag.moved) setDrag({ ...drag, minutes, days, moved })
  }
  const pointerUp = (item: Item) => () => {
    const current = drag
    setDrag(null)
    if (!current) return
    if (!current.moved) { select(item); return }
    if (current.mode === 'resize') { if (current.minutes !== 0) shiftOf(item, { days: 0, minutes: 0, resize: current.minutes }) }
    else if (current.minutes !== 0 || current.days !== 0) shiftOf(item, { days: current.days, minutes: current.minutes, resize: 0 })
  }

  const allDayDrop = (date: string) => (event: DragEvent) => {
    const key = event.dataTransfer.getData(EVENT_MIME)
    const occurrence = occurrences.find(item => occurrenceKey(item) === key)
    event.preventDefault()
    if (occurrence?.allDay && occurrence.startDate !== date) {
      const days = Math.round((Date.parse(date) - Date.parse(occurrence.startDate)) / 86_400_000)
      handlers.onShiftEvent(occurrence, { days, minutes: 0, resize: 0 })
    }
  }

  return <div className="calendar-timegrid" style={{ '--days': dates.length } as CSSProperties}>
    <div className="calendar-timegrid-head" role="row">
      <span className="calendar-gutter" aria-hidden="true" />
      {dates.map(date => <div key={date} className={`calendar-dayhead${date === today ? ' today' : ''}`} role="columnheader">
        <button type="button" className="link-button" onClick={() => handlers.onCreate(date, null)}
          aria-label={`New all-day event on ${formatDayHeading(date)}`}>{formatDayHeading(date)}</button>
      </div>)}
    </div>
    <div className="calendar-allday" role="row" aria-label="All day">
      <span className="calendar-gutter muted small">all-day</span>
      {dates.map(date => <div key={date} className="calendar-allday-cell"
        onDragOver={event => { if (event.dataTransfer.types.includes(EVENT_MIME)) event.preventDefault() }} onDrop={allDayDrop(date)}>
        {layers.events && occurrences.filter(item => item.allDay && occursOn(item, date)).map(item => {
          const key = `event:${occurrenceKey(item)}`
          return <button key={key} type="button" draggable={!item.externalSource} className={`calendar-pill${item.externalSource ? ' external' : ''}${selected === key ? ' selected' : ''}`}
            data-color={color(areas, item.areaId)} aria-pressed={selected === key}
            aria-label={item.externalSource ? `${item.title}, ${item.externalSource}, read-only` : undefined}
            onDragStart={item.externalSource ? undefined : event => { event.dataTransfer.setData(EVENT_MIME, occurrenceKey(item)); event.dataTransfer.effectAllowed = 'move' }}
            onKeyDown={item.externalSource ? undefined : event => { const shift = keyShift(event); if (shift) { event.preventDefault(); handlers.onShiftEvent(item, shift) } }}
            onClick={() => handlers.onSelect({ kind: 'event', occurrence: item })}>{item.title}</button>
        })}
        {layers.deadlines && tasks.milestones(date).map(item => <MilestonePill key={`m:${item.id}`} milestone={item} />)}
        {layers.deadlines && tasks.deadlines(date).map(task => <TaskPill key={`d:${task.id}`} task={task} reason="deadline"
          selected={selected === `task:${task.id}`} onSelect={handlers.onSelect} />)}
        {layers.tasks && tasks.planned(date).map(task => <TaskPill key={`p:${task.id}`} task={task} reason="planned"
          selected={selected === `task:${task.id}`} onSelect={handlers.onSelect} />)}
      </div>)}
    </div>
    <div className="calendar-timegrid-body" ref={scroller}>
      <div className="calendar-hours" aria-hidden="true">
        {Array.from({ length: 24 }, (_, hour) => <span key={hour}>{hour === 0 ? '' : formatInstant(new Date(2000, 0, 1, hour).getTime())}</span>)}
      </div>
      {dates.map(date => {
        const segment = date === today ? segmentOn(nowMs, nowMs + 60_000, date) : null
        return <div key={date} className="calendar-column" role="grid" aria-label={formatDayHeading(date)}
          onClick={event => {
            if (event.target !== event.currentTarget) return
            handlers.onCreate(date, minutesAt(event.currentTarget, event.clientY))
          }}
          onDragOver={event => {
            if (!event.dataTransfer.types.includes(TASK_MIME)) return
            event.preventDefault()
            event.dataTransfer.dropEffect = 'copy'
            const minutes = minutesAt(event.currentTarget, event.clientY)
            if (dropAt?.date !== date || dropAt.minutes !== minutes) setDropAt({ date, minutes })
          }}
          onDragLeave={() => setDropAt(null)}
          onDrop={event => {
            const taskId = event.dataTransfer.getData(TASK_MIME)
            setDropAt(null)
            if (!taskId) return
            event.preventDefault()
            handlers.onDropTask(taskId, date, minutesAt(event.currentTarget, event.clientY))
          }}>
          {segment && <div className="calendar-now" style={{ top: (segment.start / 60) * HOUR_PX }} aria-label="Now" />}
          {dropAt?.date === date && <div className="calendar-drop" style={{ top: (dropAt.minutes / 60) * HOUR_PX }}>{timeOf(dropAt.minutes)}</div>}
          {items.filter(item => item.date === date).map(item => {
            const lane = lanes.get(item.key) ?? { lane: 0, lanes: 1 }
            const dragging = drag?.key === item.key && drag.moved ? drag : null
            const start = item.start + (dragging?.mode === 'move' ? dragging.minutes : 0)
            const end = item.end + (dragging ? dragging.minutes : 0)
            const baseKey = item.kind === 'event' ? `event:${occurrenceKey(item.occurrence)}` : `block:${item.block.id}`
            const title = item.kind === 'event' ? item.occurrence.title : item.block.title
            const startMs = item.kind === 'event' ? item.occurrence.startMs! : item.block.startMs
            const endMs = item.kind === 'event' ? item.occurrence.endMs! : item.block.endMs
            const external = item.kind === 'event' ? item.occurrence.externalSource : undefined
            const area = item.kind === 'event' ? item.occurrence.areaId : item.block.areaId
            return <div key={item.key} role="button" tabIndex={0}
              className={`calendar-item ${item.kind}${selected === baseKey ? ' selected' : ''}${dragging ? ' dragging' : ''}${external ? ' external' : ''}`}
              data-color={color(areas, area)} aria-pressed={selected === baseKey}
              aria-label={`${title}, ${formatInstant(startMs)} to ${formatInstant(endMs)}${item.kind === 'block' ? ', time block' : ''}${external ? `, ${external}, read-only.` : '. Alt plus arrow keys move it.'}`}
              style={{
                top: (start / 60) * HOUR_PX, height: Math.max(18, ((Math.max(end, start + 15) - start) / 60) * HOUR_PX - 2),
                left: `calc(${(lane.lane / lane.lanes) * 100}% + 2px)`, width: `calc(${100 / lane.lanes}% - 4px)`,
                transform: dragging?.mode === 'move' && dragging.days ? `translateX(${dragging.days * 100}%)` : undefined,
              }}
              onClick={external ? () => select(item) : undefined}
              onPointerDown={external ? undefined : pointerDown(item, 'move')}
              onPointerMove={external ? undefined : pointerMove} onPointerUp={external ? undefined : pointerUp(item)}
              onPointerCancel={() => setDrag(null)}
              onKeyDown={event => {
                if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); select(item); return }
                const shift = keyShift(event)
                if (shift && !external) { event.preventDefault(); shiftOf(item, shift) }
              }}>
              <span className="calendar-item-title">{title}</span>
              <span className="calendar-item-time">{formatInstant(startMs)}</span>
              {!external && <span className="calendar-resize" aria-hidden="true" onPointerDown={pointerDown(item, 'resize')} />}
            </div>
          })}
        </div>
      })}
    </div>
  </div>
}

/** A project milestone due on this day (M3); opens its project's milestones. */
export function MilestonePill({ milestone }: { milestone: CalendarMilestone }) {
  return <a className={`calendar-pill task deadline milestone${milestone.status === 'done' ? ' done' : ''}`}
    href={`${href('projects', milestone.projectId)}/milestones`} title={`Milestone of ${milestone.projectName}`}>
    <span aria-hidden="true">◆</span> {milestone.title} <span className="muted">· {milestone.projectName}</span>
  </a>
}

export function TaskPill({ task, reason, selected, onSelect }: {
  task: Task; reason: 'deadline' | 'planned'; selected: boolean; onSelect: (selection: Selection) => void
}) {
  return <button type="button" draggable className={`calendar-pill task ${reason}${selected ? ' selected' : ''}`} aria-pressed={selected}
    title={reason === 'deadline' ? 'Deadline. Drag onto a time to schedule work.' : 'Planned task. Drag onto a time to schedule it.'}
    onDragStart={event => { event.dataTransfer.setData(TASK_MIME, task.id); event.dataTransfer.effectAllowed = 'copy' }}
    onClick={() => onSelect({ kind: 'task', task, reason })}>
    <span aria-hidden="true">{reason === 'deadline' ? '◇' : '○'}</span> {reason === 'deadline' ? 'Due: ' : ''}{task.title}
  </button>
}

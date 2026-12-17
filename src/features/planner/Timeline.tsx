import { useEffect, useRef, useState, type DragEvent, type KeyboardEvent, type PointerEvent } from 'react'
import { formatWallTime, minutesOf, timeOf, wallTimeOf } from '../../lib/time'
import type { TimeBlock } from '../schedule/contracts'
import {
  applyStep, blockSpan, DAY_MINUTES, dropStart, hourLabels, keyStep, lanes, minutesToPx, moveSpan, resizeSpan,
  type BusyInterval, type Span,
} from './geometry'
import type { AreaLookup } from './hooks'

/** Drag payload type for tasks dragged from the tray. */
export const TASK_MIME = 'application/x-homebase-task'

type Drag = { id: string; mode: 'move' | 'resize'; originY: number; original: Span; preview: Span; pointer: number }

const label = (minute: number) => formatWallTime(timeOf(Math.min(minute, DAY_MINUTES - 1)))
export const spanLabel = (span: Span) => `${label(span.start)} – ${span.end >= DAY_MINUTES ? 'midnight' : label(span.end)}`

export function Timeline({ date, today, now, blocks, busy, window: available, conflicts, selectedId, lookup, onSelect, onChange, onDropTask, dropDuration }: {
  date: string; today: string; now: number; blocks: TimeBlock[]; busy: BusyInterval[]; window: Span
  conflicts: Map<string, string[]>; selectedId: string | null; lookup: AreaLookup
  onSelect: (id: string | null) => void
  onChange: (block: TimeBlock, span: Span) => void
  onDropTask: (taskId: string, start: number) => void
  dropDuration: (taskId: string) => number
}) {
  const scroller = useRef<HTMLDivElement>(null)
  const grid = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<Drag | null>(null)
  const [ghost, setGhost] = useState<Span | null>(null)
  const nowMinute = date === today ? minutesOf(wallTimeOf(now)) : null

  // Open at the current time today, otherwise at the start of the available window.
  useEffect(() => {
    const anchor = date === today ? minutesOf(wallTimeOf(Date.now())) - 90 : available.start - 30
    scroller.current?.scrollTo({ top: Math.max(0, minutesToPx(anchor)) })
    // Only when the viewed date changes.
  }, [date])

  const placed = blocks.flatMap(block => {
    const base = blockSpan(block, date)
    if (!base) return []
    const span = drag?.id === block.id ? drag.preview : base
    return [{ block, span, base }]
  })
  const events = busy.flatMap(item => {
    const span = blockSpan({ ...item, durationMinutes: Math.round((item.endMs - item.startMs) / 60_000) }, date)
    return span ? [{ item, span }] : []
  })
  const layout = lanes([...placed.map(p => ({ id: p.block.id, span: p.span })), ...events.map(e => ({ id: e.item.id, span: e.span }))])

  const startDrag = (event: PointerEvent<HTMLElement>, block: TimeBlock, base: Span, mode: Drag['mode']) => {
    if (event.button !== 0) return
    event.stopPropagation()
    event.currentTarget.setPointerCapture(event.pointerId)
    setDrag({ id: block.id, mode, originY: event.clientY, original: base, preview: base, pointer: event.pointerId })
  }
  const moveDrag = (event: PointerEvent<HTMLElement>) => {
    if (!drag || event.pointerId !== drag.pointer) return
    const delta = event.clientY - drag.originY
    const preview = drag.mode === 'move' ? moveSpan(drag.original, delta) : resizeSpan(drag.original, delta)
    if (preview.start !== drag.preview.start || preview.end !== drag.preview.end) setDrag({ ...drag, preview })
  }
  const endDrag = (event: PointerEvent<HTMLElement>, block: TimeBlock) => {
    if (!drag || event.pointerId !== drag.pointer) return
    const { original, preview } = drag
    setDrag(null)
    if (preview.start !== original.start || preview.end !== original.end) onChange(block, preview)
    else onSelect(block.id)
  }
  const keyDown = (event: KeyboardEvent<HTMLElement>, block: TimeBlock, base: Span) => {
    if (event.key === 'Escape') {
      if (drag) setDrag(null)
      else onSelect(null)
      return
    }
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      onSelect(block.id)
      return
    }
    const step = keyStep(event)
    if (!step) return
    event.preventDefault()
    const next = applyStep(base, step)
    if (next.start !== base.start || next.end !== base.end) onChange(block, next)
  }

  const offsetOf = (event: DragEvent) => event.clientY - (grid.current?.getBoundingClientRect().top ?? 0)
  const dragOver = (event: DragEvent) => {
    if (!event.dataTransfer.types.includes(TASK_MIME)) return
    event.preventDefault()
    event.dataTransfer.dropEffect = 'copy'
    // The task id is not readable during dragover; preview an hour.
    const start = dropStart(offsetOf(event), 60)
    if (ghost?.start !== start) setGhost({ start, end: start + 60 })
  }
  const drop = (event: DragEvent) => {
    const taskId = event.dataTransfer.getData(TASK_MIME)
    setGhost(null)
    if (!taskId) return
    event.preventDefault()
    onDropTask(taskId, dropStart(offsetOf(event), dropDuration(taskId)))
  }

  const style = (span: Span, id: string) => {
    const slot = layout.get(id) ?? { lane: 0, lanes: 1 }
    const width = 100 / slot.lanes
    return {
      top: minutesToPx(span.start),
      height: Math.max(18, minutesToPx(span.end - span.start) - 2),
      left: `calc(${slot.lane * width}% + 2px)`,
      width: `calc(${width}% - 4px)`,
    }
  }

  return <div className="pl-timeline-scroll" ref={scroller}>
    <p id="pl-timeline-help" className="visually-hidden">
      Select a block to see details. Arrow keys move a block by 15 minutes, Shift with arrow keys changes its length,
      Alt moves by an hour. Drag tasks from the tray onto the timeline to schedule them.
    </p>
    <div className="pl-timeline" ref={grid} style={{ height: minutesToPx(DAY_MINUTES) }}
      onDragOver={dragOver} onDragLeave={() => setGhost(null)} onDrop={drop}
      onPointerDown={event => { if (event.target === event.currentTarget) onSelect(null) }}
      role="group" aria-label="Day timeline" aria-describedby="pl-timeline-help">
      {available.start > 0 && <div className="pl-unavailable" style={{ top: 0, height: minutesToPx(available.start) }} aria-hidden="true" />}
      {available.end < DAY_MINUTES && <div className="pl-unavailable"
        style={{ top: minutesToPx(available.end), height: minutesToPx(DAY_MINUTES - available.end) }} aria-hidden="true" />}
      {hourLabels.map(hour => <div key={hour} className="pl-hour" style={{ top: minutesToPx(hour * 60) }} aria-hidden="true">
        <span>{label(hour * 60)}</span>
      </div>)}
      <div className="pl-lanes">
        {events.map(({ item, span }) => <div key={item.id} className="pl-event" style={style(span, item.id)}
          title={`${item.title} (calendar)`}>
          <strong>{item.title}</strong><span>{spanLabel(span)}</span>
        </div>)}
        {placed.map(({ block, span, base }) => {
          const conflict = conflicts.get(block.id)
          const area = lookup.blockArea(block)
          const short = span.end - span.start < 40
          return <div key={block.id} role="button" tabIndex={0} data-block={block.id}
            data-color={lookup.color(area) ?? ''}
            className={`pl-block${selectedId === block.id ? ' selected' : ''}${conflict ? ' conflict' : ''}${block.status !== 'planned' ? ` ${block.status}` : ''}${drag?.id === block.id ? ' dragging' : ''}${short ? ' short' : ''}`}
            style={style(span, block.id)}
            aria-pressed={selectedId === block.id}
            aria-label={`${block.title}, ${spanLabel(span)}${block.status !== 'planned' ? `, ${block.status}` : ''}${conflict ? `, overlaps ${conflict.join(', ')}` : ''}`}
            aria-keyshortcuts="ArrowUp ArrowDown Shift+ArrowUp Shift+ArrowDown"
            onPointerDown={event => startDrag(event, block, base, 'move')}
            onPointerMove={moveDrag}
            onPointerUp={event => endDrag(event, block)}
            onPointerCancel={() => setDrag(null)}
            onKeyDown={event => keyDown(event, block, base)}>
            <span className="pl-block-title">
              {block.status === 'done' && <span aria-hidden="true">✓ </span>}
              {conflict && <span className="pl-conflict-mark" aria-hidden="true" title={`Overlaps ${conflict.join(', ')}`}>⚠ </span>}
              {block.title}
            </span>
            <span className="pl-block-time">{spanLabel(span)}</span>
            <span className="pl-resize" aria-hidden="true"
              onPointerDown={event => startDrag(event, block, base, 'resize')} />
          </div>
        })}
        {ghost && <div className="pl-ghost" style={{ top: minutesToPx(ghost.start), height: minutesToPx(ghost.end - ghost.start) }}
          aria-hidden="true">{label(ghost.start)}</div>}
      </div>
      {nowMinute !== null && <div className="pl-now" style={{ top: minutesToPx(nowMinute) }} aria-hidden="true">
        <span>{formatWallTime(timeOf(nowMinute))}</span>
      </div>}
    </div>
  </div>
}

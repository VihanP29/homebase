/**
 * Pure day-timeline math for the Planner (tested in src/test/planner-geometry.test.ts).
 * Positions are wall-clock minutes of the viewed local date (0–1440). Rust
 * owns wall time to instant conversion; the timeline only reads instants
 * back as local wall time for drawing.
 */
import type { TimeBlock } from '../schedule/contracts'
import { formatDate, minutesOf, overlaps, snap, timeOf, wallTimeOf } from '../../lib/time'

export const DAY_MINUTES = 1440
export const HOUR_PX = 56
export const SNAP_MINUTES = 15
export const MIN_BLOCK_MINUTES = 15
export const DEFAULT_BLOCK_MINUTES = 60
export const MAX_DROP_MINUTES = 240

/** Wall-minute span `[start, end)` on the viewed date. */
export type Span = { start: number; end: number }

export const minutesToPx = (minutes: number, hourPx = HOUR_PX) => (minutes * hourPx) / 60
export const pxToMinutes = (px: number, hourPx = HOUR_PX) => (px * 60) / hourPx
const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))

/** Snaps to the grid and keeps the result inside the day. */
export const snapMinute = (minutes: number, step = SNAP_MINUTES) => clamp(snap(minutes, step), 0, DAY_MINUTES)

/** Local date and wall minute of an instant (the system zone by default). */
export type LocalReader = (instantMs: number) => { date: string; minute: number }
export const systemLocal: LocalReader = instantMs => ({
  date: formatDate(new Date(instantMs)),
  minute: minutesOf(wallTimeOf(instantMs)),
})

/** Where a block sits on the viewed date, clipped to the day. */
export function blockSpan(block: Pick<TimeBlock, 'startMs' | 'endMs' | 'durationMinutes'>, date: string, local: LocalReader = systemLocal): Span | null {
  const start = local(block.startMs)
  const end = local(block.endMs)
  if (start.date > date || end.date < date || (end.date === date && end.minute === 0 && start.date < date)) return null
  const from = start.date < date ? 0 : start.minute
  let to = end.date > date ? DAY_MINUTES : end.minute
  // A fold (25-hour day) can make the wall end precede the start: use the duration.
  if (to <= from) to = Math.min(DAY_MINUTES, from + block.durationMinutes)
  return { start: from, end: to }
}

/** Move by a pointer delta, snapped, keeping the duration inside the day. */
export function moveSpan(span: Span, deltaPx: number, hourPx = HOUR_PX): Span {
  const duration = span.end - span.start
  const start = clamp(snap(span.start + pxToMinutes(deltaPx, hourPx)), 0, DAY_MINUTES - duration)
  return { start, end: start + duration }
}

/** Resize from the bottom edge, snapped, at least `MIN_BLOCK_MINUTES` long. */
export function resizeSpan(span: Span, deltaPx: number, hourPx = HOUR_PX): Span {
  const end = clamp(snap(span.end + pxToMinutes(deltaPx, hourPx)), span.start + MIN_BLOCK_MINUTES, DAY_MINUTES)
  return { start: span.start, end }
}

/** Start minute for a drop at `offsetPx` from the top of the grid. */
export function dropStart(offsetPx: number, duration: number, hourPx = HOUR_PX): number {
  return clamp(snap(pxToMinutes(offsetPx, hourPx)), 0, DAY_MINUTES - duration)
}

/** Block length for a task: its estimate snapped to the grid, or one hour. */
export function taskDuration(estimateMinutes: number | null): number {
  if (estimateMinutes === null) return DEFAULT_BLOCK_MINUTES
  return clamp(Math.ceil(estimateMinutes / SNAP_MINUTES) * SNAP_MINUTES, MIN_BLOCK_MINUTES, MAX_DROP_MINUTES)
}

/** Placement fields for the schedule contract from a span on a date. */
export function placementOf(span: Span, date: string, timeZone: string) {
  return { date, startTime: timeOf(span.start), durationMinutes: span.end - span.start, timeZone }
}

export type KeyStep = { kind: 'move' | 'resize'; minutes: number } | null

/** Keyboard alternative to drag: arrows move by 15 minutes, Shift+arrows resize. */
export function keyStep(event: { key: string; shiftKey: boolean; altKey?: boolean }): KeyStep {
  const step = event.altKey ? 60 : SNAP_MINUTES
  if (event.key === 'ArrowUp') return { kind: event.shiftKey ? 'resize' : 'move', minutes: -step }
  if (event.key === 'ArrowDown') return { kind: event.shiftKey ? 'resize' : 'move', minutes: step }
  return null
}

export function applyStep(span: Span, step: NonNullable<KeyStep>): Span {
  const deltaPx = minutesToPx(step.minutes)
  return step.kind === 'move' ? moveSpan(span, deltaPx) : resizeSpan(span, deltaPx)
}

/**
 * Earliest grid-aligned start at or after `from` where `duration` fits
 * without overlapping `busy`. Prefers the available window, then later in the day,
 * then any earlier gap. Null when the day has no gap long enough.
 */
export function nextFreeSlot(busy: Span[], duration: number, from: number, window: Span): number | null {
  const sorted = busy.filter(span => span.end > span.start).sort((a, b) => a.start - b.start)
  const fits = (start: number) => start + duration <= DAY_MINUTES
    && sorted.every(span => !(start < span.end && span.start < start + duration))
  const search = (begin: number, limit: number) => {
    for (let start = Math.ceil(begin / SNAP_MINUTES) * SNAP_MINUTES; start + duration <= limit; start += SNAP_MINUTES) {
      if (fits(start)) return start
    }
    return null
  }
  return search(Math.max(from, window.start), window.end)
    ?? search(Math.max(from, window.end), DAY_MINUTES)
    ?? search(Math.max(from, 0), DAY_MINUTES)
}

/** Another busy source (calendar events once they exist; see busy.ts). */
export type BusyInterval = { id: string; title: string; startMs: number; endMs: number; source: 'event' }

/**
 * Overlap warnings for planned blocks against other blocks and extra busy
 * intervals. Skipped blocks never conflict. Returns block id → titles of
 * what it overlaps, in start order.
 */
export function findConflicts(blocks: TimeBlock[], busy: BusyInterval[] = []): Map<string, string[]> {
  const active = blocks.filter(block => block.status !== 'skipped')
  const others = [
    ...active.map(block => ({ id: block.id, title: block.title, startMs: block.startMs, endMs: block.endMs })),
    ...busy,
  ].sort((a, b) => a.startMs - b.startMs || a.id.localeCompare(b.id))
  const result = new Map<string, string[]>()
  for (const block of active) {
    const hits = others.filter(item => item.id !== block.id && overlaps(block, item)).map(item => item.title)
    if (hits.length > 0) result.set(block.id, hits)
  }
  return result
}

/** Side-by-side lanes for overlapping spans (greedy, in start order). */
export function lanes(items: { id: string; span: Span }[]): Map<string, { lane: number; lanes: number }> {
  const sorted = [...items].sort((a, b) => a.span.start - b.span.start || b.span.end - a.span.end || a.id.localeCompare(b.id))
  const result = new Map<string, { lane: number; lanes: number }>()
  let cluster: { id: string; lane: number }[] = []
  let ends: number[] = []
  let clusterEnd = -1
  const close = () => {
    const count = Math.max(1, ends.length)
    for (const item of cluster) result.set(item.id, { lane: item.lane, lanes: count })
    cluster = []
    ends = []
  }
  for (const item of sorted) {
    if (item.span.start >= clusterEnd) close()
    let lane = ends.findIndex(end => end <= item.span.start)
    if (lane === -1) {
      lane = ends.length
      ends.push(item.span.end)
    } else {
      ends[lane] = item.span.end
    }
    cluster.push({ id: item.id, lane })
    clusterEnd = Math.max(clusterEnd, item.span.end)
  }
  close()
  return result
}

/** "1:30" style hour label, locale formatting left to the caller. */
export const hourLabels = Array.from({ length: 24 }, (_, hour) => hour)

/** Compact duration: "45 min", "2 h", "6.5 h". */
export function formatMinutes(minutes: number): string {
  const value = Math.abs(minutes)
  if (value < 60) return `${value} min`
  const hours = Math.round((value / 60) * 10) / 10
  return `${hours} h`
}

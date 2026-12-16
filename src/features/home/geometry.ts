import type { WidgetSize } from '../../widgets/registry'
import type { Breakpoint, LayoutWidget, Rect } from './contract'

/**
 * Dashboard grid math (ADR-024: CSS Grid with explicit placement). All
 * functions are pure. Limits mirror `layout.rs`: 12 wide / 6 compact columns,
 * at most 24 rows tall and 400 rows deep.
 */
export const columns: Record<Breakpoint, number> = { wide: 12, compact: 6 }
export const MAX_ROWS = 400
export const MAX_HEIGHT = 24
export const ROW_PX = 32
export const GAP_PX = 12

export type Limits = { minW: number; maxW: number; minH: number; maxH: number }
export type Item = { id: string; rect: Rect }

const fallbackSize: WidgetSize = { minColumns: 2, defaultColumns: 4, maxColumns: 12 }

/** Size limits for a breakpoint. Compact halves wide column limits. */
export function limitsFor(size: WidgetSize | undefined, breakpoint: Breakpoint): Limits {
  const s = size ?? fallbackSize
  const max = columns[breakpoint]
  const scale = (value: number) => breakpoint === 'wide' ? value : Math.ceil(value / 2)
  const minW = Math.max(1, Math.min(max, scale(s.minColumns)))
  const minH = Math.max(1, Math.min(MAX_HEIGHT, s.minRows ?? 3))
  return {
    minW, maxW: Math.max(minW, Math.min(max, scale(s.maxColumns))),
    minH, maxH: Math.max(minH, Math.min(MAX_HEIGHT, s.maxRows ?? MAX_HEIGHT)),
  }
}

export function defaultRect(size: WidgetSize | undefined, breakpoint: Breakpoint): { w: number; h: number } {
  const s = size ?? fallbackSize
  const limits = limitsFor(s, breakpoint)
  const w = breakpoint === 'wide' ? s.defaultColumns : Math.ceil(s.defaultColumns / 2)
  return { w: clamp(w, limits.minW, limits.maxW), h: clamp(s.defaultRows ?? 6, limits.minH, limits.maxH) }
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))

export const overlaps = (a: Rect, b: Rect) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h

export function inBounds(rect: Rect, breakpoint: Breakpoint): boolean {
  return [rect.x, rect.y, rect.w, rect.h].every(Number.isInteger) && rect.x >= 0 && rect.y >= 0
    && rect.w >= 1 && rect.h >= 1 && rect.h <= MAX_HEIGHT
    && rect.x + rect.w <= columns[breakpoint] && rect.y + rect.h <= MAX_ROWS
}

export const withinLimits = (rect: Rect, limits: Limits) =>
  rect.w >= limits.minW && rect.w <= limits.maxW && rect.h >= limits.minH && rect.h <= limits.maxH

/** True when `rect` fits the grid and overlaps no other item. */
export function fits(rect: Rect, others: readonly Item[], breakpoint: Breakpoint, ignore?: string): boolean {
  return inBounds(rect, breakpoint) && others.every(item => item.id === ignore || !overlaps(rect, item.rect))
}

/** Whole layout: bounds and pairwise non-overlap (mirrors Rust validation). */
export function validItems(items: readonly Item[], breakpoint: Breakpoint): boolean {
  return items.every((item, index) => inBounds(item.rect, breakpoint)
    && items.slice(index + 1).every(other => !overlaps(item.rect, other.rect)))
}

/** Converts a pointer delta to whole cells (rounds to the nearest cell). */
export function snap(deltaPx: number, cellPx: number, gapPx = GAP_PX): number {
  const step = cellPx + gapPx
  return step > 0 ? Math.round(deltaPx / step) : 0
}

export function cellWidth(gridPx: number, breakpoint: Breakpoint, gapPx = GAP_PX): number {
  const count = columns[breakpoint]
  return Math.max(0, (gridPx - gapPx * (count - 1)) / count)
}

/** Pointer move: the snapped target if it fits, otherwise undefined. */
export function moveTo(origin: Rect, dx: number, dy: number, others: readonly Item[], id: string, breakpoint: Breakpoint): Rect | undefined {
  const max = columns[breakpoint] - origin.w
  const next = { ...origin, x: clamp(origin.x + dx, 0, max), y: clamp(origin.y + dy, 0, MAX_ROWS - origin.h) }
  return fits(next, others, breakpoint, id) ? next : undefined
}

/** Pointer resize from the bottom-right corner, clamped to the type's limits. */
export function resizeTo(origin: Rect, dw: number, dh: number, limits: Limits, others: readonly Item[], id: string, breakpoint: Breakpoint): Rect | undefined {
  const next = {
    ...origin,
    w: clamp(origin.w + dw, limits.minW, Math.min(limits.maxW, columns[breakpoint] - origin.x)),
    h: clamp(origin.h + dh, limits.minH, Math.min(limits.maxH, MAX_ROWS - origin.y)),
  }
  return fits(next, others, breakpoint, id) ? next : undefined
}

export type Step = { ok: true; rect: Rect } | { ok: false; reason: 'edge' | 'blocked' | 'limit' }

/**
 * Keyboard move by one cell. If the adjacent cell is occupied the widget jumps
 * to the next free position in that direction, so arrows never get stuck
 * behind a neighbour.
 */
export function keyboardMove(origin: Rect, dx: number, dy: number, others: readonly Item[], id: string, breakpoint: Breakpoint): Step {
  for (let step = 1; ; step += 1) {
    const next = { ...origin, x: origin.x + dx * step, y: origin.y + dy * step }
    if (!inBounds(next, breakpoint)) return { ok: false, reason: step === 1 ? 'edge' : 'blocked' }
    if (fits(next, others, breakpoint, id)) return { ok: true, rect: next }
  }
}

/** Keyboard resize by one cell (Shift + arrows): right/down grow, left/up shrink. */
export function keyboardResize(origin: Rect, dw: number, dh: number, limits: Limits, others: readonly Item[], id: string, breakpoint: Breakpoint): Step {
  const next = { ...origin, w: origin.w + dw, h: origin.h + dh }
  if (!withinLimits(next, limits)) return { ok: false, reason: 'limit' }
  if (!inBounds(next, breakpoint)) return { ok: false, reason: 'edge' }
  return fits(next, others, breakpoint, id) ? { ok: true, rect: next } : { ok: false, reason: 'blocked' }
}

/** First free slot scanning rows from `fromY`, left to right. */
export function firstFree(others: readonly Item[], w: number, h: number, breakpoint: Breakpoint, fromY = 0, preferX = 0): Rect | undefined {
  const max = columns[breakpoint] - w
  if (max < 0) return
  const xs = [clamp(preferX, 0, max), ...Array.from({ length: max + 1 }, (_, x) => x).filter(x => x !== clamp(preferX, 0, max))]
  for (let y = Math.max(0, fromY); y + h <= MAX_ROWS; y += 1) {
    for (const x of xs) {
      const rect = { x, y, w, h }
      if (fits(rect, others, breakpoint)) return rect
    }
  }
}

const readingOrder = (a: Item, b: Item) => a.rect.y - b.rect.y || a.rect.x - b.rect.x || a.id.localeCompare(b.id)

/**
 * Deterministic compact geometry from wide placements: widgets in wide
 * reading order, width halved (within compact limits), each placed at the
 * first free row near its halved column.
 */
export function deriveCompact(items: readonly { id: string; wide: Rect; limits: Limits }[]): Map<string, Rect> {
  const placed: Item[] = []
  const result = new Map<string, Rect>()
  const ordered = [...items].sort((a, b) => readingOrder({ id: a.id, rect: a.wide }, { id: b.id, rect: b.wide }))
  for (const item of ordered) {
    const w = clamp(Math.ceil(item.wide.w / 2), item.limits.minW, item.limits.maxW)
    const h = clamp(item.wide.h, 1, MAX_HEIGHT)
    const rect = firstFree(placed, w, h, 'compact', 0, Math.floor(item.wide.x / 2))
      ?? { x: 0, y: placed.reduce((bottom, p) => Math.max(bottom, p.rect.y + p.rect.h), 0), w, h }
    placed.push({ id: item.id, rect })
    result.set(item.id, rect)
  }
  return result
}

/** Geometry of every widget at a breakpoint, deriving compact if unsaved. */
export function placementsAt(widgets: readonly LayoutWidget[], breakpoint: Breakpoint, limitsOf: (typeId: string, breakpoint: Breakpoint) => Limits): Item[] {
  if (breakpoint === 'wide' || widgets.every(widget => widget.placements.compact)) {
    return widgets.map(widget => ({ id: widget.id, rect: breakpoint === 'wide' ? widget.placements.wide : widget.placements.compact! }))
  }
  const derived = deriveCompact(widgets.map(widget => ({
    id: widget.id, wide: widget.placements.wide, limits: limitsOf(widget.typeId, 'compact'),
  })))
  return widgets.map(widget => ({ id: widget.id, rect: derived.get(widget.id)! }))
}

/**
 * Before the first compact edit, store the derived compact geometry for every
 * widget (compact placements are all-or-none) so later wide edits never move
 * the compact arrangement.
 */
export function materializeCompact(widgets: LayoutWidget[], limitsOf: (typeId: string, breakpoint: Breakpoint) => Limits): LayoutWidget[] {
  if (widgets.every(widget => widget.placements.compact)) return widgets
  const items = placementsAt(widgets, 'compact', limitsOf)
  return widgets.map((widget, index) => ({ ...widget, placements: { ...widget.placements, compact: items[index].rect } }))
}

/** Single-column order for very narrow widths: pinned first, then reading order. */
export function stackOrder(widgets: readonly LayoutWidget[], items: readonly Item[]): string[] {
  const rects = new Map(items.map(item => [item.id, item]))
  const pinned = new Map(widgets.map(widget => [widget.id, widget.pinned]))
  return [...items].sort((a, b) => Number(pinned.get(b.id)) - Number(pinned.get(a.id))
    || readingOrder(rects.get(a.id)!, rects.get(b.id)!)).map(item => item.id)
}

export function breakpointFor(widthPx: number): Breakpoint | 'stacked' {
  if (widthPx >= 900) return 'wide'
  if (widthPx >= 520) return 'compact'
  return 'stacked'
}

/** Lowest occupied row, for sizing the grid's editable area. */
export const bottomRow = (items: readonly Item[]) => items.reduce((bottom, item) => Math.max(bottom, item.rect.y + item.rect.h), 0)

// Pure board geometry (owner: Agent I): snapping, sizes, containers, layout
// of new cards, keyboard steps and zoom. Tested in src/test/boards.test.ts.
import { isContainerKind, type Item, type ItemChange, type ItemKind, type Viewport } from './contracts'

export const GRID = 16
export const MIN_ZOOM = 0.25
export const MAX_ZOOM = 2
export const LIMITS = { minWidth: 48, minHeight: 32, maxSize: 4000, maxCoordinate: 1_000_000 }

export type Rect = { x: number; y: number; width: number; height: number }
export type Placed = Rect & { id: string; kind: ItemKind; parentItemId: string | null; z: number; revision: number }

export const snap = (value: number, grid = GRID) => Math.round(value / grid) * grid

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))

/** A rect on the grid and within the stored bounds. */
export function snapRect(rect: Rect, enabled = true): Rect {
  const round = enabled ? snap : Math.round
  return {
    x: clamp(round(rect.x), -LIMITS.maxCoordinate, LIMITS.maxCoordinate),
    y: clamp(round(rect.y), -LIMITS.maxCoordinate, LIMITS.maxCoordinate),
    width: clamp(round(rect.width), LIMITS.minWidth, LIMITS.maxSize),
    height: clamp(round(rect.height), LIMITS.minHeight, LIMITS.maxSize),
  }
}

const sizes: Record<ItemKind, { width: number; height: number }> = {
  task: { width: 272, height: 64 },
  note: { width: 288, height: 176 },
  milestone: { width: 272, height: 80 },
  resource: { width: 288, height: 112 },
  attachment: { width: 288, height: 224 },
  board: { width: 272, height: 64 },
  project: { width: 288, height: 128 },
  inbox_item: { width: 272, height: 96 },
  learning_topic: { width: 288, height: 112 },
  explore_item: { width: 272, height: 96 },
  collection: { width: 272, height: 80 },
  code: { width: 400, height: 224 },
  table: { width: 416, height: 208 },
  shape: { width: 192, height: 64 },
  column: { width: 288, height: 400 },
  group: { width: 480, height: 320 },
  label: { width: 288, height: 64 },
  decision_log: { width: 352, height: 272 },
}

export const defaultSize = (kind: ItemKind) => sizes[kind]

export const contains = (outer: Rect, x: number, y: number) =>
  x >= outer.x && x <= outer.x + outer.width && y >= outer.y && y <= outer.y + outer.height

const overlaps = (a: Rect, b: Rect) =>
  a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y

/**
 * The container a card dropped at `rect` belongs to: the topmost group or
 * column holding its centre. Containers never nest, so they have none.
 */
export function containerAt(items: readonly Placed[], kind: ItemKind, rect: Rect, exclude: ReadonlySet<string> = new Set()): string | null {
  if (isContainerKind(kind)) return null
  const cx = rect.x + rect.width / 2
  const cy = rect.y + rect.height / 2
  let best: Placed | undefined
  for (const item of items) {
    if (!isContainerKind(item.kind) || exclude.has(item.id) || !contains(item, cx, cy)) continue
    if (!best || item.z > best.z) best = item
  }
  return best?.id ?? null
}

/** Members of each container, for moving a container with its cards. */
export function membersOf(items: readonly Placed[]): Map<string, string[]> {
  const members = new Map<string, string[]>()
  for (const item of items) {
    if (!item.parentItemId) continue
    const list = members.get(item.parentItemId) ?? []
    list.push(item.id)
    members.set(item.parentItemId, list)
  }
  return members
}

/**
 * Applies a drag: each moved container carries its members by the same
 * delta (unless a member is itself being dragged). Returns new positions.
 */
export function dragPositions(items: readonly Placed[], moved: ReadonlyMap<string, { x: number; y: number }>): Map<string, { x: number; y: number }> {
  const byId = new Map(items.map(item => [item.id, item]))
  const members = membersOf(items)
  const result = new Map<string, { x: number; y: number }>()
  for (const [id, position] of moved) {
    const item = byId.get(id)
    if (!item) continue
    result.set(id, position)
    const dx = position.x - item.x
    const dy = position.y - item.y
    for (const member of members.get(id) ?? []) {
      const child = byId.get(member)
      if (!child || moved.has(member)) continue
      result.set(member, { x: child.x + dx, y: child.y + dy })
    }
  }
  return result
}

/**
 * The batch for a finished gesture: changed geometry and, for dragged cards,
 * the container their centre landed in. Unchanged items are left out.
 */
export function commitChanges(items: readonly Placed[], next: ReadonlyMap<string, Rect>, dragged: ReadonlySet<string> = new Set(), snapping = true): ItemChange[] {
  const byId = new Map(items.map(item => [item.id, item]))
  const moving = new Set(next.keys())
  const changes: ItemChange[] = []
  for (const [id, raw] of next) {
    const item = byId.get(id)
    if (!item) continue
    const rect = snapRect(raw, snapping)
    const change: ItemChange = { id, expectedRevision: item.revision }
    if (rect.x !== item.x) change.x = rect.x
    if (rect.y !== item.y) change.y = rect.y
    if (rect.width !== item.width) change.width = rect.width
    if (rect.height !== item.height) change.height = rect.height
    if (dragged.has(id)) {
      // Members carried by their container keep it; others pick a new one.
      const carried = item.parentItemId !== null && moving.has(item.parentItemId)
      const parent = carried ? item.parentItemId : containerAt(items, item.kind, rect, moving)
      if (parent !== item.parentItemId) change.parentItemId = parent
    }
    if (Object.keys(change).length > 2) changes.push(change)
  }
  return changes
}

/** A free spot for a new card near `origin`, scanning right then down. */
export function freeSpot(items: readonly Rect[], size: { width: number; height: number }, origin: { x: number; y: number }): { x: number; y: number } {
  const start = { x: snap(origin.x), y: snap(origin.y) }
  for (let row = 0; row < 60; row++) {
    for (let column = 0; column < 12; column++) {
      const spot = { x: snap(start.x + column * (size.width + GRID * 2)), y: snap(start.y + row * GRID * 4), ...size }
      if (!items.some(item => overlaps(spot, item))) return { x: spot.x, y: spot.y }
    }
  }
  return start
}

/** The board point at the centre of a visible canvas of `width × height`. */
export const viewCenter = (viewport: Viewport, width: number, height: number) => ({
  x: (width / 2 - viewport.x) / viewport.zoom,
  y: (height / 2 - viewport.y) / viewport.zoom,
})

export function zoomAt(view: Viewport, x: number, y: number, factor: number): Viewport {
  const zoom = clamp(view.zoom * factor, MIN_ZOOM, MAX_ZOOM)
  const scale = zoom / view.zoom
  return { zoom, x: x - (x - view.x) * scale, y: y - (y - view.y) * scale }
}

/** A viewport showing every rect inside `width × height` with padding. */
export function fitView(rects: readonly Rect[], width: number, height: number, padding = 48): Viewport {
  if (rects.length === 0 || width <= 0 || height <= 0) return { x: padding, y: padding, zoom: 1 }
  const left = Math.min(...rects.map(rect => rect.x))
  const top = Math.min(...rects.map(rect => rect.y))
  const right = Math.max(...rects.map(rect => rect.x + rect.width))
  const bottom = Math.max(...rects.map(rect => rect.y + rect.height))
  const zoom = clamp(Math.min((width - padding * 2) / (right - left), (height - padding * 2) / (bottom - top)), MIN_ZOOM, 1)
  return {
    zoom,
    x: (width - (right - left) * zoom) / 2 - left * zoom,
    y: (height - (bottom - top) * zoom) / 2 - top * zoom,
  }
}

const arrows: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1],
}

/** Keyboard move: one grid step, four with Shift. Undefined for other keys. */
export function arrowStep(key: string, shift: boolean): { dx: number; dy: number } | undefined {
  const direction = arrows[key]
  if (!direction) return
  const factor = shift ? 4 : 1
  return { dx: direction[0] * GRID * factor, dy: direction[1] * GRID * factor }
}

/** Reading order for the list alternative: containers before members, then top-to-bottom, left-to-right. */
export function readingOrder<T extends Placed>(items: readonly T[]): T[] {
  const byId = new Map(items.map(item => [item.id, item]))
  const anchor = (item: T) => (item.parentItemId && byId.get(item.parentItemId)) || item
  return [...items].sort((a, b) => {
    const pa = anchor(a)
    const pb = anchor(b)
    if (pa !== pb) return pa.y - pb.y || pa.x - pb.x || pa.id.localeCompare(pb.id)
    if (a === pa) return -1
    if (b === pb) return 1
    return a.y - b.y || a.x - b.x || a.id.localeCompare(b.id)
  })
}

/** z for bringing to front or sending to back. */
export function stackZ(items: readonly { z: number }[], front: boolean): number {
  if (items.length === 0) return 0
  const zs = items.map(item => item.z)
  return front ? Math.max(...zs) + 1 : Math.min(...zs) - 1
}

/** A group frame around rects, padded and on the grid. */
export function frameAround(rects: readonly Rect[], padding = GRID * 2): Rect | undefined {
  if (rects.length === 0) return
  const left = Math.min(...rects.map(rect => rect.x)) - padding
  const top = Math.min(...rects.map(rect => rect.y)) - padding * 2
  const right = Math.max(...rects.map(rect => rect.x + rect.width)) + padding
  const bottom = Math.max(...rects.map(rect => rect.y + rect.height)) + padding
  return snapRect({ x: left, y: top, width: right - left, height: bottom - top })
}

export const placed = (item: Item): Placed => ({
  id: item.id, kind: item.kind, parentItemId: item.parentItemId, x: item.x, y: item.y,
  width: item.width, height: item.height, z: item.z, revision: item.revision,
})

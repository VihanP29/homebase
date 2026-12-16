export type Placement = { i: string; x: number; y: number; w: number; h: number }
export const columns = 12

export function seedGrid(): Placement[] {
  return Array.from({ length: 12 }, (_, index) => ({
    i: String(index + 1), x: index % 3 * 4, y: Math.floor(index / 3) * 3, w: 4, h: 3,
  }))
}

export function validGrid(items: readonly Placement[]): boolean {
  const ids = new Set(items.map(item => item.i))
  return items.length === 12 && ids.size === 12 && items.every((item, index) =>
    /^([1-9]|1[0-2])$/.test(item.i) && [item.x, item.y, item.w, item.h].every(Number.isInteger)
    && item.x >= 0 && item.y >= 0 && item.y <= 100
    && item.w >= 2 && item.h >= 2 && item.h <= 8 && item.x + item.w <= columns
    && !items.slice(index + 1).some(other =>
      item.x < other.x + other.w && item.x + item.w > other.x
      && item.y < other.y + other.h && item.y + item.h > other.y))
}

export type BoardCard = { id: string; x: number; y: number; width: number; height: number; target: number; group?: string }
export type Viewport = { x: number; y: number; zoom: number }
export const initialViewport: Viewport = { x: 20, y: 24, zoom: 0.8 }

export function seedBoard(size: number): BoardCard[] {
  return Array.from({ length: size }, (_, index) => ({
    id: String(index + 1), x: index % 10 * 220, y: Math.floor(index / 10) * 140,
    width: 192, height: 110, target: index % 15 + 1,
  }))
}

export function groupPlacements(cards: BoardCard[], first: string, second: string): BoardCard[] {
  const a = cards.find(card => card.id === first)
  const b = cards.find(card => card.id === second)
  if (!a || !b || a.id === b.id) return cards
  const group = a.group ?? b.group ?? crypto.randomUUID()
  return cards.map(card =>
    card.id === first || card.id === second || (b.group && card.group === b.group)
      ? { ...card, group }
      : card)
}

export function movePlacement(cards: BoardCard[], id: string, x: number, y: number): BoardCard[] {
  const origin = cards.find(card => card.id === id)
  if (!origin || (origin.x === x && origin.y === y)) return cards
  const dx = x - origin.x
  const dy = y - origin.y
  return cards.map(card => card.id === id || (origin.group && card.group === origin.group)
    ? { ...card, x: card.x + dx, y: card.y + dy }
    : card)
}

export function zoomAt(view: Viewport, x: number, y: number, factor: number): Viewport {
  const zoom = Math.max(.25, Math.min(2, view.zoom * factor))
  const scale = zoom / view.zoom
  return { zoom, x: x - (x - view.x) * scale, y: y - (y - view.y) * scale }
}

export function loadFixture<T>(key: string, fallback: T, validate: (value: unknown) => boolean): T {
  try {
    const raw = localStorage.getItem(key)
    if (!raw) return fallback
    const parsed: unknown = JSON.parse(raw)
    return validate(parsed) ? parsed as T : fallback
  } catch {
    return fallback
  }
}

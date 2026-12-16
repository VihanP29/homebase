import { isId, isRevision, nullable, object } from '../../lib/contracts'
import { command } from '../../lib/native'

/** Wire contract for `get_layout`, `save_layout`, `reset_layout`, `get_navigation`, `save_navigation`. */
export type Rect = { x: number; y: number; w: number; h: number }
export type Breakpoint = 'wide' | 'compact'
export type Placements = { wide: Rect; compact: Rect | null }
export type LayoutWidget = {
  id: string; typeId: string; configVersion: number; config: Record<string, unknown>
  collapsed: boolean; pinned: boolean; placements: Placements
}
export type Layout = { id: string; name: string; revision: number; widgets: LayoutWidget[] }
export type LayoutDraft = { layoutId: string; expectedRevision: number; widgets: LayoutWidget[] }
export type LayoutReset = { layoutId: string; expectedRevision: number }
export type NavigationItem = { key: string; hidden: boolean }
export type Navigation = { items: NavigationItem[] }

const cell = (value: unknown): value is number => typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 400

export function isRect(value: unknown): value is Rect {
  return object(value) && Object.keys(value).length === 4
    && cell(value.x) && cell(value.y) && cell(value.w) && cell(value.h) && value.w >= 1 && value.h >= 1
}

function isPlacements(value: unknown): value is Placements {
  return object(value) && Object.keys(value).length === 2 && isRect(value.wide) && nullable(isRect)(value.compact)
}

export function isLayoutWidget(value: unknown): value is LayoutWidget {
  return object(value) && Object.keys(value).length === 7 && isId(value.id)
    && typeof value.typeId === 'string' && /^[a-z][a-z0-9-]{0,63}$/.test(value.typeId)
    && typeof value.configVersion === 'number' && Number.isInteger(value.configVersion) && value.configVersion >= 0
    && object(value.config) && typeof value.collapsed === 'boolean' && typeof value.pinned === 'boolean'
    && isPlacements(value.placements)
}

export function isLayout(value: unknown): value is Layout {
  return object(value) && Object.keys(value).length === 4 && isId(value.id)
    && typeof value.name === 'string' && isRevision(value.revision)
    && Array.isArray(value.widgets) && value.widgets.every(isLayoutWidget)
}

export function isNavigation(value: unknown): value is Navigation {
  return object(value) && Object.keys(value).length === 1 && Array.isArray(value.items)
    && value.items.every(item => object(item) && Object.keys(item).length === 2
      && typeof item.key === 'string' && typeof item.hidden === 'boolean')
}

export const layoutClient = {
  read: () => command<Layout>('get_layout', undefined, isLayout),
  save: (draft: LayoutDraft) => command<Layout>('save_layout', { draft }, isLayout),
  reset: (reset: LayoutReset) => command<Layout>('reset_layout', { reset }, isLayout),
  navigation: () => command<Navigation>('get_navigation', undefined, isNavigation),
  saveNavigation: (navigation: Navigation) => command<Navigation>('save_navigation', { navigation }, isNavigation),
}

import type { CommandError } from '../../lib/contracts'
import type { Breakpoint, Layout, LayoutDraft, LayoutWidget, Rect } from './contract'
import { firstFree, materializeCompact, placementsAt, type Limits } from './geometry'

/**
 * Customize-mode state (ADR-020). The draft survives every gesture and a
 * failed save; Done commits it with the base revision, Cancel restores the
 * saved layout. Pure, so it is unit tested and kept in a module store.
 */
export type Editor =
  | { mode: 'view' }
  | { mode: 'edit'; base: Layout; widgets: LayoutWidget[]; saving: boolean; error: CommandError | null }

export type EditorAction =
  | { type: 'begin'; layout: Layout }
  | { type: 'change'; widgets: LayoutWidget[] }
  | { type: 'save-start' }
  | { type: 'save-failed'; error: CommandError }
  | { type: 'saved' }
  | { type: 'rebase'; layout: Layout }
  | { type: 'cancel' }

export const viewMode: Editor = { mode: 'view' }

export function editorReducer(state: Editor, action: EditorAction): Editor {
  switch (action.type) {
    case 'begin':
      return state.mode === 'edit' ? state
        : { mode: 'edit', base: action.layout, widgets: action.layout.widgets, saving: false, error: null }
    case 'change':
      return state.mode === 'edit' && !state.saving ? { ...state, widgets: action.widgets, error: null } : state
    case 'save-start':
      return state.mode === 'edit' ? { ...state, saving: true, error: null } : state
    case 'save-failed':
      // Keep every edit so the user can retry or resolve the conflict.
      return state.mode === 'edit' ? { ...state, saving: false, error: action.error } : state
    case 'rebase':
      // Explicitly accept a newer saved revision as the base, keeping the draft.
      return state.mode === 'edit' ? { ...state, base: action.layout, error: null } : state
    case 'saved':
    case 'cancel':
      return viewMode
  }
}

export function isDirty(state: Editor): boolean {
  return state.mode === 'edit' && JSON.stringify(state.widgets) !== JSON.stringify(state.base.widgets)
}

export function toDraft(state: Extract<Editor, { mode: 'edit' }>): LayoutDraft {
  return { layoutId: state.base.id, expectedRevision: state.base.revision, widgets: state.widgets }
}

/** Minimal external store so the draft survives leaving and reopening Home. */
export function createEditorStore() {
  let state: Editor = viewMode
  const listeners = new Set<() => void>()
  return {
    get: () => state,
    dispatch(action: EditorAction) {
      const next = editorReducer(state, action)
      if (next === state) return
      state = next
      for (const listener of listeners) listener()
    },
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    },
  }
}

// ---- Draft operations (pure) ----

export type LimitsOf = (typeId: string, breakpoint: Breakpoint) => Limits
export type SizeOf = (typeId: string, breakpoint: Breakpoint) => { w: number; h: number }

export function setRect(widgets: LayoutWidget[], id: string, breakpoint: Breakpoint, rect: Rect, limitsOf: LimitsOf): LayoutWidget[] {
  const base = breakpoint === 'compact' ? materializeCompact(widgets, limitsOf) : widgets
  return base.map(widget => widget.id === id ? { ...widget, placements: { ...widget.placements, [breakpoint]: rect } } : widget)
}

export function updateWidget(widgets: LayoutWidget[], id: string, patch: Partial<Pick<LayoutWidget, 'config' | 'configVersion' | 'collapsed' | 'pinned'>>): LayoutWidget[] {
  return widgets.map(widget => widget.id === id ? { ...widget, ...patch } : widget)
}

/** Removes an instance only; domain records it displays are untouched. */
export function removeWidget(widgets: LayoutWidget[], id: string): LayoutWidget[] {
  return widgets.filter(widget => widget.id !== id)
}

/**
 * Inserts a widget at the first free slot of each stored breakpoint. Returns
 * undefined when the grid has no room.
 */
export function addWidget(widgets: LayoutWidget[], widget: Omit<LayoutWidget, 'placements'>, sizeOf: SizeOf, limitsOf: LimitsOf, near?: LayoutWidget): LayoutWidget[] | undefined {
  const wideSize = sizeOf(widget.typeId, 'wide')
  const wideItems = placementsAt(widgets, 'wide', limitsOf)
  const wide = firstFree(wideItems, near?.placements.wide.w ?? wideSize.w, near?.placements.wide.h ?? wideSize.h, 'wide', near?.placements.wide.y ?? 0, near?.placements.wide.x ?? 0)
  if (!wide) return
  let compact: Rect | null = null
  if (widgets.length > 0 && widgets.every(item => item.placements.compact)) {
    const size = near?.placements.compact ?? sizeOf(widget.typeId, 'compact')
    const found = firstFree(placementsAt(widgets, 'compact', limitsOf), size.w, size.h, 'compact', near?.placements.compact?.y ?? 0)
    if (!found) return
    compact = found
  }
  return [...widgets, { ...widget, placements: { wide, compact } }]
}

/** Copies an instance's configuration into a new instance beside it. */
export function duplicateWidget(widgets: LayoutWidget[], id: string, newId: string, sizeOf: SizeOf, limitsOf: LimitsOf): LayoutWidget[] | undefined {
  const source = widgets.find(widget => widget.id === id)
  if (!source) return
  return addWidget(widgets, {
    id: newId, typeId: source.typeId, configVersion: source.configVersion,
    config: structuredClone(source.config), collapsed: false, pinned: false,
  }, sizeOf, limitsOf, source)
}

import { useRef, type CSSProperties, type KeyboardEvent, type PointerEvent } from 'react'
import { Button } from '../../components/ui'
import { loadWidget, widgetType, type WidgetConfig } from '../../widgets/catalog'
import { WidgetBody } from '../../widgets/WidgetHost'
import type { Breakpoint, LayoutWidget, Rect } from './contract'
import { Menu } from './Dialog'
import { setRect, type LimitsOf } from './draft'
import {
  bottomRow, cellWidth, GAP_PX, keyboardMove, keyboardResize, moveTo, placementsAt, resizeTo, ROW_PX, snap, stackOrder,
  type Item,
} from './geometry'

export type GridMode = Breakpoint | 'stacked'

export type WidgetActions = {
  /** Applies a change: staged in the draft while customizing, saved otherwise. */
  apply: (widgets: LayoutWidget[], message?: string) => void
  configure: (id: string) => void
  duplicate: (id: string) => void
  remove: (id: string) => void
  announce: (message: string) => void
}

const workspaceLabels = { tasks: 'Tasks', inbox: 'Inbox', notes: 'Notes', settings: 'Settings', planner: 'Planner', calendar: 'Calendar', projects: 'Projects', boards: 'Boards', library: 'Library', learning: 'Learning', explore: 'Explore', 'free-time': 'Free Time', journal: 'Journal', timeline: 'Timeline', 'weekly-reset': 'Weekly Reset', goals: 'Goals', finances: 'Finances', shopping: 'Shopping', weather: 'Weather', utilities: 'Utilities' } as const

type Gesture = { pointer: number; id: string; resize: boolean; x: number; y: number; origin: Rect; start: LayoutWidget[]; last?: Rect }

export function DashboardGrid({ widgets, mode, editing, busy, limitsOf, actions }: {
  widgets: LayoutWidget[]; mode: GridMode; editing: boolean; busy: boolean; limitsOf: LimitsOf; actions: WidgetActions
}) {
  const grid = useRef<HTMLDivElement>(null)
  const gesture = useRef<Gesture | null>(null)
  const breakpoint: Breakpoint = mode === 'wide' ? 'wide' : 'compact'
  const items = placementsAt(widgets, breakpoint, limitsOf)
  const rects = new Map(items.map(item => [item.id, item.rect]))
  const arrangeable = editing && mode !== 'stacked' && !busy
  const titleOf = (widget: LayoutWidget) => loadWidget(widget.typeId, widget.configVersion, widget.config)?.config.title ?? 'Unavailable widget'
  const others = (id: string, from: Item[]) => from.filter(item => item.id !== id)

  function begin(event: PointerEvent<HTMLElement>, widget: LayoutWidget, resize: boolean) {
    if (!arrangeable || widget.pinned || event.button !== 0) return
    const target = event.target as HTMLElement
    if (!resize && target.closest('button, a, input, select') && !target.closest('.home-handle')) return
    event.preventDefault()
    event.currentTarget.setPointerCapture(event.pointerId)
    gesture.current = { pointer: event.pointerId, id: widget.id, resize, x: event.clientX, y: event.clientY, origin: rects.get(widget.id)!, start: widgets }
  }

  function move(event: PointerEvent<HTMLElement>) {
    const current = gesture.current
    if (!current || current.pointer !== event.pointerId || !grid.current) return
    const column = cellWidth(grid.current.clientWidth, breakpoint)
    const dx = snap(event.clientX - current.x, column)
    const dy = snap(event.clientY - current.y, ROW_PX)
    const before = others(current.id, placementsAt(current.start, breakpoint, limitsOf))
    const widget = current.start.find(item => item.id === current.id)!
    const next = current.resize
      ? resizeTo(current.origin, dx, dy, limitsOf(widget.typeId, breakpoint), before, current.id, breakpoint)
      : moveTo(current.origin, dx, dy, before, current.id, breakpoint)
    if (!next || (current.last && JSON.stringify(current.last) === JSON.stringify(next))) return
    current.last = next
    actions.apply(setRect(current.start, current.id, breakpoint, next, limitsOf))
  }

  function end(event: PointerEvent<HTMLElement>) {
    const current = gesture.current
    if (!current || current.pointer !== event.pointerId) return
    gesture.current = null
    const widget = current.start.find(item => item.id === current.id)!
    if (current.last) actions.announce(describe(titleOf(widget), current.last, current.resize))
  }

  function keyboard(event: KeyboardEvent, widget: LayoutWidget) {
    const dx = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0
    const dy = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0
    if (!dx && !dy) return
    event.preventDefault()
    const title = titleOf(widget)
    if (!arrangeable) return actions.announce(mode === 'stacked' ? 'Widen the window to arrange widgets.' : 'Saving. Try again in a moment.')
    if (widget.pinned) return actions.announce(`${title} is pinned. Unpin it to move or resize.`)
    const origin = rects.get(widget.id)!
    const rest = others(widget.id, items)
    const step = event.shiftKey
      ? keyboardResize(origin, dx, dy, limitsOf(widget.typeId, breakpoint), rest, widget.id, breakpoint)
      : keyboardMove(origin, dx, dy, rest, widget.id, breakpoint)
    if (!step.ok) {
      return actions.announce(step.reason === 'limit' ? `${title} is at its ${dx + dy < 0 ? 'smallest' : 'largest'} size.`
        : step.reason === 'edge' ? `${title} is at the edge of the grid.` : `Another widget is in the way.`)
    }
    actions.apply(setRect(widgets, widget.id, breakpoint, step.rect, limitsOf), describe(title, step.rect, event.shiftKey))
  }

  const ordered = mode === 'stacked' ? stackOrder(widgets, items).map(id => widgets.find(widget => widget.id === id)!) : widgets
  const rows = bottomRow(items) + (arrangeable ? 6 : 0)
  const style: CSSProperties | undefined = mode === 'stacked' ? undefined
    : { gridTemplateColumns: `repeat(${breakpoint === 'wide' ? 12 : 6}, minmax(0, 1fr))`, minHeight: rows * (ROW_PX + GAP_PX) - GAP_PX }

  return <div ref={grid} className={`home-grid-area ${mode}${arrangeable ? ' arranging' : ''}`} style={style}>
    {ordered.map(widget => {
      const rect = rects.get(widget.id)!
      const loaded = loadWidget(widget.typeId, widget.configVersion, widget.config)
      const type = widgetType(widget.typeId)
      const title = loaded?.config.title ?? 'Unavailable widget'
      const place: CSSProperties | undefined = mode === 'stacked' ? undefined
        : { gridColumn: `${rect.x + 1} / span ${rect.w}`, gridRow: `${rect.y + 1} / span ${rect.h}` }
      const change = (patch: Partial<LayoutWidget>, message?: string) =>
        actions.apply(widgets.map(item => item.id === widget.id ? { ...item, ...patch } : item), message)
      const onConfigChange = loaded && ((config: WidgetConfig) => change({ config, configVersion: loaded.type.version }))
      return <article key={widget.id} style={place} aria-label={title}
        className={`home-widget${widget.collapsed ? ' collapsed' : ''}${widget.pinned ? ' pinned' : ''}${editing ? ' editing' : ''}`}
        data-widget={widget.id} data-widget-type={widget.typeId}>
        <header className="home-widget-header" onPointerDown={event => begin(event, widget, false)}
          onPointerMove={move} onPointerUp={end} onLostPointerCapture={end}>
          {editing && <button type="button" className="button home-icon home-handle" aria-describedby="home-arrange-help"
            aria-label={`Arrange ${title}. Column ${rect.x + 1}, row ${rect.y + 1}, ${rect.w} by ${rect.h}${widget.pinned ? ', pinned' : ''}`}
            onKeyDown={event => keyboard(event, widget)} disabled={busy}>⠿</button>}
          <span className="home-glyph" aria-hidden="true">{type?.glyph ?? '?'}</span>
          <h2>{title}</h2>
          {widget.pinned && <span className="chip" title="Pinned widgets stay in place and lead the single-column order">Pinned</span>}
          <span className="home-widget-tools">
            {!editing && type?.workspace && <a className="home-open muted small" href={`#${type.workspace}`}>Open</a>}
            <Button className="home-icon" aria-expanded={!widget.collapsed} disabled={busy}
              aria-label={`${widget.collapsed ? 'Expand' : 'Collapse'} ${title}`}
              onClick={() => change({ collapsed: !widget.collapsed }, `${title} ${widget.collapsed ? 'expanded' : 'collapsed'}.`)}>
              {widget.collapsed ? '▸' : '▾'}</Button>
            <Menu label={`${title} actions`}>{close => <>
              {loaded && <button type="button" onClick={() => { close(); actions.configure(widget.id) }}>Configure…</button>}
              {editing && <button type="button" disabled={busy} onClick={() => { close(); actions.duplicate(widget.id) }}>Duplicate</button>}
              {editing && <button type="button" disabled={busy} onClick={() => {
                close(); change({ pinned: !widget.pinned }, `${title} ${widget.pinned ? 'unpinned' : 'pinned'}.`)
              }}>{widget.pinned ? 'Unpin' : 'Pin in place'}</button>}
              {type?.workspace && <a href={`#${type.workspace}`} onClick={close}>Open {workspaceLabels[type.workspace]}</a>}
              {editing && <button type="button" className="danger-text" disabled={busy} onClick={() => { close(); actions.remove(widget.id) }}>
                Remove widget</button>}
            </>}</Menu>
          </span>
        </header>
        {!widget.collapsed && <div className="home-widget-body" inert={editing || undefined}>
          <WidgetBody loaded={loaded} onConfigChange={onConfigChange} />
        </div>}
        {arrangeable && !widget.pinned && !widget.collapsed && <span className="home-resize" aria-hidden="true"
          title="Drag to resize" onPointerDown={event => begin(event, widget, true)} onPointerMove={move}
          onPointerUp={end} onLostPointerCapture={end} />}
      </article>
    })}
  </div>
}

function describe(title: string, rect: Rect, resized: boolean): string {
  return resized ? `${title} resized to ${rect.w} columns by ${rect.h} rows.`
    : `${title} moved to column ${rect.x + 1}, row ${rect.y + 1}.`
}

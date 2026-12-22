import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { loadWidget, widgetType, type RegisteredWidget } from '../../widgets/catalog'
import type { Breakpoint, LayoutWidget } from './contract'
import { ConfigureDialogBody } from './ConfigureDialog'
import { DashboardGrid, type GridMode, type WidgetActions } from './DashboardGrid'
import { ConfirmDialog, Dialog } from './Dialog'
import { addWidget, duplicateWidget, isDirty, removeWidget, toDraft, updateWidget, type LimitsOf, type SizeOf } from './draft'
import { breakpointFor, defaultRect, limitsFor } from './geometry'
import { useLayout, useResetLayout, useSaveLayout } from './query'
import { editor, useEditor } from './store'
import { WidgetPicker } from './WidgetPicker'
import './home.css'

const limitsOf: LimitsOf = (typeId, breakpoint) => limitsFor(widgetType(typeId)?.size, breakpoint)
const sizeOf: SizeOf = (typeId, breakpoint: Breakpoint) => defaultRect(widgetType(typeId)?.size, breakpoint)

type Modal = { kind: 'configure'; id: string } | { kind: 'reset' } | { kind: 'leave'; href: string }

/**
 * Measures Home's full width (picker included) so opening the picker never
 * switches the breakpoint being edited.
 */
function useGridMode() {
  const ref = useRef<HTMLDivElement>(null)
  const [mode, setMode] = useState<GridMode>('wide')
  useEffect(() => {
    const node = ref.current
    if (!node) return
    const update = () => setMode(breakpointFor(node.clientWidth))
    update()
    const observer = new ResizeObserver(update)
    observer.observe(node)
    return () => observer.disconnect()
  }, [])
  return [ref, mode] as const
}

export default function HomePage({ heading = 'Home', viewActions }: { heading?: string; viewActions?: ReactNode }) {
  const query = useLayout()
  const state = useEditor()
  const save = useSaveLayout()
  const reset = useResetLayout()
  const [area, mode] = useGridMode()
  const [message, setMessage] = useState('')
  const [modal, setModal] = useState<Modal | null>(null)
  const [picker, setPicker] = useState(true)
  const [viewError, setViewError] = useState<CommandError | null>(null)
  const layout = query.data
  const editing = state.mode === 'edit'
  const dirty = isDirty(state)
  const widgets = state.mode === 'edit' ? state.widgets : layout?.widgets ?? []
  const busy = save.isPending || reset.isPending
  const today = new Date().toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })

  // Ask before leaving Home with unsaved layout changes. Programmatic
  // navigation (e.g. the command palette) keeps the draft in the store.
  useEffect(() => {
    if (!dirty) return
    const click = (event: MouseEvent) => {
      const link = (event.target as Element | null)?.closest?.('a[href^="#"]')
      const href = link?.getAttribute('href')
      if (!href || href === '#home' || href.startsWith('#home/')) return
      event.preventDefault()
      event.stopPropagation()
      setModal({ kind: 'leave', href })
    }
    const unload = (event: BeforeUnloadEvent) => { event.preventDefault() }
    document.addEventListener('click', click, true)
    window.addEventListener('beforeunload', unload)
    return () => { document.removeEventListener('click', click, true); window.removeEventListener('beforeunload', unload) }
  }, [dirty])

  // Leaving Home with nothing changed simply ends Customize.
  useEffect(() => () => { if (!isDirty(editor.get())) editor.dispatch({ type: 'cancel' }) }, [])

  const announce = (text: string) => setMessage(previous => previous === text ? `${text} ` : text)
  const focusWidget = (id: string) => window.setTimeout(() =>
    document.querySelector<HTMLElement>(`[data-widget="${id}"] .home-handle`)?.focus(), 0)

  function apply(next: LayoutWidget[], text?: string) {
    if (state.mode === 'edit') {
      editor.dispatch({ type: 'change', widgets: next })
      if (text) announce(text)
      return
    }
    if (!layout || busy) return
    setViewError(null)
    save.mutate({ layoutId: layout.id, expectedRevision: layout.revision, widgets: next }, {
      onSuccess: () => { if (text) announce(text) },
      onError: error => setViewError(error),
    })
  }

  const titleOf = (widget: LayoutWidget) => loadWidget(widget.typeId, widget.configVersion, widget.config)?.config.title ?? 'Unavailable widget'

  const actions: WidgetActions = {
    apply,
    announce,
    configure: id => setModal({ kind: 'configure', id }),
    remove: id => {
      const widget = widgets.find(item => item.id === id)
      if (!widget) return
      apply(removeWidget(widgets, id), `${titleOf(widget)} removed from the dashboard. Its data is unchanged; Cancel restores the widget.`)
      document.querySelector<HTMLElement>('.home-toolbar .primary')?.focus()
    },
    duplicate: id => {
      const source = widgets.find(item => item.id === id)
      const newId = crypto.randomUUID()
      const next = duplicateWidget(widgets, id, newId, sizeOf, limitsOf)
      if (!source || !next) return announce('There is no room for a copy. Make space or remove a widget first.')
      apply(next, `Copy of ${titleOf(source)} added.`)
      focusWidget(newId)
    },
  }

  function add(type: RegisteredWidget) {
    const id = crypto.randomUUID()
    const next = addWidget(widgets, {
      id, typeId: type.id, configVersion: type.version, config: type.defaultConfig(), collapsed: false, pinned: false,
    }, sizeOf, limitsOf)
    if (!next) return announce('There is no room for another widget. Remove or shrink one first.')
    apply(next, `${type.title} added. Use its arrange handle to move it.`)
    focusWidget(id)
  }

  function begin(showPicker = false) {
    if (!layout) return
    setViewError(null)
    save.reset()
    if (showPicker) setPicker(true)
    editor.dispatch({ type: 'begin', layout })
  }

  function done() {
    if (state.mode !== 'edit') return
    if (!dirty) { editor.dispatch({ type: 'cancel' }); return }
    editor.dispatch({ type: 'save-start' })
    save.mutate(toDraft(state), {
      onSuccess: () => { editor.dispatch({ type: 'saved' }); announce('Layout saved.') },
      onError: error => editor.dispatch({ type: 'save-failed', error }),
    })
  }

  function cancel() {
    editor.dispatch({ type: 'cancel' })
    save.reset()
    announce(dirty ? 'Changes discarded. The saved layout is restored.' : 'Customize closed.')
  }

  async function replaceSaved() {
    const latest = await query.refetch()
    if (!latest.data) return
    editor.dispatch({ type: 'rebase', layout: latest.data })
    const current = editor.get()
    if (current.mode !== 'edit') return
    editor.dispatch({ type: 'save-start' })
    save.mutate(toDraft(current), {
      onSuccess: () => { editor.dispatch({ type: 'saved' }); announce('Layout saved over the newer version.') },
      onError: error => editor.dispatch({ type: 'save-failed', error }),
    })
  }

  function restoreDefault() {
    setModal(null)
    if (!layout) return
    reset.mutate({ layoutId: layout.id, expectedRevision: layout.revision }, {
      onSuccess: () => { editor.dispatch({ type: 'cancel' }); announce('Default layout restored. Your tasks and other data are unchanged.') },
      onError: error => setViewError(error),
    })
  }

  const configuring = modal?.kind === 'configure' ? widgets.find(widget => widget.id === modal.id) : undefined
  const configLoaded = configuring && loadWidget(configuring.typeId, configuring.configVersion, configuring.config)
  const stale = state.mode === 'edit' && layout && layout.revision > state.base.revision
  const saveError = state.mode === 'edit' ? state.error : null

  return <div ref={area} className={`home-page ${mode}${editing && picker ? ' with-picker' : ''}`}>
    <div className="home-main">
      <header className="page-header home-header">
        <div><h1 tabIndex={-1}>{heading}</h1><p className="muted">{today}</p></div>
        <div className="form-actions home-toolbar" role="toolbar" aria-label="Dashboard">
          {editing ? <>
            <span className="muted small" role="status">{dirty ? 'Unsaved changes' : 'Customizing'}</span>
            <Button aria-pressed={picker} onClick={() => setPicker(value => !value)}>Add widget</Button>
            <Button disabled={busy} onClick={() => setModal({ kind: 'reset' })}>Restore default…</Button>
            <Button disabled={busy} onClick={cancel}>Cancel</Button>
            <Button className="primary" disabled={busy} onClick={done}>{state.saving ? 'Saving…' : 'Done'}</Button>
          </> : <>
            <Button disabled={!layout || busy} onClick={() => begin()}>✎ Customize</Button>
            {viewActions}
          </>}
        </div>
      </header>
      <p className="visually-hidden" role="status" aria-live="polite">{message}</p>
      <p id="home-arrange-help" className="visually-hidden">Arrow keys move the widget. Shift and arrow keys resize it.</p>

      {stale && !saveError && <div className="notice home-notice"><p>The saved layout changed in another window. Done will ask before replacing it.</p></div>}
      {saveError && <ErrorNotice error={saveError}>
        <div className="form-actions">
          {saveError.code === 'conflict' ? <>
            <Button disabled={busy} onClick={() => void replaceSaved()}>Replace saved layout</Button>
            <Button disabled={busy} onClick={cancel}>Discard my changes</Button>
          </> : <Button disabled={busy} onClick={done}>Retry save</Button>}
          <span className="muted small">Your unsaved arrangement is kept.</span>
        </div>
      </ErrorNotice>}
      {viewError && <ErrorNotice error={viewError}><Button onClick={() => { setViewError(null); void query.refetch() }}>Dismiss</Button></ErrorNotice>}
      {editing && mode === 'stacked' && <p className="muted home-notice">Widen the window to move or resize widgets. You can still add, configure, collapse, pin or remove them here.</p>}

      <div className="home-area">
        {!layout && !editing ? query.error
          ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
          : <div className="home-skeleton" role="status" aria-label="Loading dashboard"><span /><span /><span /></div>
          : widgets.length === 0
            ? editing ? <Card className="empty-state"><p className="muted">The dashboard is empty. Add widgets from the panel, or restore the default layout.</p></Card>
              : <Card className="empty-home">
                <span className="empty-mark" aria-hidden="true">⌂</span>
                <h2>Your dashboard is empty</h2>
                <p className="muted">Add widgets for today’s tasks, deadlines, lists and links.</p>
                <Button className="primary" onClick={() => begin(true)}>Add widgets</Button>
              </Card>
            : <DashboardGrid widgets={widgets} mode={mode} editing={editing} busy={busy} limitsOf={limitsOf} actions={actions} />}
      </div>
    </div>

    {editing && picker && <WidgetPicker onAdd={add} disabled={busy} onClose={() => setPicker(false)} />}

    {modal?.kind === 'configure' && configuring && <Dialog title={`Configure ${configLoaded?.config.title ?? 'widget'}`} onClose={() => setModal(null)}>
      {configLoaded ? <ConfigureDialogBody loaded={configLoaded} onCancel={() => setModal(null)} onSave={config => {
        setModal(null)
        apply(updateWidget(widgets, configuring.id, { config, configVersion: configLoaded.type.version }), `${config.title} updated.`)
      }} /> : <p className="muted">This widget can’t be configured in this version.</p>}
    </Dialog>}
    {modal?.kind === 'reset' && <ConfirmDialog title="Restore the default layout?" danger confirm="Restore default"
      message="This replaces every widget and arrangement on Home with the default dashboard, including unsaved changes. Your tasks and other data are not affected."
      onConfirm={restoreDefault} onClose={() => setModal(null)} />}
    {modal?.kind === 'leave' && <ConfirmDialog title="Discard unsaved layout changes?" danger confirm="Discard and leave"
      message="You have layout changes that aren’t saved. Choose Done to keep them, or discard them and leave Home."
      onClose={() => setModal(null)} onConfirm={() => {
        const href = modal.href
        setModal(null)
        editor.dispatch({ type: 'cancel' })
        save.reset()
        location.hash = href
      }} />}
  </div>
}


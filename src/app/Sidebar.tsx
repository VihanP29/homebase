import { useState, type DragEvent } from 'react'
import { Button, ErrorNotice } from '../components/ui'
import { alwaysVisible, mergeNavigation, moveEntry } from '../features/home/navigation'
import { useLayoutEvents, useNavigation, useSaveNavigation } from '../features/home/query'
import '../features/home/home.css'
import { routes, type RouteId } from './routes'

type WorkspaceId = typeof routes[number]['id']
type Entry = { key: WorkspaceId; hidden: boolean }
const routeIds = routes.map(route => route.id)
const routeOf = (key: WorkspaceId) => routes.find(route => route.id === key)!

// Owner: Agent C (persisted navigation order).
export function Sidebar({ route, showGallery }: { route: RouteId; showGallery: boolean }) {
  // Mounted for the app's lifetime, so it also reconciles layout changes from other windows.
  useLayoutEvents()
  const query = useNavigation()
  const save = useSaveNavigation()
  const [draft, setDraft] = useState<readonly Entry[] | null>(null)
  const [dragging, setDragging] = useState<number | null>(null)
  const [status, setStatus] = useState('')
  // Until the saved order loads (or if it fails) the declared order is shown.
  const saved = mergeNavigation(query.data?.items ?? [], routeIds)

  const link = (id: RouteId, glyph: string, label: string) => (
    <a key={id} href={`#${id}`} aria-current={route === id ? 'page' : undefined} title={label}>
      <span aria-hidden="true">{glyph}</span><span className="nav-label">{label}</span>
    </a>
  )

  const move = (from: number, to: number) => {
    if (!draft) return
    const next = moveEntry(draft, from, to)
    if (next === draft) return
    setDraft(next)
    setStatus(`${routeOf(draft[from].key).label} moved to position ${Math.max(0, Math.min(draft.length - 1, to)) + 1} of ${draft.length}.`)
    window.setTimeout(() => document.querySelector<HTMLElement>(
      `[data-nav="${draft[from].key}"] [data-dir="${to < from ? 'up' : 'down'}"]:not(:disabled)`)?.focus(), 0)
  }

  const finish = () => {
    if (!draft) return
    const unchanged = JSON.stringify(draft) === JSON.stringify(saved)
    if (unchanged) { setDraft(null); return }
    save.mutate({ items: draft.map(({ key, hidden }) => ({ key, hidden })) }, {
      onSuccess: () => { setDraft(null); setStatus('Sidebar order saved.') },
    })
  }

  const drop = (event: DragEvent, index: number) => {
    event.preventDefault()
    if (dragging !== null) move(dragging, index)
    setDragging(null)
  }

  return <aside className="sidebar" id="sidebar">
    <div className="brand">
      <span className="brand-icon" aria-hidden="true">⌂</span>
      <span className="nav-label">Homebase</span>
    </div>
    {draft ? <div className="nav-edit" role="group" aria-label="Arrange sidebar">
      <p className="muted small">Drag or use the arrows to reorder. Home and Settings always stay visible.</p>
      <ol>
        {draft.map((entry, index) => {
          const item = routeOf(entry.key)
          const locked = alwaysVisible.has(entry.key)
          return <li key={entry.key} data-nav={entry.key} draggable onDragStart={event => {
            setDragging(index); event.dataTransfer.effectAllowed = 'move'; event.dataTransfer.setData('text/plain', entry.key)
          }} onDragOver={event => event.preventDefault()} onDrop={event => drop(event, index)} onDragEnd={() => setDragging(null)}
            className={`${entry.hidden ? 'hidden-entry' : ''}${dragging === index ? ' dragging' : ''}`}>
            <span className="nav-grip" aria-hidden="true">⠿</span>
            <label className="nav-show" title={locked ? `${item.label} is always shown` : undefined}>
              <input type="checkbox" checked={!entry.hidden} disabled={locked} aria-label={`Show ${item.label}`}
                onChange={event => setDraft(draft.map(value => value.key === entry.key ? { ...value, hidden: !event.target.checked } : value))} />
              <span>{item.label}</span>
            </label>
            <Button className="home-icon" data-dir="up" aria-label={`Move ${item.label} up`} disabled={index === 0} onClick={() => move(index, index - 1)}>↑</Button>
            <Button className="home-icon" data-dir="down" aria-label={`Move ${item.label} down`} disabled={index === draft.length - 1} onClick={() => move(index, index + 1)}>↓</Button>
          </li>
        })}
      </ol>
      {save.error && <ErrorNotice error={save.error}><span className="muted small">Your order is kept. Try Done again.</span></ErrorNotice>}
      <div className="form-actions">
        <Button disabled={save.isPending} onClick={() => { setDraft(null); save.reset(); setStatus('Sidebar changes discarded.') }}>Cancel</Button>
        <Button className="primary" disabled={save.isPending} onClick={finish}>{save.isPending ? 'Saving…' : 'Done'}</Button>
      </div>
    </div> : <nav aria-label="Workspaces">
      {saved.filter(entry => !entry.hidden).map(entry => link(entry.key, routeOf(entry.key).glyph, routeOf(entry.key).label))}
      {showGallery && link('gallery', '▤', 'Development gallery')}
    </nav>}
    {!draft && <button type="button" className="nav-customize" title="Arrange sidebar"
      onClick={() => { save.reset(); setDraft(saved) }}>
      <span aria-hidden="true">⇅</span><span className="nav-label">Arrange sidebar</span>
    </button>}
    <p className="visually-hidden" role="status" aria-live="polite">{status}</p>
  </aside>
}

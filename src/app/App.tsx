import { lazy, Suspense, useEffect, useState } from 'react'
import { ErrorBoundary } from '../components/ui'
import { useSettings, useSettingsEvents } from '../features/settings/query'
import SettingsPage from '../features/settings/SettingsPage'
import TasksPage from '../features/tasks/TasksPage'
import { useTaskEvents } from '../features/tasks/query'
import { WidgetHost } from '../widgets/WidgetHost'
import type { WidgetInstance } from '../widgets/registry'

const Gallery = import.meta.env.DEV ? lazy(() => import('../dev/Gallery')) : null
type Route = 'home' | 'tasks' | 'settings' | 'gallery'

function currentRoute(): Route {
  if (location.hash === '#settings') return 'settings'
  if (location.hash === '#tasks') return 'tasks'
  if (Gallery && location.hash === '#gallery') return 'gallery'
  return 'home'
}

// Default Home widgets. Persisted, customizable layout is the next M1 slice.
const homeWidgets: WidgetInstance[] = [
  { id: 'today-focus', type: 'tasks', configVersion: 1, config: { title: 'Today', filter: 'today', limit: 8 } },
  { id: 'priority-tasks', type: 'tasks', configVersion: 1, config: { title: 'Priority tasks', filter: 'priority', limit: 6 } },
]

function Home() {
  const today = new Date().toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })
  return <div className="page-column wide">
    <header className="page-header"><h1 tabIndex={-1}>Home</h1><p className="muted">{today}</p></header>
    <div className="home-grid">
      {homeWidgets.map(widget => <WidgetHost key={widget.id} instance={widget} />)}
    </div>
  </div>
}

export default function App() {
  const [route, setRoute] = useState(currentRoute)
  const [sidebar, setSidebar] = useState(true)
  const { data } = useSettings()
  useSettingsEvents()
  useTaskEvents()

  useEffect(() => {
    const updateRoute = () => setRoute(currentRoute())
    window.addEventListener('hashchange', updateRoute)
    return () => window.removeEventListener('hashchange', updateRoute)
  }, [])

  useEffect(() => {
    document.documentElement.dataset.theme = data?.theme ?? 'system'
  }, [data?.theme])

  useEffect(() => {
    const title = route === 'settings' ? 'Settings' : route === 'tasks' ? 'Tasks' : route === 'gallery' ? 'Development gallery' : 'Home'
    document.title = `${title} · Homebase`
    document.querySelector<HTMLElement>('main h1')?.focus({ preventScroll: true })
  }, [route])

  const nav = (destination: Route, glyph: string, label: string) => (
    <a href={`#${destination}`} aria-current={route === destination ? 'page' : undefined} title={label}>
      <span aria-hidden="true">{glyph}</span><span className="nav-label">{label}</span>
    </a>
  )

  return <div className={sidebar ? 'app-shell' : 'app-shell collapsed'}>
    <aside className="sidebar" id="sidebar">
      <div className="brand">
        <span className="brand-icon" aria-hidden="true">⌂</span>
        <span className="nav-label">Homebase</span>
      </div>
      <nav aria-label="Workspaces">
        {nav('home', '⌂', 'Home')}
        {nav('tasks', '☑', 'Tasks')}
        {nav('settings', '⚙', 'Settings')}
        {Gallery && nav('gallery', '▤', 'Development gallery')}
      </nav>
    </aside>
    <div className="workspace">
      <header className="toolbar">
        <button type="button" className="button toggle-sidebar"
          aria-label={sidebar ? 'Collapse sidebar' : 'Expand sidebar'}
          aria-expanded={sidebar} aria-controls="sidebar"
          onClick={() => setSidebar(previous => !previous)}>☰</button>
        <span>{route === 'home' ? 'Homebase' : route === 'tasks' ? 'Tasks' : route === 'gallery' ? 'Development' : 'Preferences'}</span>
      </header>
      <main id="main" tabIndex={-1}>
        <ErrorBoundary key={route} label="This workspace">
          {route === 'settings' ? <SettingsPage /> : route === 'tasks' ? <TasksPage /> : route === 'gallery' && Gallery
            ? <Suspense fallback={<p role="status">Opening gallery…</p>}><Gallery /></Suspense>
            : <Home />}
        </ErrorBoundary>
      </main>
    </div>
  </div>
}

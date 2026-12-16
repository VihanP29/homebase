import { lazy, Suspense, useEffect, useState } from 'react'
import { Card, ErrorBoundary } from '../components/ui'
import { useSettings, useSettingsEvents } from '../features/settings/query'
import SettingsPage from '../features/settings/SettingsPage'

const Gallery = import.meta.env.DEV ? lazy(() => import('../dev/Gallery')) : null
type Route = 'home' | 'settings' | 'gallery'

function currentRoute(): Route {
  if (location.hash === '#settings') return 'settings'
  if (Gallery && location.hash === '#gallery') return 'gallery'
  return 'home'
}

function Home() {
  return <div className="page-column">
    <header className="page-header"><h1 tabIndex={-1}>Home</h1></header>
    <Card className="empty-home">
      <div className="empty-mark" aria-hidden="true">⌂</div>
      <h2>Your dashboard is empty</h2>
      <p className="muted">Make Homebase yours by choosing an appearance in Settings.</p>
      <a href="#settings" className="button primary">Open settings</a>
    </Card>
  </div>
}

export default function App() {
  const [route, setRoute] = useState(currentRoute)
  const [sidebar, setSidebar] = useState(true)
  const { data } = useSettings()
  useSettingsEvents()

  useEffect(() => {
    const updateRoute = () => setRoute(currentRoute())
    window.addEventListener('hashchange', updateRoute)
    return () => window.removeEventListener('hashchange', updateRoute)
  }, [])

  useEffect(() => {
    document.documentElement.dataset.theme = data?.theme ?? 'system'
  }, [data?.theme])

  useEffect(() => {
    const title = route === 'settings' ? 'Settings' : route === 'gallery' ? 'Development gallery' : 'Home'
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
        <span>{route === 'home' ? 'Homebase' : route === 'gallery' ? 'Development' : 'Preferences'}</span>
      </header>
      <main id="main" tabIndex={-1}>
        <ErrorBoundary key={route} label="This workspace">
          {route === 'settings' ? <SettingsPage /> : route === 'gallery' && Gallery
            ? <Suspense fallback={<p role="status">Opening gallery…</p>}><Gallery /></Suspense>
            : <Home />}
        </ErrorBoundary>
      </main>
    </div>
  </div>
}

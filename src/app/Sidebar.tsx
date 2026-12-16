import { routes, type RouteId } from './routes'

// Owner: Agent C (persisted navigation order).
export function Sidebar({ route, showGallery }: { route: RouteId; showGallery: boolean }) {
  const link = (id: RouteId, glyph: string, label: string) => (
    <a key={id} href={`#${id}`} aria-current={route === id ? 'page' : undefined} title={label}>
      <span aria-hidden="true">{glyph}</span><span className="nav-label">{label}</span>
    </a>
  )
  return <aside className="sidebar" id="sidebar">
    <div className="brand">
      <span className="brand-icon" aria-hidden="true">⌂</span>
      <span className="nav-label">Homebase</span>
    </div>
    <nav aria-label="Workspaces">
      {routes.map(item => link(item.id, item.glyph, item.label))}
      {showGallery && link('gallery', '▤', 'Development gallery')}
    </nav>
  </aside>
}

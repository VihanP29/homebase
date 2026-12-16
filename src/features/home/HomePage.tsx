import { WidgetHost } from '../../widgets/WidgetHost'
import type { WidgetInstance } from '../../widgets/registry'

// Owner: Agent C. Persisted, customizable layout replaces these defaults.
const homeWidgets: WidgetInstance[] = [
  { id: 'today-focus', type: 'tasks', configVersion: 1, config: { title: 'Today', filter: 'today', limit: 8 } },
  { id: 'priority-tasks', type: 'tasks', configVersion: 1, config: { title: 'Priority tasks', filter: 'priority', limit: 6 } },
]

export default function HomePage() {
  const today = new Date().toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })
  return <div className="page-column wide">
    <header className="page-header"><h1 tabIndex={-1}>Home</h1><p className="muted">{today}</p></header>
    <div className="home-grid">
      {homeWidgets.map(widget => <WidgetHost key={widget.id} instance={widget} />)}
    </div>
  </div>
}

import { useState } from 'react'
import { Button } from '../components/ui'
import { WidgetHost } from '../widgets/WidgetHost'
import type { WidgetInstance } from '../widgets/registry'
import BoardTrial from './BoardTrial'
import GridTrial from './GridTrial'
import './gallery.css'

const initialWidgets: WidgetInstance[] = [
  { id: 'appearance', type: 'preference', configVersion: 1, config: { title: 'Appearance', field: 'theme' } },
  { id: 'quick-theme', type: 'preference', configVersion: 0, config: { name: 'Quick theme' } },
]

export default function Gallery() {
  const [widgets, setWidgets] = useState(initialWidgets)
  const [trial, setTrial] = useState<'grid' | 'board' | null>(null)
  return <div className="page-column gallery-stack">
    <header className="page-header">
      <h1 tabIndex={-1}>Development gallery</h1>
      <p className="muted">Preference widgets use the local development database. Grid and board trials use synthetic cards.</p>
    </header>
    <div className="gallery-actions">
      <Button onClick={() => setWidgets(initialWidgets)}>Reset widgets</Button>
      <Button disabled={widgets.some(widget => widget.id === 'future')} onClick={() => setWidgets(previous => [
        ...previous, { id: 'future', type: 'preference', configVersion: 99, config: {} },
      ])}>Try unknown configuration</Button>
    </div>
    {widgets.length === 0 ? <p className="muted">Reset widgets to reopen the preference views.</p> : <div className="widget-row">
      {widgets.map(widget => <WidgetHost key={widget.id} instance={widget}
        onRemove={() => setWidgets(previous => previous.filter(item => item.id !== widget.id))} />)}
    </div>}
    <nav className="gallery-actions" aria-label="Interaction trials">
      <Button aria-pressed={trial === 'grid'} onClick={() => setTrial('grid')}>Dashboard grid</Button>
      <Button aria-pressed={trial === 'board'} onClick={() => setTrial('board')}>Spatial board</Button>
    </nav>
    {trial === 'grid' && <GridTrial />}
    {trial === 'board' && <BoardTrial />}
  </div>
}

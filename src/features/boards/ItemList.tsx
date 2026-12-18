// List and keyboard alternative to the canvas (DESIGN_SYSTEM §9): every
// placement with move, resize, container, z-order, open and remove controls,
// and every connector with edit and delete (owner: Agent I).
import { useId, useState } from 'react'
import { Button } from '../../components/ui'
import { isContainerKind, connectorStyles, type BoardView, type ConnectorStyle, type Item, type ItemChange } from './contracts'
import { GRID, readingOrder, snapRect, placed } from './geometry'
import { itemStatus, itemTitle, kindLabels } from './labels'
import type { PlacementActions } from './ExpandedCard'

export type ConnectorActions = {
  create: (from: string, to: string, style: ConnectorStyle) => void
  edit: (id: string, label: string, style: ConnectorStyle) => void
  remove: (id: string) => void
}

function Row({ item, items, onOpen, commit, placement, readOnly }: {
  item: Item; items: Item[]; onOpen: (item: Item) => void; commit: (changes: ItemChange[]) => void
  placement: PlacementActions; readOnly: boolean
}) {
  const title = itemTitle(item)
  const containers = items.filter(other => isContainerKind(other.kind) && other.id !== item.id)
  const nudge = (dx: number, dy: number, dw = 0, dh = 0) => {
    const rect = snapRect({ x: item.x + dx, y: item.y + dy, width: item.width + dw, height: item.height + dh })
    commit([{ id: item.id, expectedRevision: item.revision, ...rect }])
  }
  return <li className="board-list-row" data-state={item.state}>
    <div className="board-list-main">
      <button type="button" className="board-list-title" onClick={() => onOpen(item)}>{title}</button>
      <span className="muted small">{kindLabels[item.kind]} · {itemStatus(item)}</span>
      <span className="muted small board-tabular">at {item.x}, {item.y} · {item.width} × {item.height}</span>
    </div>
    {!readOnly && <div className="board-list-controls" role="group" aria-label={`Arrange ${title}`}>
      <Button aria-label={`Move ${title} left`} onClick={() => nudge(-GRID, 0)}>←</Button>
      <Button aria-label={`Move ${title} up`} onClick={() => nudge(0, -GRID)}>↑</Button>
      <Button aria-label={`Move ${title} down`} onClick={() => nudge(0, GRID)}>↓</Button>
      <Button aria-label={`Move ${title} right`} onClick={() => nudge(GRID, 0)}>→</Button>
      <Button aria-label={`Make ${title} narrower`} onClick={() => nudge(0, 0, -GRID * 2)}>W−</Button>
      <Button aria-label={`Make ${title} wider`} onClick={() => nudge(0, 0, GRID * 2)}>W+</Button>
      <Button aria-label={`Make ${title} shorter`} onClick={() => nudge(0, 0, 0, -GRID * 2)}>H−</Button>
      <Button aria-label={`Make ${title} taller`} onClick={() => nudge(0, 0, 0, GRID * 2)}>H+</Button>
      {!isContainerKind(item.kind) && containers.length > 0 && <select aria-label={`Container of ${title}`} value={item.parentItemId ?? ''}
        onChange={event => commit([{ id: item.id, expectedRevision: item.revision, parentItemId: event.target.value || null }])}>
        <option value="">No container</option>
        {containers.map(container => <option key={container.id} value={container.id}>{itemTitle(container)}</option>)}
      </select>}
      <Button aria-label={`Bring ${title} to front`} onClick={() => placement.stack(item, true)}>Front</Button>
      <Button onClick={() => onOpen(item)}>Open</Button>
      <Button className="danger" aria-label={`Remove ${title} from board`} onClick={() => placement.remove(item)}>Remove</Button>
    </div>}
  </li>
}

export function ItemList({ view, onOpen, commit, placement, connectors, readOnly }: {
  view: BoardView; onOpen: (item: Item) => void; commit: (changes: ItemChange[]) => void
  placement: PlacementActions; connectors: ConnectorActions; readOnly: boolean
}) {
  const ordered = readingOrder(view.items.map(item => ({ ...placed(item), item }))).map(entry => entry.item)
  const byId = new Map(view.items.map(item => [item.id, item]))
  const [from, setFrom] = useState('')
  const [to, setTo] = useState('')
  const [style, setStyle] = useState<ConnectorStyle>('arrow')
  const heading = useId()
  return <div className="board-list">
    <section aria-labelledby={heading}>
      <h2 id={heading} className="board-section-title">Cards <span className="muted small">{view.items.length}</span></h2>
      {ordered.length === 0 ? <p className="muted">No cards yet. Use “+ Add card” to place the first one.</p>
        : <ul className="board-list-rows">{ordered.map(item => <Row key={item.id} item={item} items={view.items} onOpen={onOpen}
          commit={commit} placement={placement} readOnly={readOnly} />)}</ul>}
    </section>
    <section aria-labelledby={`${heading}-connectors`}>
      <h2 id={`${heading}-connectors`} className="board-section-title">Connectors <span className="muted small">{view.connectors.length}</span></h2>
      {view.connectors.length > 0 && <ul className="board-list-rows">{view.connectors.map(connector => {
        const name = `${itemTitle(byId.get(connector.fromItemId)!)} → ${itemTitle(byId.get(connector.toItemId)!)}`
        return <li key={connector.id} className="board-list-row">
          <div className="board-list-main"><span>{name}</span>{connector.label && <span className="muted small">“{connector.label}”</span>}</div>
          {!readOnly && <div className="board-list-controls">
            <select aria-label={`Style of ${name}`} value={connector.style}
              onChange={event => connectors.edit(connector.id, connector.label, event.target.value as ConnectorStyle)}>
              {connectorStyles.map(option => <option key={option} value={option}>{option}</option>)}
            </select>
            <Button className="danger" aria-label={`Delete connector ${name}`} onClick={() => connectors.remove(connector.id)}>Delete</Button>
          </div>}
        </li>
      })}</ul>}
      {!readOnly && view.items.length >= 2 && <form className="form-actions board-connect-form" onSubmit={event => {
        event.preventDefault()
        if (from && to && from !== to) { connectors.create(from, to, style); setFrom(''); setTo('') }
      }}>
        <select aria-label="Connect from" value={from} onChange={event => setFrom(event.target.value)}>
          <option value="">From card…</option>
          {ordered.map(item => <option key={item.id} value={item.id}>{itemTitle(item)}</option>)}
        </select>
        <select aria-label="Connect to" value={to} onChange={event => setTo(event.target.value)}>
          <option value="">To card…</option>
          {ordered.filter(item => item.id !== from).map(item => <option key={item.id} value={item.id}>{itemTitle(item)}</option>)}
        </select>
        <select aria-label="Connector style" value={style} onChange={event => setStyle(event.target.value as ConnectorStyle)}>
          {connectorStyles.map(option => <option key={option} value={option}>{option}</option>)}
        </select>
        <Button type="submit" disabled={!from || !to || from === to}>Add connector</Button>
      </form>}
    </section>
  </div>
}

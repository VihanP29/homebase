import { useEffect, useMemo, useRef, useState, type PointerEvent, type WheelEvent } from 'react'
import { Background, Handle, NodeResizer, Position, ReactFlow, type Edge, type Node, type NodeProps } from '@xyflow/react'
import { Button, Card } from '../components/ui'
import { FrameSample } from './FrameSample'
import { groupPlacements, initialViewport, loadFixture, movePlacement, seedBoard, zoomAt, type BoardCard, type Viewport } from './geometry'
import '@xyflow/react/dist/style.css'

type TrialNode = Node<{ target: number; grouped: boolean }, 'trial'>
type BoardId = 'root' | 'details'
type BoardLayout = { cards: BoardCard[]; viewport: Viewport }

function TrialNodeView({ data, selected }: NodeProps<TrialNode>) {
  return <article className="trial-board-card" data-grouped={data.grouped}>
    <NodeResizer isVisible={selected} minWidth={120} minHeight={70} />
    <Handle type="target" position={Position.Left} isConnectable={false} />
    <strong>Resource {data.target}</strong>
    <PreviewButton />
    <Handle type="source" position={Position.Right} isConnectable={false} />
  </article>
}

const nodeTypes = { trial: TrialNodeView }

function edgesFor(cards: BoardCard[]): Edge[] {
  const ids = new Set(cards.map(card => card.id))
  const edges: Edge[] = []
  for (const { id: source } of cards) {
    const sequence = Number(source)
    const target = String(sequence + 1)
    if (sequence % 2 === 1 && ids.has(target)) {
      edges.push({ id: `${source}-${target}`, source, target })
    }
  }
  return edges
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function finite(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value)
}

function validBoard(value: unknown): boolean {
  if (!isRecord(value) || !isRecord(value.viewport) || !Array.isArray(value.cards)) return false
  const { x, y, zoom } = value.viewport
  if (!finite(x) || !finite(y) || !finite(zoom) || zoom < .25 || zoom > 2 || value.cards.length > 500) return false
  const ids = new Set<string>()
  return value.cards.every(card => {
    if (!isRecord(card) || typeof card.id !== 'string' || ids.has(card.id)) return false
    ids.add(card.id)
    return (card.group === undefined || (typeof card.group === 'string' && card.group.length <= 100))
      && finite(card.x) && finite(card.y) && finite(card.width) && card.width >= 120
      && finite(card.height) && card.height >= 70 && finite(card.target)
  })
}

function World({ value, change }: { value: BoardLayout; change: (value: BoardLayout) => void }) {
  const gesture = useRef<{ card?: BoardCard; resize: boolean; x: number; y: number; layout: BoardLayout } | null>(null)
  function start(event: PointerEvent<HTMLElement>, card?: BoardCard, resize = false) {
    if (event.button !== 0) return
    event.stopPropagation()
    event.currentTarget.setPointerCapture(event.pointerId)
    gesture.current = { card, resize, x: event.clientX, y: event.clientY, layout: value }
  }

  function move(event: PointerEvent<HTMLElement>) {
    const origin = gesture.current
    if (!origin) return
    const dx = event.clientX - origin.x
    const dy = event.clientY - origin.y
    const { cards, viewport } = origin.layout
    if (origin.card) {
      const card = origin.card
      const next = origin.resize
        ? cards.map(item => item.id === card.id ? {
            ...item, width: Math.max(120, card.width + dx / viewport.zoom),
            height: Math.max(70, card.height + dy / viewport.zoom),
          } : item)
        : movePlacement(cards, card.id, card.x + dx / viewport.zoom, card.y + dy / viewport.zoom)
      change({ viewport, cards: next })
    } else {
      change({ cards, viewport: { ...viewport, x: viewport.x + dx, y: viewport.y + dy } })
    }
  }

  function wheel(event: WheelEvent<HTMLElement>) {
    const rect = event.currentTarget.getBoundingClientRect()
    const viewport = event.ctrlKey || event.metaKey
      ? zoomAt(value.viewport, event.clientX - rect.left, event.clientY - rect.top, Math.exp(-event.deltaY * .01))
      : { ...value.viewport, x: value.viewport.x - event.deltaX, y: value.viewport.y - event.deltaY }
    change({ ...value, viewport })
  }

  const byId = new Map(value.cards.map(card => [card.id, card]))
  return <div className="trial-world" onPointerDown={event => start(event)} onPointerMove={move}
    onLostPointerCapture={() => { gesture.current = null }} onWheel={wheel}>
    <div className="trial-world-layer" style={{ transform: `translate(${value.viewport.x}px, ${value.viewport.y}px) scale(${value.viewport.zoom})` }}>
      <svg className="trial-edges" aria-hidden="true">
        {edgesFor(value.cards).map(edge => {
          const a = byId.get(edge.source)!
          const b = byId.get(edge.target)!
          return <line key={edge.id} x1={a.x + a.width} y1={a.y + a.height / 2} x2={b.x} y2={b.y + b.height / 2} />
        })}
      </svg>
      {value.cards.map(card => <article className="trial-board-card trial-world-card" key={card.id} data-grouped={!!card.group}
        style={{ left: card.x, top: card.y, width: card.width, height: card.height }}>
        <strong className="trial-drag" onPointerDown={event => start(event, card)}>Resource {card.target}</strong>
        <PreviewButton />
        <span className="trial-resize" aria-hidden="true" onPointerDown={event => start(event, card, true)} />
      </article>)}
    </div>
  </div>
}

function PreviewButton() {
  const [open, setOpen] = useState(false)
  return <Button className="nodrag nopan" aria-pressed={open} onPointerDown={event => event.stopPropagation()} onClick={() => setOpen(value => !value)}>
    {open ? 'Selected' : 'Select resource'}
  </Button>
}

function BoardExperiment({ id, size, engine, layouts }: {
  id: BoardId; size: number; engine: 'flow' | 'dom'; layouts: Map<string, BoardLayout>
}) {
  const key = `homebase.dev.board.${id}.${size}`
  const [value, setValue] = useState(() => layouts.get(key)
    ?? loadFixture(key, { cards: seedBoard(id === 'root' ? size : 8), viewport: initialViewport }, validBoard))
  // Keep each board's viewport and draft for navigation within the gallery.
  useEffect(() => { layouts.set(key, value) }, [key, layouts, value])
  const [selected, setSelected] = useState(() => value.cards[0]?.id ?? '')
  const [partner, setPartner] = useState('')
  const [status, setStatus] = useState('')
  const [selectedFlowNodes, setSelectedFlowNodes] = useState<string[]>([])
  const nodes = useMemo<TrialNode[]>(() => value.cards.map(card => ({
    id: card.id, type: 'trial', data: { target: card.target, grouped: !!card.group },
    position: { x: card.x, y: card.y }, width: card.width, height: card.height,
    // The fixture already owns the dimensions. Seed the endpoints so edges
    // can render on board entry without waiting for a ResizeObserver callback.
    measured: { width: card.width, height: card.height },
    handles: [
      { type: 'target', position: Position.Left, x: 0, y: card.height / 2 - .5 },
      { type: 'source', position: Position.Right, x: card.width - 1, y: card.height / 2 - .5 },
    ],
    selected: selectedFlowNodes.includes(card.id),
  })), [value.cards, selectedFlowNodes])
  const edges = useMemo(() => edgesFor(value.cards), [value.cards])

  function updateSelected(changes: (item: BoardCard) => BoardCard) {
    setValue(previous => ({ ...previous, cards: previous.cards.map(card => card.id === selected ? changes(card) : card) }))
  }

  function moveSelected(dx: number, dy: number) {
    setValue(previous => {
      const card = previous.cards.find(item => item.id === selected)
      return card ? { ...previous, cards: movePlacement(previous.cards, selected, card.x + dx, card.y + dy) } : previous
    })
  }

  function persist() {
    try {
      localStorage.setItem(key, JSON.stringify(value))
      setStatus('Trial board saved.')
    } catch {
      setStatus('Couldn’t save the trial board.')
    }
  }

  const inspected = value.cards.find(card => card.id === selected)
  return <>
    <div className="gallery-actions">
      <Button onClick={() => setValue(previous => ({ ...previous, viewport: zoomAt(previous.viewport, 180, 130, 1.2) }))}>Zoom in</Button>
      <Button onClick={() => setValue(previous => ({ ...previous, viewport: zoomAt(previous.viewport, 180, 130, 1 / 1.2) }))}>Zoom out</Button>
      <Button onClick={() => setValue(previous => ({ ...previous, viewport: initialViewport }))}>Reset view</Button>
      <Button onClick={persist}>Save trial board</Button>
      <Button onClick={() => {
        setValue({ cards: seedBoard(id === 'root' ? size : 8), viewport: initialViewport })
        setSelected('1')
        setSelectedFlowNodes([])
        setPartner('')
        setStatus('Default board loaded. Save to keep it.')
      }}>Reset trial board</Button>
    </div>
    <div className="trial-board" role="region" aria-label="Spatial board canvas">
      {engine === 'flow' ? <ReactFlow<TrialNode>
        nodes={nodes} edges={edges} nodeTypes={nodeTypes}
        defaultEdgeOptions={{ focusable: false }}
        viewport={value.viewport} onViewportChange={viewport => setValue(previous => ({ ...previous, viewport }))}
        onNodesChange={changes => {
          const selections = changes.filter(change => change.type === 'select')
          if (selections.length) setSelectedFlowNodes(previous => {
            const next = new Set(previous)
            for (const change of selections) {
              if (change.selected) next.add(change.id)
              else next.delete(change.id)
            }
            return [...next]
          })
          const appliedGroups = new Set<string>()
          let cards = value.cards
          for (const change of changes) {
            if (change.type === 'position' && change.position) {
              const group = cards.find(card => card.id === change.id)?.group
              if (group && appliedGroups.has(group)) continue
              if (group) appliedGroups.add(group)
              cards = movePlacement(cards, change.id, change.position.x, change.position.y)
            }
            if (change.type === 'dimensions' && change.dimensions && change.setAttributes) {
              const { width, height } = change.dimensions
              cards = cards.map(card => card.id === change.id ? { ...card, width, height } : card)
            }
          }
          if (cards !== value.cards) setValue(previous => ({ ...previous, cards }))
        }}
        panOnScroll zoomOnPinch zoomOnScroll={false} minZoom={.25} maxZoom={2} nodesConnectable={false} deleteKeyCode={null}>
        <Background />
      </ReactFlow> : <World value={value} change={setValue} />}
    </div>
    <div className="gallery-actions">
      <label>Placement <select value={selected} onChange={event => setSelected(event.target.value)}>
        <option value="" disabled>Choose a card</option>
        {value.cards.map(card => <option key={card.id} value={card.id}>{card.id} · Resource {card.target}</option>)}
      </select></label>
      <Button disabled={!selected} onClick={() => moveSelected(-16, 0)}>Left</Button>
      <Button disabled={!selected} onClick={() => moveSelected(16, 0)}>Right</Button>
      <Button disabled={!selected} onClick={() => moveSelected(0, -16)}>Up</Button>
      <Button disabled={!selected} onClick={() => moveSelected(0, 16)}>Down</Button>
      <Button disabled={!selected} onClick={() => updateSelected(card => ({ ...card, width: card.width + 16 }))}>Widen</Button>
      <Button disabled={!selected} onClick={() => updateSelected(card => ({ ...card, width: Math.max(120, card.width - 16) }))}>Narrow</Button>
      <Button disabled={!selected} onClick={() => updateSelected(card => ({ ...card, height: card.height + 16 }))}>Taller</Button>
      <Button disabled={!selected} onClick={() => updateSelected(card => ({ ...card, height: Math.max(70, card.height - 16) }))}>Shorter</Button>
      <Button disabled={!selected} onClick={() => {
        setValue(previous => ({ ...previous, cards: previous.cards.filter(card => card.id !== selected) }))
        setSelected('')
      }}>Remove placement</Button>
    </div>
    <div className="gallery-actions">
      <label>Group with <select value={partner} onChange={event => setPartner(event.target.value)}>
        <option value="">Choose a card</option>
        {value.cards.filter(card => card.id !== selected).map(card => <option key={card.id} value={card.id}>
          {card.id} · Resource {card.target}
        </option>)}
      </select></label>
      <Button disabled={!selected || !value.cards.some(card => card.id === partner && card.id !== selected)} onClick={() => {
        setValue(previous => ({ ...previous, cards: groupPlacements(previous.cards, selected, partner) }))
        setPartner('')
        setStatus('Placements grouped. Move either card to move the group.')
      }}>Group placements</Button>
      <Button disabled={!value.cards.some(card => card.id === selected && card.group)} onClick={() => {
        updateSelected(card => ({ ...card, group: undefined }))
        setStatus('Placement removed from group.')
      }}>Ungroup selected</Button>
    </div>
    <p className="muted trial-readback">
      View at {Math.round(value.viewport.x)}, {Math.round(value.viewport.y)} · {Math.round(value.viewport.zoom * 100)}%
      {inspected && ` · Placement ${inspected.id} at ${Math.round(inspected.x)}, ${Math.round(inspected.y)} · ${Math.round(inspected.width)} × ${Math.round(inspected.height)} px`}
    </p>
    <p className="muted trial-readback" role="status">{status}</p>
  </>
}

export default function BoardTrial() {
  const [board, setBoard] = useState<BoardId>('root')
  const [size, setSize] = useState(50)
  const [engine, setEngine] = useState<'flow' | 'dom'>('flow')
  const [requestedAt, setRequestedAt] = useState(() => performance.now())
  function changeTrial(change: () => void) {
    setRequestedAt(performance.now())
    change()
  }
  const [layouts] = useState(() => new Map<string, BoardLayout>())
  return <Card>
    <h2>Spatial board trial</h2>
    <FrameSample key={`${engine}-${board}-${size}`} requestedAt={requestedAt}
      instruction="Pan the board for 10 seconds." />
    <div className="gallery-actions">
      <label>Engine <select value={engine} onChange={event => changeTrial(() => setEngine(event.target.value === 'dom' ? 'dom' : 'flow'))}>
        <option value="flow">React Flow</option><option value="dom">Transformed DOM</option>
      </select></label>
      <label>Root size <select value={size} onChange={event => changeTrial(() => setSize(Number(event.target.value)))}>
        <option value={50}>50 cards</option><option value={500}>500 cards</option>
      </select></label>
      <nav aria-label="Board path">
        {board === 'details'
          ? <><Button onClick={() => changeTrial(() => setBoard('root'))}>Root</Button> / Details</>
          : <Button onClick={() => changeTrial(() => setBoard('details'))}>Open Details board</Button>}
      </nav>
    </div>
    <BoardExperiment key={`${board}-${size}`} id={board} size={size} engine={engine} layouts={layouts} />
  </Card>
}

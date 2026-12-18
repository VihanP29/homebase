// React Flow board (ADR-025): pointer drag, resize, pan/zoom, snap, multi-
// select and connectors over custom DOM nodes. Gestures stay local until
// they end; each finished gesture becomes one batched change (owner: Agent I).
import { useCallback, useMemo, useRef, useState, type ReactNode } from 'react'
import {
  Background, BackgroundVariant, MarkerType, Panel, Position, ReactFlow, ReactFlowProvider, useReactFlow, useStore,
  type Edge, type EdgeChange, type NodeChange, type Viewport as FlowViewport,
} from '@xyflow/react'
import '@xyflow/react/dist/style.css'
import { BoardActions, CardNodeView, type CardActions, type CardNode } from './cards'
import { isContainerKind, type BoardView, type Item, type ItemChange, type Viewport } from './contracts'
import { commitChanges, dragPositions, membersOf, placed, viewCenter, type Rect } from './geometry'

export type CanvasProps = {
  view: BoardView
  readOnly?: boolean
  snapping: boolean
  connecting: boolean
  selection: ReadonlySet<string>
  selectedConnector: string | null
  onSelect: (items: Set<string>, connector: string | null) => void
  /** Commits a finished gesture; resolves once it settled (success or not). */
  onCommit: (changes: ItemChange[]) => Promise<void>
  onViewport: (viewport: Viewport) => void
  onCenter?: (center: { x: number; y: number }) => void
  onConnect: (from: string, to: string) => void
  actions: Pick<CardActions, 'open' | 'toggleTask' | 'convertInbox' | 'openLink'>
  empty?: ReactNode
  /** Rendered in the bottom-right panel next to the zoom controls. */
  tools?: ReactNode
}

const nodeTypes = { card: CardNodeView }

function ZoomControls({ children }: { children?: ReactNode }) {
  const flow = useReactFlow()
  const zoom = useStore(state => state.transform[2])
  return <Panel position="bottom-right" className="board-zoom">
    {children}
    <button type="button" className="button" aria-label="Zoom out" onClick={() => void flow.zoomOut({ duration: 120 })}>−</button>
    <output aria-live="polite" aria-label="Zoom level">{Math.round(zoom * 100)}%</output>
    <button type="button" className="button" aria-label="Zoom in" onClick={() => void flow.zoomIn({ duration: 120 })}>+</button>
    <button type="button" className="button" onClick={() => void flow.fitView({ padding: .15, maxZoom: 1, duration: 160 })}>Fit</button>
  </Panel>
}

function Canvas(props: CanvasProps) {
  const { view, readOnly = false, snapping, connecting, selection, selectedConnector } = props
  const [overrides, setOverrides] = useState<ReadonlyMap<string, Rect>>(new Map())
  const resizing = useRef(false)
  const wrapper = useRef<HTMLDivElement>(null)
  const dataCache = useRef(new WeakMap<Item, { item: Item }>())
  const items = view.items
  const placedItems = useMemo(() => items.map(placed), [items])
  const members = useMemo(() => {
    const map = membersOf(placedItems)
    return (id: string) => map.get(id)?.length ?? 0
  }, [placedItems])

  // Containers sit under every other card; the rest stack by z.
  const ordered = useMemo(() => [...items].sort((a, b) =>
    Number(isContainerKind(b.kind)) - Number(isContainerKind(a.kind)) || a.z - b.z), [items])
  const nodes = useMemo<CardNode[]>(() => ordered.map((item, rank) => {
    const rect = overrides.get(item.id) ?? item
    let data = dataCache.current.get(item)
    if (!data) { data = { item }; dataCache.current.set(item, data) }
    const container = isContainerKind(item.kind)
    return {
      id: item.id, type: 'card', data: data as CardNode['data'],
      position: { x: rect.x, y: rect.y }, width: rect.width, height: rect.height,
      // The board owns the dimensions; seeding them lets edges render on entry.
      measured: { width: rect.width, height: rect.height },
      handles: [
        { type: 'target', position: Position.Left, x: 0, y: rect.height / 2 - 4, width: 8, height: 8 },
        { type: 'source', position: Position.Right, x: rect.width - 8, y: rect.height / 2 - 4, width: 8, height: 8 },
      ],
      selected: selection.has(item.id),
      draggable: !readOnly,
      zIndex: container ? 0 : rank + 1,
      className: container ? 'board-node container' : 'board-node',
    }
  }), [ordered, overrides, selection, readOnly])

  const edges = useMemo<Edge[]>(() => view.connectors.map(connector => ({
    id: connector.id, source: connector.fromItemId, target: connector.toItemId,
    label: connector.label || undefined, selected: connector.id === selectedConnector,
    markerEnd: connector.style === 'arrow' ? { type: MarkerType.ArrowClosed, width: 18, height: 18 } : undefined,
    className: `board-edge ${connector.style}`,
    ariaLabel: `Connector${connector.label ? ` “${connector.label}”` : ''}`,
  })), [view.connectors, selectedConnector])

  const settle = useCallback((ids: Iterable<string>) => {
    const done = new Set(ids)
    setOverrides(previous => {
      const next = new Map(previous)
      for (const id of done) next.delete(id)
      return next
    })
  }, [])

  const commit = useCallback((rects: Map<string, Rect>, dragged: Set<string>) => {
    const changes = commitChanges(placedItems, rects, dragged, snapping)
    if (changes.length === 0) { settle(rects.keys()); return }
    void props.onCommit(changes).finally(() => settle(rects.keys()))
  }, [placedItems, props, settle, snapping])

  function onNodesChange(changes: NodeChange<CardNode>[]) {
    let selecting = false
    const nextSelection = new Set(selection)
    const moved = new Map<string, { x: number; y: number }>()
    let ended = false
    for (const change of changes) {
      if (change.type === 'select') {
        selecting = true
        if (change.selected) nextSelection.add(change.id)
        else nextSelection.delete(change.id)
      } else if (change.type === 'position' && change.position && !resizing.current && !readOnly) {
        moved.set(change.id, change.position)
        if (!change.dragging) ended = true
      }
    }
    if (selecting) props.onSelect(nextSelection, nextSelection.size > 0 ? null : selectedConnector)
    if (moved.size === 0) return
    const positions = dragPositions(placedItems, moved)
    const byId = new Map(items.map(item => [item.id, item]))
    const rects = new Map<string, Rect>()
    for (const [id, position] of positions) {
      const base = overrides.get(id) ?? byId.get(id)
      if (base) rects.set(id, { ...position, width: base.width, height: base.height })
    }
    setOverrides(previous => new Map([...previous, ...rects]))
    if (ended) commit(rects, new Set(moved.keys()))
  }

  function onEdgesChange(changes: EdgeChange[]) {
    for (const change of changes) {
      if (change.type !== 'select') continue
      if (change.selected) props.onSelect(new Set(), change.id)
      else if (change.id === selectedConnector) props.onSelect(selection as Set<string>, null)
    }
  }

  const actions = useMemo<CardActions>(() => ({
    ...props.actions,
    readOnly,
    members,
    resizeStart: () => { resizing.current = true },
    resize: (item, rect, done) => {
      const next = { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
      setOverrides(previous => new Map(previous).set(item.id, next))
      if (done) {
        resizing.current = false
        commit(new Map([[item.id, next]]), new Set())
      }
    },
  }), [props.actions, readOnly, members, commit])

  const reportCenter = (viewport: FlowViewport) => {
    const rect = wrapper.current?.getBoundingClientRect()
    if (rect && props.onCenter) props.onCenter(viewCenter(viewport, rect.width, rect.height))
  }

  return <BoardActions.Provider value={actions}>
    <div ref={wrapper} className={connecting ? 'board-canvas connecting' : 'board-canvas'} role="region"
      aria-label="Board canvas" aria-describedby="board-canvas-help"
      onKeyDown={event => { if (event.key === 'Escape') props.onSelect(new Set(), null) }}>
      <p id="board-canvas-help" className="board-sr-only">
        Tab to a card and press Enter to select it, then use the arrow keys to move it (Shift moves further).
        Double-click or use the ⤢ button to open a card. The list view offers every action without a pointer.
      </p>
      <ReactFlow<CardNode>
        nodes={nodes} edges={edges} nodeTypes={nodeTypes}
        defaultViewport={view.viewport}
        onInit={instance => reportCenter(instance.getViewport())}
        onMoveEnd={(_, viewport) => { props.onViewport(viewport); reportCenter(viewport) }}
        onNodesChange={onNodesChange} onEdgesChange={onEdgesChange}
        // A resize whose handle unmounted mid-gesture (deselect, refetch) never
        // reports its end; a new drag must not inherit that state (3.23).
        onNodeDragStart={() => { resizing.current = false }}
        onConnect={connection => { if (connection.source && connection.target && connection.source !== connection.target) props.onConnect(connection.source, connection.target) }}
        onPaneClick={() => props.onSelect(new Set(), null)}
        nodesConnectable={connecting && !readOnly} nodesDraggable={!readOnly} edgesFocusable
        snapToGrid={snapping} snapGrid={[16, 16]}
        panOnScroll zoomOnPinch zoomOnScroll={false} zoomOnDoubleClick={false} minZoom={.25} maxZoom={2}
        multiSelectionKeyCode={['Meta', 'Control']} deleteKeyCode={null} elevateNodesOnSelect={false}
        onlyRenderVisibleElements proOptions={{ hideAttribution: true }}>
        <Background variant={BackgroundVariant.Dots} gap={16} size={1.2} />
        <ZoomControls>{props.tools}</ZoomControls>
      </ReactFlow>
      {view.items.length === 0 && props.empty && <div className="board-empty">{props.empty}</div>}
    </div>
  </BoardActions.Provider>
}

export function BoardCanvas(props: CanvasProps) {
  return <ReactFlowProvider><Canvas {...props} /></ReactFlowProvider>
}

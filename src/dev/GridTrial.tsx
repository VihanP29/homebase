import { useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import ReactGridLayout, { noCompactor, useContainerWidth, type Layout } from 'react-grid-layout'
import { Button, Card } from '../components/ui'
import { FrameSample } from './FrameSample'
import { columns, loadFixture, seedGrid, validGrid, type Placement } from './geometry'
import 'react-grid-layout/css/styles.css'
import 'react-resizable/css/styles.css'

const storageKey = 'homebase.dev.grid'
const gap = 6
const rowHeight = 26
const fixedGrid = { ...noCompactor, preventCollision: true }
const readGrid = () => loadFixture(storageKey, seedGrid(), value =>
  Array.isArray(value) && value.every(item => item && typeof item === 'object') && validGrid(value),
)

export default function GridTrial() {
  const { width, containerRef, mounted } = useContainerWidth({ measureBeforeMount: true })
  const [saved, setSaved] = useState(readGrid)
  const [draft, setDraft] = useState<Placement[]>()
  const [trial, setTrial] = useState(() => ({ engine: 'react' as 'react' | 'css', requestedAt: performance.now() }))
  const { engine, requestedAt } = trial
  const [inspectedId, setInspectedId] = useState('1')
  const [status, setStatus] = useState('')
  const pointer = useRef<{ id: number; x: number; y: number; item: Placement; resize: boolean } | null>(null)
  const placements = draft ?? saved
  const editing = draft !== undefined
  const narrow = width < 620
  const inspected = placements.find(item => item.i === inspectedId)

  function changeEngine(engine: 'react' | 'css') {
    setTrial({ engine, requestedAt: performance.now() })
  }

  function setLayout(layout: Layout, cardId?: string) {
    if (cardId) setInspectedId(cardId)
    const next = layout.map(({ i, x, y, w, h }) => ({ i, x, y, w, h }))
    if (!validGrid(next)) {
      setStatus('This placement overlaps another card or falls outside the grid.')
      return
    }
    setDraft(next)
    setStatus('')
  }

  function keyboard(event: KeyboardEvent, item: Placement) {
    const horizontal = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0
    const vertical = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0
    if (!editing || (!horizontal && !vertical)) return
    event.preventDefault()
    const next = event.shiftKey
      ? { ...item, w: item.w + horizontal, h: item.h + vertical }
      : { ...item, x: item.x + horizontal, y: item.y + vertical }
    setLayout(placements.map(previous => previous.i === item.i ? next : previous), item.i)
  }

  function startPointer(event: PointerEvent<HTMLElement>, item: Placement, resize: boolean) {
    if (!editing || narrow || engine !== 'css' || event.button !== 0) return
    setInspectedId(item.i)
    event.currentTarget.setPointerCapture(event.pointerId)
    pointer.current = { id: event.pointerId, x: event.clientX, y: event.clientY, item, resize }
  }

  function movePointer(event: PointerEvent<HTMLElement>) {
    const gesture = pointer.current
    if (!editing || !gesture || gesture.id !== event.pointerId) return
    const dx = Math.round((event.clientX - gesture.x) / ((width + gap) / columns))
    const dy = Math.round((event.clientY - gesture.y) / (rowHeight + gap))
    const { item } = gesture
    const next = gesture.resize
      ? { ...item, w: item.w + dx, h: item.h + dy }
      : { ...item, x: item.x + dx, y: item.y + dy }
    setLayout(placements.map(previous => previous.i === item.i ? next : previous), item.i)
  }

  function stopPointer(event: PointerEvent<HTMLElement>) {
    if (pointer.current?.id === event.pointerId) pointer.current = null
  }

  function finish() {
    if (!draft) return
    try {
      localStorage.setItem(storageKey, JSON.stringify(draft))
      setSaved(draft)
      setDraft(undefined)
      setStatus('Trial layout saved.')
    } catch {
      setStatus('Couldn’t save the layout. Your edits are still here.')
    }
  }

  const cards = placements.map(item => <div key={item.i} className={engine === 'css' ? 'css-grid-placement' : undefined}
    style={engine === 'css' && !narrow ? { gridColumn: `${item.x + 1} / span ${item.w}`, gridRow: `${item.y + 1} / span ${item.h}` } : undefined}>
    <article className="trial-card">
      <strong>Card {item.i}</strong>
      <Button disabled={!editing || narrow} className="grid-handle"
        aria-label={`Position card ${item.i}`} aria-describedby="trial-grid-help"
        onFocus={() => setInspectedId(item.i)} onKeyDown={event => keyboard(event, item)}
        onPointerDown={event => startPointer(event, item, false)} onPointerMove={movePointer}
        onLostPointerCapture={stopPointer}
        onClick={event => {
          if (event.detail === 0) setStatus(`Card ${item.i}. Use arrows to move or Shift and arrows to resize.`)
        }}>Move</Button>
      {editing && !narrow && engine === 'css' && <span className="trial-resize" aria-hidden="true"
        onPointerDown={event => startPointer(event, item, true)} onPointerMove={movePointer}
        onLostPointerCapture={stopPointer} />}
    </article>
  </div>)

  return <Card>
    <h2>Dashboard grid trial</h2>
    <FrameSample key={engine} requestedAt={requestedAt} ready={mounted}
      instruction="Drag or resize a card for 10 seconds." />
    <div className="gallery-actions">
      <label>Engine <select value={engine} onChange={event => changeEngine(event.target.value === 'css' ? 'css' : 'react')}>
        <option value="react">React Grid Layout</option><option value="css">CSS Grid</option>
      </select></label>
      {editing ? <>
        <Button className="primary" onClick={finish}>Done</Button>
        <Button onClick={() => { setDraft(undefined); setStatus('Trial edits discarded.') }}>Cancel</Button>
        <Button onClick={() => { setDraft(seedGrid()); setStatus('Default arrangement loaded into the draft.') }}>Reset draft</Button>
      </> : <Button disabled={narrow} onClick={() => { setDraft(saved); setStatus('') }}>Customize</Button>}
    </div>
    <p id="trial-grid-help" className="muted">{narrow ? 'Compact preview. Widen the window to edit.' : 'Drag Move or the corner grip. With Move focused, use arrows to move or Shift and arrows to resize.'}</p>
    <div className="gallery-actions">
      <label>Inspect card <select value={inspectedId} onChange={event => setInspectedId(event.target.value)}>
        {placements.map(item => <option key={item.i} value={item.i}>Card {item.i}</option>)}
      </select></label>
      {inspected && <output className="muted" aria-label="Grid placement">
        {editing ? 'Draft' : 'Saved'} wide placement · Column {inspected.x + 1}, row {inspected.y + 1} · {inspected.w} × {inspected.h} cells
      </output>}
    </div>
    <p role="status" className="muted trial-readback">{status}</p>
    <div ref={containerRef} role="region" aria-label="Dashboard grid">
      {mounted && !narrow && engine === 'react' ?
        <ReactGridLayout width={width} layout={placements.map(item => ({ ...item, minW: 2, minH: 2, maxH: 8 }))}
          gridConfig={{ cols: columns, rowHeight, margin: [gap, gap], containerPadding: [0, 0] }}
          compactor={fixedGrid}
          dragConfig={{ enabled: editing, handle: '.grid-handle' }} resizeConfig={{ enabled: editing }}
          onDragStop={(layout, before, after) => editing && setLayout(layout, after?.i ?? before?.i)}
          onResizeStop={(layout, before, after) => editing && setLayout(layout, after?.i ?? before?.i)}>
          {cards}
        </ReactGridLayout> : <div className={narrow ? 'trial-grid narrow' : 'trial-grid'}>{cards}</div>}
    </div>
  </Card>
}

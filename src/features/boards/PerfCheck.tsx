// Development-only performance check (`#boards/perf`): the real board canvas
// with 500 synthetic cards held in memory (nothing is written). Pan or drag
// for ten seconds and read the p95 frame interval. Owner: Agent I.
import { useMemo, useRef, useState } from 'react'
import { Button } from '../../components/ui'
import { BoardCanvas } from './BoardCanvas'
import type { BoardView, Item, ItemChange, ItemKind } from './contracts'

const kinds: ItemKind[] = ['label', 'shape', 'code', 'table', 'decision_log', 'column']
const content: Partial<Record<ItemKind, unknown>> = {
  label: { text: 'Synthetic card', style: 'text' },
  shape: { text: 'Service', shape: 'rounded', tone: 'violet' },
  code: { title: 'snippet', language: 'ts', code: 'const answer = 42' },
  table: { title: 'Latency', columns: ['Queue', 'p95'], rows: [['jobs', '18 ms']] },
  decision_log: { title: 'Decisions', entries: [] },
  column: { title: 'Column' },
}

/** A synthetic board of `size` cards in a grid. Exported for tests. */
export function syntheticBoard(size: number): BoardView {
  const boardId = '00000000-0000-4000-8000-00000000b0a1'
  const items: Item[] = Array.from({ length: size }, (_, index) => {
    const kind = kinds[index % kinds.length]
    return {
      id: `00000000-0000-4000-8000-${String(index + 1).padStart(12, '0')}`, boardId, kind, targetId: null, state: 'content',
      entity: null, parentItemId: null, content: content[kind], x: index % 25 * 288, y: Math.floor(index / 25) * 176,
      width: 256, height: kind === 'column' ? 160 : 144, z: index + 1, createdAt: 0, updatedAt: 0, revision: 0,
    }
  })
  return {
    board: {
      id: boardId, title: 'Performance check', parentBoardId: null, kind: 'space', pinned: false, sortOrder: 0, pinOrder: 0,
      projectId: null, projectName: null, cardCount: size, childCount: 0, updatedAt: 0, archivedAt: null, revision: 0,
    },
    viewport: { x: 24, y: 24, zoom: .6 }, crumbs: [{ id: boardId, title: 'Performance check' }], items, connectors: [], isProjectRoot: false,
  }
}

export const p95 = (samples: readonly number[]) => [...samples].sort((a, b) => a - b)[Math.ceil(samples.length * .95) - 1]

export default function PerfCheck() {
  const [size, setSize] = useState(500)
  const [view, setView] = useState(() => syntheticBoard(500))
  const [selection, setSelection] = useState<ReadonlySet<string>>(new Set())
  const [result, setResult] = useState('')
  const running = useRef(false)
  const actions = useMemo(() => ({ open: () => {}, toggleTask: () => {}, convertInbox: () => {}, openLink: () => {} }), [])

  function apply(changes: ItemChange[]) {
    setView(current => ({
      ...current,
      items: current.items.map(item => {
        const change = changes.find(entry => entry.id === item.id)
        return change ? { ...item, ...Object.fromEntries(Object.entries(change).filter(([key]) => key !== 'expectedRevision')), revision: item.revision + 1 } : item
      }),
    }))
    return Promise.resolve()
  }

  function sample() {
    if (running.current) return
    running.current = true
    setResult('Pan, zoom or drag cards for 10 seconds…')
    const samples: number[] = []
    let start: number | undefined
    let previous: number | undefined
    const frame = (now: number) => {
      start ??= now
      if (previous !== undefined) samples.push(now - previous)
      previous = now
      if (now - start < 10_000) { requestAnimationFrame(frame); return }
      running.current = false
      const value = p95(samples)
      setResult(value === undefined ? 'No frames recorded.' : `p95 ${value.toFixed(1)} ms over ${samples.length} frames at ${window.innerWidth} px (${size} cards). Target ≤ 33 ms.`)
    }
    requestAnimationFrame(frame)
  }

  return <section aria-labelledby="perf-title" className="board-page">
    <h1 id="perf-title" tabIndex={-1}>Board performance check</h1>
    <p className="muted small">Development only. Synthetic cards in memory; nothing is saved.</p>
    <div className="form-actions">
      <label>Cards <select value={size} onChange={event => { const next = Number(event.target.value); setSize(next); setView(syntheticBoard(next)) }}>
        <option value={50}>50</option><option value={500}>500</option></select></label>
      <Button onClick={sample}>Sample frame intervals</Button>
      <p role="status" className="muted small">{result}</p>
    </div>
    <BoardCanvas key={size} view={view} snapping connecting={false} selection={selection} selectedConnector={null}
      onSelect={items => setSelection(items)} onCommit={apply} onViewport={() => {}} onConnect={() => {}} actions={actions} />
  </section>
}

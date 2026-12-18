import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { BoardActions, CardFace, type CardActions } from '../features/boards/cards'
import {
  codeContent, decisionLogContent, isBoardView, isBoardsOverview, isItem, labelContent, referenceContent, shapeContent,
  tableContent, validContent, type BoardView, type Item,
} from '../features/boards/contracts'
import {
  arrowStep, commitChanges, containerAt, dragPositions, fitView, frameAround, freeSpot, placed, readingOrder, snap, snapRect,
  stackZ, zoomAt,
} from '../features/boards/geometry'
import { ItemList } from '../features/boards/ItemList'
import { entityHref, itemStatus, itemTitle } from '../features/boards/labels'
import { p95, syntheticBoard } from '../features/boards/PerfCheck'
import { applyChanges, boardKey, mergeGeometry, withTaskStatus } from '../features/boards/query'
import { BoardsList } from '../features/boards/BoardsList'
import { PinnedBoardsWidget } from '../features/boards/widgets'

// Synthetic records only.
const board = '00000000-0000-4000-8000-0000000000b1'
const id = (n: number) => `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`

function item(n: number, extra: Partial<Item> = {}): Item {
  return {
    id: id(n), boardId: board, kind: 'label', targetId: null, state: 'content', entity: null, parentItemId: null,
    content: { text: `Card ${n}`, style: 'text' }, x: 0, y: 0, width: 240, height: 80, z: n, createdAt: 1, updatedAt: 1, revision: 0,
    ...extra,
  }
}

const taskEntity = (n: number, status: 'open' | 'completed' = 'open') => ({
  type: 'task' as const, id: id(900 + n), title: 'Measure queue latency', status, priority: 1 as const, dueDate: '2027-01-15',
  plannedDate: null, listName: 'Siamux', areaColor: 'projects', projectId: null, revision: 2,
})

function view(items: Item[], connectors: BoardView['connectors'] = []): BoardView {
  return {
    board: {
      id: board, title: 'Siamux', parentBoardId: null, kind: 'project', pinned: true, sortOrder: 0, pinOrder: 1,
      projectId: id(500), projectName: 'Siamux', cardCount: items.length, childCount: 0, updatedAt: 1, archivedAt: null, revision: 3,
    },
    viewport: { x: 0, y: 0, zoom: 1 }, crumbs: [{ id: board, title: 'Siamux' }], items, connectors, isProjectRoot: true,
  }
}

describe('board contract guards', () => {
  it('accepts a realistic board and refuses inconsistent ones', () => {
    const task = item(1, { kind: 'task', targetId: id(901), state: 'ok', entity: taskEntity(1), content: {} })
    const missing = item(2, { kind: 'note', state: 'missing', content: {} })
    const connector = {
      id: id(50), boardId: board, fromItemId: id(1), toItemId: id(2), label: 'blocks', style: 'arrow',
      createdAt: 1, updatedAt: 1, revision: 0,
    }
    expect(isBoardView(view([task, missing], [connector as never]))).toBe(true)
    // A connector to an item not on the board.
    expect(isBoardView(view([task], [connector as never]))).toBe(false)
    // Duplicate placement ids.
    expect(isBoardView(view([task, task]))).toBe(false)
    // Breadcrumbs must end at the board.
    expect(isBoardView({ ...view([task]), crumbs: [{ id: id(3), title: 'x' }] })).toBe(false)
  })

  it('keeps reference and content states consistent', () => {
    expect(isItem(item(1))).toBe(true)
    expect(isItem(item(1, { state: 'ok' }))).toBe(false)
    expect(isItem(item(1, { kind: 'task', state: 'missing', targetId: id(9), content: {} }))).toBe(false)
    expect(isItem(item(1, { kind: 'task', state: 'ok', targetId: id(9), entity: { ...taskEntity(1), type: 'note' } as never }))).toBe(false)
    expect(isItem(item(1, { x: 1.5 }))).toBe(false)
    expect(isBoardsOverview({ spaces: [], pinned: [], projects: [], archived: [] })).toBe(true)
    expect(isBoardsOverview({ spaces: [] })).toBe(false)
  })

  it('validates content like the backend', () => {
    expect(labelContent({ text: 'Overview', style: 'heading' })).toBeTruthy()
    expect(labelContent({ text: ' ', style: 'heading' })).toBeUndefined()
    expect(labelContent({ text: 'x', style: 'text', extra: 1 })).toBeUndefined()
    expect(codeContent({ title: '', language: 'rust', code: 'x'.repeat(20_001) })).toBeUndefined()
    expect(tableContent({ title: '', columns: ['a', 'b'], rows: [['1']] })).toBeUndefined()
    expect(tableContent({ title: '', columns: ['a'], rows: [['1']] })).toEqual({ title: '', columns: ['a'], rows: [['1']] })
    expect(shapeContent({ text: 'API', shape: 'star', tone: 'violet' })).toBeUndefined()
    expect(decisionLogContent({ title: 'D', entries: [{ id: id(1), title: 'Lease', status: 'accepted' }] })?.entries[0])
      .toEqual({ id: id(1), title: 'Lease', status: 'accepted', detail: '', date: null })
    expect(decisionLogContent({ title: 'D', entries: [{ id: id(1), title: 'a', status: 'accepted' }, { id: id(1), title: 'b', status: 'accepted' }] }))
      .toBeUndefined()
    expect(referenceContent({})).toEqual({})
    expect(referenceContent({ caption: 'x'.repeat(501) })).toBeUndefined()
    expect(validContent('column', { title: 'To do' })).toBe(true)
    expect(validContent('group', { title: '' })).toBe(false)
  })
})

describe('board geometry', () => {
  it('snaps to the 16 px grid within the stored bounds', () => {
    expect(snap(23)).toBe(16)
    expect(snap(25)).toBe(32)
    expect(snapRect({ x: 3, y: -9, width: 10, height: 5 })).toEqual({ x: 0, y: -16, width: 48, height: 32 })
    expect(snapRect({ x: 3.4, y: 2_000_000, width: 9000, height: 100 }, false)).toEqual({ x: 3, y: 1_000_000, width: 4000, height: 100 })
  })

  it('moves members with their container and assigns dropped cards to containers', () => {
    const column = placed(item(1, { kind: 'column', content: { title: 'Doing' }, x: 0, y: 0, width: 300, height: 400, z: 1 }))
    const member = placed(item(2, { parentItemId: id(1), x: 16, y: 48, z: 2 }))
    const loose = placed(item(3, { x: 608, y: 0, z: 3 }))
    const items = [column, member, loose]
    const moved = dragPositions(items, new Map([[id(1), { x: 100, y: 20 }]]))
    expect(moved.get(id(2))).toEqual({ x: 116, y: 68 })
    expect(containerAt(items, 'label', { x: 20, y: 100, width: 100, height: 40 })).toBe(id(1))
    expect(containerAt(items, 'group', { x: 20, y: 100, width: 100, height: 40 })).toBeNull()
    // Dropping the loose card into the column joins it; dragging the member out leaves it.
    expect(commitChanges(items, new Map([[id(3), { x: 32, y: 160, width: 240, height: 80 }]]), new Set([id(3)])))
      .toEqual([{ id: id(3), expectedRevision: 0, x: 32, y: 160, parentItemId: id(1) }])
    expect(commitChanges(items, new Map([[id(2), { x: 800, y: 0, width: 240, height: 80 }]]), new Set([id(2)])))
      .toEqual([{ id: id(2), expectedRevision: 0, x: 800, y: 0, parentItemId: null }])
    // A member carried by its container keeps it; an unchanged rect is no change.
    expect(commitChanges(items, new Map([[id(1), { x: 96, y: 16, width: 300, height: 400 }], [id(2), { x: 112, y: 64, width: 240, height: 80 }]]), new Set([id(1)]))
      .map(change => change.parentItemId)).toEqual([undefined, undefined])
    expect(commitChanges(items, new Map([[id(3), { x: 608, y: 0, width: 240, height: 80 }]]))).toEqual([])
  })

  it('finds free spots, fits, zooms and steps by keyboard', () => {
    const taken = [{ x: 0, y: 0, width: 240, height: 80 }]
    const spot = freeSpot(taken, { width: 240, height: 80 }, { x: 0, y: 0 })
    expect(spot.x >= 240 || spot.y >= 80).toBe(true)
    expect(freeSpot([], { width: 240, height: 80 }, { x: 5, y: 5 })).toEqual({ x: 0, y: 0 })
    const fit = fitView([{ x: 0, y: 0, width: 1000, height: 500 }], 600, 400)
    expect(fit.zoom).toBeLessThan(1)
    expect(fitView([], 600, 400)).toEqual({ x: 48, y: 48, zoom: 1 })
    expect(zoomAt({ x: 0, y: 0, zoom: 1 }, 100, 100, 10).zoom).toBe(2)
    expect(zoomAt({ x: 0, y: 0, zoom: 1 }, 100, 100, 2)).toEqual({ zoom: 2, x: -100, y: -100 })
    expect(arrowStep('ArrowLeft', false)).toEqual({ dx: -16, dy: 0 })
    expect(arrowStep('ArrowDown', true)).toEqual({ dx: 0, dy: 64 })
    expect(arrowStep('a', false)).toBeUndefined()
    expect(stackZ([{ z: 3 }, { z: -2 }], true)).toBe(4)
    expect(stackZ([{ z: 3 }, { z: -2 }], false)).toBe(-3)
    expect(frameAround([{ x: 32, y: 64, width: 100, height: 100 }])).toEqual({ x: 0, y: 0, width: 160, height: 192 })
  })

  it('lists containers before members, then in reading order', () => {
    const items = [
      placed(item(1, { x: 400, y: 0 })),
      placed(item(2, { kind: 'group', content: { title: 'G' }, x: 0, y: 200 })),
      placed(item(3, { parentItemId: id(2), x: 10, y: 250 })),
      placed(item(4, { x: 0, y: 0 })),
    ]
    expect(readingOrder(items).map(entry => entry.id)).toEqual([id(4), id(1), id(2), id(3)])
  })
})

describe('board cache updates', () => {
  const base = view([item(1), item(2, { kind: 'task', targetId: id(901), state: 'ok', entity: taskEntity(1), content: {} }),
    item(3, { kind: 'task', targetId: id(901), state: 'ok', entity: taskEntity(1), content: {} })])

  it('applies optimistic geometry and merges confirmations without regressing', () => {
    const moved = applyChanges(base, [{ id: id(1), expectedRevision: 0, x: 32, parentItemId: null }])!
    expect(moved.items[0]).toMatchObject({ x: 32, y: 0, parentItemId: null })
    const confirmed = mergeGeometry(moved, [{ id: id(1), parentItemId: null, x: 48, y: 0, width: 240, height: 80, z: 1, updatedAt: 2, revision: 1 }])!
    expect(confirmed.items[0]).toMatchObject({ x: 48, revision: 1 })
    const stale = mergeGeometry(confirmed, [{ id: id(1), parentItemId: null, x: 0, y: 0, width: 240, height: 80, z: 1, updatedAt: 1, revision: 0 }])!
    expect(stale.items[0].x).toBe(48)
  })

  it('shows one completion on every placement of a task', () => {
    const done = withTaskStatus(base, id(901), 'completed')!
    expect(done.items.filter(entry => entry.entity?.type === 'task' && entry.entity.status === 'completed')).toHaveLength(2)
    expect(withTaskStatus(base, id(999), 'completed')).toBe(base)
  })
})

describe('board labels', () => {
  it('labels and links M4 topic, Explore and collection cards', () => {
    const topic = item(11, { kind: 'learning_topic', targetId: id(911), state: 'ok', content: {},
      entity: { type: 'learning_topic', id: id(911), title: 'Compilers', state: 'in_progress', nextStep: 'Read chapter 2' } })
    const place = item(12, { kind: 'explore_item', targetId: id(912), state: 'ok', content: {},
      entity: { type: 'explore_item', id: id(912), title: 'Somi Cafe', category: 'restaurant', state: 'saved', imageAttachmentId: null } })
    const shelf = item(13, { kind: 'collection', targetId: id(913), state: 'ok', content: {},
      entity: { type: 'collection', id: id(913), title: 'Systems reading', resourceCount: 1 } })
    for (const card of [topic, place, shelf]) expect(isItem(card)).toBe(true)
    expect(isItem({ ...shelf, entity: { type: 'collection', id: id(913), title: 'x' } })).toBe(false)
    expect([itemTitle(topic), itemStatus(topic), entityHref(topic)]).toEqual(['Compilers', 'in progress', `#learning/${id(911)}`])
    expect([itemStatus(place), entityHref(place)]).toEqual(['Saved', `#explore/${id(912)}`])
    expect([itemStatus(shelf), entityHref(shelf)]).toEqual(['1 resource', `#library/collection/${id(913)}`])
    expect(itemTitle(item(14, { kind: 'learning_topic', state: 'missing', content: {} }))).toBe('Missing topic')
  })
  it('names cards from their record or content', () => {
    expect(itemTitle(item(1))).toBe('Card 1')
    expect(itemTitle(item(2, { kind: 'task', state: 'missing', content: {} }))).toBe('Missing task')
    const task = item(3, { kind: 'task', targetId: id(901), state: 'ok', entity: taskEntity(1, 'completed'), content: {} })
    expect(itemStatus(task)).toBe('Completed · due 2027-01-15 · Siamux')
    expect(entityHref(task)).toBe(`#tasks/${id(901)}`)
    expect(entityHref(item(4))).toBeUndefined()
    expect(itemStatus(item(5, { kind: 'decision_log', content: { title: 'D', entries: [] } }))).toBe('0 decisions')
  })
})

describe('board performance fixture', () => {
  it('builds 500 valid synthetic cards and computes the p95 frame interval', () => {
    const synthetic = syntheticBoard(500)
    expect(synthetic.items).toHaveLength(500)
    expect(isBoardView(synthetic)).toBe(true)
    expect(p95(Array.from({ length: 100 }, (_, index) => index + 1))).toBe(95)
  })
})

const actions: CardActions = {
  open: () => {}, toggleTask: () => {}, convertInbox: () => {}, openLink: () => {}, resize: () => {}, resizeStart: () => {},
  members: () => 0, readOnly: false,
}

function render(node: ReactNode, seed?: (client: QueryClient) => void) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed?.(client)
  return renderToString(<QueryClientProvider client={client}><BoardActions.Provider value={actions}>{node}</BoardActions.Provider></QueryClientProvider>)
    .replaceAll('<!-- -->', '')
}

describe('board surfaces render', () => {
  it('renders live task, missing, content and inbox cards', () => {
    const task = render(<CardFace item={item(1, { kind: 'task', targetId: id(901), state: 'ok', entity: taskEntity(1), content: {} })} />)
    expect(task).toContain('aria-label="Complete Measure queue latency"')
    expect(task).toContain('Due 2027-01-15')
    expect(render(<CardFace item={item(2, { kind: 'note', state: 'missing', content: {} })} />)).toContain('This note was deleted.')
    const table = render(<CardFace item={item(3, { kind: 'table', content: { title: 'Latency', columns: ['Queue', 'p95'], rows: [['jobs', '18 ms']] } })} />)
    expect(table).toContain('<th scope="col">p95</th>')
    const inbox = render(<CardFace item={item(4, { kind: 'inbox_item', targetId: id(904), state: 'ok', content: {},
      entity: { type: 'inbox_item', id: id(904), text: 'Read the Raft paper', url: null, state: 'inbox', private: false, attachmentName: null } })} />)
    expect(inbox).toContain('Make task')
  })

  it('renders the list alternative with move, resize and connector controls', () => {
    const html = render(<ItemList view={view([item(1), item(2)])} onOpen={() => {}} commit={() => {}} readOnly={false}
      placement={{ remove: () => {}, stack: () => {}, leaveContainer: () => {} }}
      connectors={{ create: () => {}, edit: () => {}, remove: () => {} }} />)
    expect(html).toContain('aria-label="Move Card 1 left"')
    expect(html).toContain('aria-label="Make Card 2 wider"')
    expect(html).toContain('Add connector')
  })

  it('renders the boards list and the pinned boards widget from shared data', () => {
    const overview = { spaces: [], pinned: [view([]).board], projects: [], archived: [] }
    const seed = (client: QueryClient) => client.setQueryData(['boards', 'overview'], overview)
    expect(render(<BoardsList />, seed)).toContain('No spaces yet')
    const widget = render(<PinnedBoardsWidget config={{ title: 'Pinned boards', limit: 6 }} />, seed)
    expect(widget).toContain(`href="#boards/${board}"`)
    expect(widget).toContain('0 cards')
    expect(boardKey(board)).toEqual(['boards', 'board', board])
  })
})

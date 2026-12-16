import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/layout.json'
import taskFixtures from '../../contracts/fixtures/tasks.json'
import type { Task, TaskList } from '../lib/contracts'
import { isLayout, isLayoutWidget, isNavigation, type Layout, type LayoutWidget, type Rect } from '../features/home/contract'
import {
  addWidget, createEditorStore, duplicateWidget, editorReducer, isDirty, removeWidget, setRect, toDraft, updateWidget,
  viewMode, type Editor, type LimitsOf, type SizeOf,
} from '../features/home/draft'
import {
  breakpointFor, cellWidth, defaultRect, deriveCompact, firstFree, fits, keyboardMove, keyboardResize, limitsFor, moveTo,
  placementsAt, resizeTo, snap, stackOrder, validItems, type Item,
} from '../features/home/geometry'
import { mergeNavigation, moveEntry } from '../features/home/navigation'
import { pickerMatches } from '../features/home/WidgetPicker'
import { loadWidget, widgetType, widgetTypes } from '../widgets/catalog'
import {
  decodeDeadlinesWidget, decodeLimitWidget, decodeQuickLinksWidget, decodeTaskListWidget, decodeTaskWidget, MAX_QUICK_LINKS,
  validLinkUrl,
} from '../widgets/registry'
import { normalizeUrl } from '../widgets/QuickLinksWidget'
import { deadlineSelection, prioritySelection, taskListSelection, todayProgress } from '../widgets/taskViews'

const defaultLayout = fixtures.defaultLayout as Layout
const limitsOf: LimitsOf = (typeId, breakpoint) => limitsFor(widgetType(typeId)?.size, breakpoint)
const sizeOf: SizeOf = (typeId, breakpoint) => defaultRect(widgetType(typeId)?.size, breakpoint)
const rect = (x: number, y: number, w: number, h: number): Rect => ({ x, y, w, h })
const item = (id: string, r: Rect): Item => ({ id, rect: r })

describe('layout wire contract', () => {
  it('accepts the shared native fixtures', () => {
    expect(isLayout(fixtures.defaultLayout)).toBe(true)
    expect(isLayout(fixtures.savedLayout)).toBe(true)
    expect(isNavigation(fixtures.navigation)).toBe(true)
    expect(isNavigation(fixtures.invalidNavigation[4])).toBe(false)
  })

  it('rejects malformed widgets', () => {
    const widget = fixtures.defaultLayout.widgets[0]
    expect(isLayoutWidget(widget)).toBe(true)
    for (const patch of [{ id: 'x' }, { typeId: 'Bad Type' }, { config: [] }, { extra: 1 }, { placements: { wide: rect(0, 0, 0, 1), compact: null } }]) {
      expect(isLayoutWidget({ ...widget, ...patch })).toBe(false)
    }
  })

  it('decodes every default widget with a registered type and keeps sizes within limits', () => {
    for (const widget of defaultLayout.widgets) {
      const loaded = loadWidget(widget.typeId, widget.configVersion, widget.config)
      expect(loaded, widget.typeId).toBeDefined()
      const limits = limitsOf(widget.typeId, 'wide')
      const { w, h } = widget.placements.wide
      expect(w >= limits.minW && w <= limits.maxW && h >= limits.minH && h <= limits.maxH, widget.typeId).toBe(true)
    }
    expect(validItems(placementsAt(defaultLayout.widgets, 'wide', limitsOf), 'wide')).toBe(true)
  })

  it('keeps an unknown widget type unavailable without touching its configuration', () => {
    const future = fixtures.savedLayout.widgets[1]
    expect(loadWidget(future.typeId, future.configVersion, future.config)).toBeUndefined()
    expect(loadWidget('tasks', 99, {})).toBeUndefined()
  })

  it('registers only real types with valid defaults', () => {
    expect(new Set(widgetTypes.map(type => type.id)).size).toBe(widgetTypes.length)
    for (const type of widgetTypes) expect(type.decode(type.version, type.defaultConfig()), type.id).toBeDefined()
  })
})

describe('widget config decoders', () => {
  const v2 = { title: 'Errands', scope: { kind: 'list', id: '00000000-0000-4000-8000-000000000002' }, filter: 'open', limit: 5, showCompleted: true }

  it('migrates version 1 task widgets and keeps the legacy decoder strict', () => {
    expect(decodeTaskListWidget(1, { title: 'Today', filter: 'today', limit: 8 }))
      .toEqual({ title: 'Today', scope: { kind: 'all' }, filter: 'today', limit: 8, showCompleted: false })
    expect(decodeTaskListWidget(1, { title: 'Today', filter: 'overdue', limit: 8 })).toBeUndefined()
    expect(decodeTaskWidget(2, { title: 'Today', filter: 'today', limit: 8 })).toBeUndefined()
    expect(decodeTaskListWidget(2, v2)).toEqual(v2)
    expect(decodeTaskListWidget(3, v2)).toBeUndefined()
    for (const patch of [{ scope: { kind: 'list' } }, { scope: { kind: 'area', id: 'nope' } }, { scope: { kind: 'all', id: 'x' } },
      { filter: 'someday' }, { limit: 0 }, { limit: 2.5 }, { showCompleted: 'yes' }, { title: ' ' }, { extra: true }]) {
      expect(decodeTaskListWidget(2, { ...v2, ...patch }), JSON.stringify(patch)).toBeUndefined()
    }
  })

  it('validates limits, deadlines and quick links', () => {
    expect(decodeLimitWidget(1, { title: 'Focus', limit: 8 })).toEqual({ title: 'Focus', limit: 8 })
    expect(decodeLimitWidget(1, { title: 'Focus', limit: 51 })).toBeUndefined()
    expect(decodeDeadlinesWidget(1, { title: 'Due', days: 14, limit: 8, includeOverdue: false })).toBeDefined()
    expect(decodeDeadlinesWidget(1, { title: 'Due', days: 0, limit: 8, includeOverdue: false })).toBeUndefined()
    expect(decodeDeadlinesWidget(1, { title: 'Due', days: 91, limit: 8, includeOverdue: false })).toBeUndefined()
    const link = { label: 'Docs', url: 'https://example.com/docs' }
    expect(decodeQuickLinksWidget(1, { title: 'Links', links: [link] })).toEqual({ title: 'Links', links: [link] })
    expect(decodeQuickLinksWidget(1, { title: 'Links', links: Array(MAX_QUICK_LINKS + 1).fill(link) })).toBeUndefined()
    for (const url of ['javascript:alert(1)', 'file:///etc/hosts', 'https://user:pw@example.com', 'example.com', `https://a.com/${'x'.repeat(2048)}`]) {
      expect(validLinkUrl(url), url).toBe(false)
      expect(decodeQuickLinksWidget(1, { title: 'Links', links: [{ label: 'x', url }] })).toBeUndefined()
    }
    expect(decodeQuickLinksWidget(1, { title: 'Links', links: [{ label: '', url: link.url }] })).toBeUndefined()
    expect(normalizeUrl(' example.com/a ')).toBe('https://example.com/a')
    expect(normalizeUrl('http://example.com')).toBe('http://example.com')
  })
})

describe('grid geometry', () => {
  it('snaps pointer deltas to whole cells', () => {
    expect(snap(0, 40)).toBe(0)
    expect(snap(25, 40)).toBe(0)
    expect(snap(27, 40)).toBe(1)
    expect(snap(-110, 40)).toBe(-2)
    expect(cellWidth(12 * 50 + 11 * 12, 'wide')).toBe(50)
  })

  it('rejects collisions and out-of-bounds moves', () => {
    const others = [item('b', rect(4, 0, 4, 4))]
    expect(fits(rect(0, 0, 4, 4), others, 'wide')).toBe(true)
    expect(fits(rect(1, 0, 4, 4), others, 'wide')).toBe(false)
    expect(fits(rect(9, 0, 4, 4), [], 'wide')).toBe(false)
    expect(fits(rect(3, 0, 4, 4), [], 'compact')).toBe(false)
    expect(moveTo(rect(0, 0, 4, 4), 2, 0, others, 'a', 'wide')).toBeUndefined()
    expect(moveTo(rect(0, 0, 4, 4), 0, 5, others, 'a', 'wide')).toEqual(rect(0, 5, 4, 4))
    // Clamped to the grid edge rather than rejected.
    expect(moveTo(rect(0, 5, 4, 4), 20, 0, others, 'a', 'wide')).toEqual(rect(8, 5, 4, 4))
  })

  it('resizes within type limits and never into a neighbour', () => {
    const limits = { minW: 3, maxW: 6, minH: 4, maxH: 10 }
    expect(resizeTo(rect(0, 0, 4, 4), -5, -5, limits, [], 'a', 'wide')).toEqual(rect(0, 0, 3, 4))
    expect(resizeTo(rect(0, 0, 4, 4), 9, 9, limits, [], 'a', 'wide')).toEqual(rect(0, 0, 6, 10))
    expect(resizeTo(rect(0, 0, 4, 4), 2, 0, limits, [item('b', rect(5, 0, 2, 2))], 'a', 'wide')).toBeUndefined()
  })

  it('moves and resizes by keyboard, jumping over neighbours', () => {
    const others = [item('b', rect(4, 0, 4, 4))]
    expect(keyboardMove(rect(0, 0, 4, 4), 1, 0, [item('b', rect(5, 0, 4, 4))], 'a', 'wide')).toEqual({ ok: true, rect: rect(1, 0, 4, 4) })
    expect(keyboardMove(rect(0, 0, 4, 4), 1, 0, others, 'a', 'wide')).toEqual({ ok: true, rect: rect(8, 0, 4, 4) })
    expect(keyboardMove(rect(0, 0, 4, 4), 1, 0, [item('b', rect(4, 0, 4, 4)), item('c', rect(8, 0, 4, 4))], 'a', 'wide'))
      .toEqual({ ok: false, reason: 'blocked' })
    expect(keyboardMove(rect(0, 0, 4, 4), -1, 0, others, 'a', 'wide')).toEqual({ ok: false, reason: 'edge' })
    expect(keyboardMove(rect(4, 5, 4, 4), 0, -1, others, 'a', 'wide')).toEqual({ ok: true, rect: rect(4, 4, 4, 4) })
    expect(keyboardMove(rect(4, 4, 4, 4), 0, -1, others, 'a', 'wide')).toEqual({ ok: false, reason: 'blocked' })
    expect(keyboardMove(rect(0, 4, 4, 2), 1, 0, [item('b', rect(4, 4, 4, 2))], 'a', 'wide')).toEqual({ ok: true, rect: rect(8, 4, 4, 2) })
    const limits = { minW: 2, maxW: 6, minH: 2, maxH: 8 }
    expect(keyboardResize(rect(0, 0, 4, 4), 1, 0, limits, [], 'a', 'wide')).toEqual({ ok: true, rect: rect(0, 0, 5, 4) })
    expect(keyboardResize(rect(0, 0, 2, 4), -1, 0, limits, [], 'a', 'wide')).toEqual({ ok: false, reason: 'limit' })
    expect(keyboardResize(rect(0, 0, 4, 4), 1, 0, limits, others, 'a', 'wide')).toEqual({ ok: false, reason: 'blocked' })
    expect(keyboardResize(rect(8, 0, 4, 4), 1, 0, limits, [], 'a', 'wide')).toEqual({ ok: false, reason: 'edge' })
  })

  it('finds the first free slot and halves column limits at compact width', () => {
    expect(firstFree([item('a', rect(0, 0, 6, 4))], 6, 4, 'wide')).toEqual(rect(6, 0, 6, 4))
    expect(firstFree([item('a', rect(0, 0, 12, 4))], 6, 4, 'wide')).toEqual(rect(0, 4, 6, 4))
    expect(firstFree([], 13, 4, 'wide')).toBeUndefined()
    expect(limitsFor({ minColumns: 3, defaultColumns: 6, maxColumns: 12 }, 'compact')).toEqual({ minW: 2, maxW: 6, minH: 3, maxH: 24 })
    expect(breakpointFor(1138)).toBe('wide')
    expect(breakpointFor(732)).toBe('compact')
    expect(breakpointFor(400)).toBe('stacked')
  })

  it('derives compact placements deterministically without overlap', () => {
    const items = defaultLayout.widgets.map(widget => ({ id: widget.id, wide: widget.placements.wide, limits: limitsOf(widget.typeId, 'compact') }))
    const first = deriveCompact(items)
    const second = deriveCompact([...items].reverse())
    expect([...first]).toEqual([...second].sort((a, b) => items.findIndex(i => i.id === a[0]) - items.findIndex(i => i.id === b[0])))
    const derived = [...first].map(([id, r]) => item(id, r))
    expect(validItems(derived, 'compact')).toBe(true)
    expect(derived.every(entry => entry.rect.x + entry.rect.w <= 6)).toBe(true)
    // Reading order is preserved: the first wide row precedes the second.
    expect(first.get(defaultLayout.widgets[0].id)!.y).toBe(0)
    expect(first.get(defaultLayout.widgets[3].id)!.y).toBeGreaterThanOrEqual(first.get(defaultLayout.widgets[0].id)!.y + 1)
  })

  it('orders the stacked column with pinned widgets first', () => {
    const widgets = defaultLayout.widgets.map((widget, index) => ({ ...widget, pinned: index === 4 }))
    const order = stackOrder(widgets, placementsAt(widgets, 'wide', limitsOf))
    expect(order[0]).toBe(widgets[4].id)
    expect(order.slice(1)).toEqual([0, 1, 2, 3].map(index => widgets[index].id))
  })
})

describe('customize draft', () => {
  const begin = () => editorReducer(viewMode, { type: 'begin', layout: defaultLayout }) as Extract<Editor, { mode: 'edit' }>

  it('keeps the draft across gestures, commits on Done and restores on Cancel', () => {
    let state: Editor = begin()
    expect(isDirty(state)).toBe(false)
    const moved = setRect(defaultLayout.widgets, defaultLayout.widgets[3].id, 'wide', rect(0, 15, 6, 7), limitsOf)
    state = editorReducer(state, { type: 'change', widgets: moved })
    const collapsed = updateWidget(moved, moved[0].id, { collapsed: true })
    state = editorReducer(state, { type: 'change', widgets: collapsed })
    expect(isDirty(state)).toBe(true)
    if (state.mode !== 'edit') throw new Error('expected edit mode')
    expect(toDraft(state)).toEqual({ layoutId: defaultLayout.id, expectedRevision: 0, widgets: collapsed })
    expect(editorReducer(state, { type: 'cancel' })).toEqual(viewMode)
    // Saved layout is untouched by the draft.
    expect(defaultLayout.widgets[3].placements.wide).toEqual(rect(0, 8, 6, 7))
  })

  it('retains the draft after a failed save and ignores edits while saving', () => {
    let state: Editor = editorReducer(begin(), { type: 'change', widgets: removeWidget(defaultLayout.widgets, defaultLayout.widgets[0].id) })
    state = editorReducer(state, { type: 'save-start' })
    const during = editorReducer(state, { type: 'change', widgets: [] })
    expect(during).toBe(state)
    state = editorReducer(state, { type: 'save-failed', error: { code: 'conflict', retryable: false } })
    expect(state.mode === 'edit' && state.widgets.length).toBe(4)
    expect(state.mode === 'edit' && state.error?.code).toBe('conflict')
    const newer = { ...defaultLayout, revision: 3 }
    state = editorReducer(state, { type: 'rebase', layout: newer })
    expect(state.mode === 'edit' && toDraft(state).expectedRevision).toBe(3)
    expect(state.mode === 'edit' && state.widgets.length).toBe(4)
    expect(editorReducer(state, { type: 'saved' })).toEqual(viewMode)
  })

  it('notifies store subscribers only on change', () => {
    const store = createEditorStore()
    let calls = 0
    const stop = store.subscribe(() => { calls += 1 })
    store.dispatch({ type: 'cancel' })
    store.dispatch({ type: 'begin', layout: defaultLayout })
    store.dispatch({ type: 'begin', layout: defaultLayout })
    stop()
    expect(calls).toBe(1)
    expect(store.get().mode).toBe('edit')
  })

  it('editing compact never changes wide geometry and stores every compact placement', () => {
    const target = defaultLayout.widgets[2]
    const compact = placementsAt(defaultLayout.widgets, 'compact', limitsOf)
    const bottom = Math.max(...compact.map(entry => entry.rect.y + entry.rect.h))
    const next = setRect(defaultLayout.widgets, target.id, 'compact', rect(0, bottom, 3, 4), limitsOf)
    expect(next.map(widget => widget.placements.wide)).toEqual(defaultLayout.widgets.map(widget => widget.placements.wide))
    expect(next.every(widget => widget.placements.compact !== null)).toBe(true)
    expect(validItems(placementsAt(next, 'compact', limitsOf), 'compact')).toBe(true)
    // A later wide edit leaves the stored compact arrangement alone.
    const wide = setRect(next, target.id, 'wide', rect(9, 15, 3, 6), limitsOf)
    expect(wide.map(widget => widget.placements.compact)).toEqual(next.map(widget => widget.placements.compact))
  })

  it('adds and duplicates at free slots in every stored breakpoint', () => {
    const base = { typeId: 'quick-links', configVersion: 1, config: { title: 'Links', links: [] }, collapsed: false, pinned: false }
    const added = addWidget(defaultLayout.widgets, { id: 'n1', ...base }, sizeOf, limitsOf)!
    expect(added).toHaveLength(6)
    expect(added[5].placements.compact).toBeNull()
    expect(validItems(placementsAt(added, 'wide', limitsOf), 'wide')).toBe(true)
    const withCompact = setRect(added, added[0].id, 'compact', placementsAt(added, 'compact', limitsOf)[0].rect, limitsOf)
    const copy = duplicateWidget(withCompact, withCompact[5].id, 'n2', sizeOf, limitsOf)!
    expect(copy[6]).toMatchObject({ id: 'n2', typeId: 'quick-links', config: base.config, pinned: false })
    expect(copy[6].config).not.toBe(withCompact[5].config)
    expect(copy[6].placements.compact).not.toBeNull()
    expect(validItems(placementsAt(copy, 'compact', limitsOf), 'compact')).toBe(true)
    expect(validItems(placementsAt(copy, 'wide', limitsOf), 'wide')).toBe(true)
    const full: LayoutWidget[] = Array.from({ length: 34 }, (_, index) => ({
      ...defaultLayout.widgets[0], id: `f${index}`, placements: { wide: rect(0, index * 12, 12, 12), compact: null },
    }))
    expect(addWidget(full, { id: 'n3', ...base }, sizeOf, limitsOf)).toBeUndefined()
  })
})

describe('widget task selections', () => {
  const today = '2026-12-15'
  const base = taskFixtures.task as Task
  let counter = 0
  const task = (patch: Partial<Task>): Task => {
    counter += 1
    return { ...base, id: `00000000-0000-4000-8000-${String(counter).padStart(12, '0')}`, priority: null, dueDate: null, plannedDate: null, ...patch }
  }
  const listA: TaskList = { id: '00000000-0000-4000-8000-0000000000a1', areaId: '00000000-0000-4000-8000-0000000000b1', areaName: 'School', name: 'Classes', sortOrder: 0, revision: 0 }
  const listB: TaskList = { id: '00000000-0000-4000-8000-0000000000a2', areaId: '00000000-0000-4000-8000-0000000000b2', areaName: 'Home', name: 'Errands', sortOrder: 1, revision: 0 }
  const lists = new Map([[listA.id, listA], [listB.id, listB]])
  const plannedOnly = task({ title: 'Planned only', plannedDate: '2026-12-16', listId: listA.id })
  const dueSoon = task({ title: 'Due soon', dueDate: '2026-12-18', plannedDate: '2026-12-16', priority: 2, listId: listA.id })
  const dueLater = task({ title: 'Due later', dueDate: '2027-02-01', listId: listB.id })
  const overdue = task({ title: 'Overdue', dueDate: '2026-12-10', listId: listB.id })
  const todayPlanned = task({ title: 'Today', plannedDate: today, priority: 1, listId: listB.id })
  const doneToday = task({ title: 'Done today', plannedDate: today, status: 'completed', completedAt: 1, listId: listA.id })
  const tasks = [plannedOnly, dueSoon, dueLater, overdue, todayPlanned, doneToday]

  it('deadlines use the actual due date only, with overdue distinct', () => {
    const { overdue: late, upcoming } = deadlineSelection(tasks, today, 14)
    expect(late.map(t => t.title)).toEqual(['Overdue'])
    expect(upcoming.map(t => t.title)).toEqual(['Due soon'])
    expect(deadlineSelection(tasks, today, 90).upcoming.map(t => t.title)).toEqual(['Due soon', 'Due later'])
    expect(deadlineSelection([task({ plannedDate: today })], today, 14)).toEqual({ overdue: [], upcoming: [] })
  })

  it('today focus counts done against planned-or-due today and lists overdue apart', () => {
    const progress = todayProgress(tasks, today)
    expect(progress).toMatchObject({ done: 1, total: 2 })
    expect(progress.tasks.map(t => t.title)).toEqual(['Today', 'Done today'])
    expect(progress.overdue.map(t => t.title)).toEqual(['Overdue'])
  })

  it('task lists filter by scope, filter and completion', () => {
    const config = { title: 'x', scope: { kind: 'all' as const }, filter: 'open' as const, limit: 10, showCompleted: false }
    expect(taskListSelection(tasks, lists, config, today)).toHaveLength(5)
    expect(taskListSelection(tasks, lists, { ...config, showCompleted: true }, today).at(-1)?.title).toBe('Done today')
    expect(taskListSelection(tasks, lists, { ...config, scope: { kind: 'list', id: listA.id } }, today).map(t => t.title))
      .toEqual(['Due soon', 'Planned only'])
    expect(taskListSelection(tasks, lists, { ...config, scope: { kind: 'area', id: listB.areaId } }, today).map(t => t.title))
      .toEqual(['Overdue', 'Today', 'Due later'])
    expect(taskListSelection(tasks, lists, { ...config, filter: 'overdue' }, today).map(t => t.title)).toEqual(['Overdue'])
    expect(taskListSelection(tasks, lists, { ...config, filter: 'today' }, today).map(t => t.title)).toEqual(['Overdue', 'Today'])
    expect(taskListSelection(tasks, lists, { ...config, filter: 'upcoming' }, today).map(t => t.title)).toEqual(['Due soon', 'Planned only', 'Due later'])
    expect(prioritySelection(tasks).map(t => t.title)).toEqual(['Today', 'Due soon'])
  })
})

describe('navigation order and picker', () => {
  const routes = ['home', 'inbox', 'tasks', 'notes', 'settings'] as const

  it('keeps saved order, appends unsaved routes and never hides Home or Settings', () => {
    expect(mergeNavigation(fixtures.navigation.items, routes)).toEqual([
      { key: 'tasks', hidden: false }, { key: 'home', hidden: false }, { key: 'inbox', hidden: true },
      { key: 'settings', hidden: false }, { key: 'notes', hidden: false },
    ])
    expect(mergeNavigation([{ key: 'retired', hidden: false }, { key: 'home', hidden: true }], routes)[0]).toEqual({ key: 'home', hidden: false })
    expect(mergeNavigation([], routes).map(item => item.key)).toEqual([...routes])
  })

  it('moves entries with clamping', () => {
    const items = ['a', 'b', 'c']
    expect(moveEntry(items, 0, 1)).toEqual(['b', 'a', 'c'])
    expect(moveEntry(items, 2, -5)).toEqual(['c', 'a', 'b'])
    expect(moveEntry(items, 1, 1)).toBe(items)
  })

  it('filters the picker by search terms and category', () => {
    expect(pickerMatches(widgetTypes, '', 'all')).toHaveLength(widgetTypes.length)
    expect(pickerMatches(widgetTypes, 'deadline', 'all').map(type => type.id)).toEqual(['upcoming-deadlines'])
    expect(pickerMatches(widgetTypes, '', 'customization').every(type => type.category === 'customization')).toBe(true)
    expect(pickerMatches(widgetTypes, 'links', 'productivity')).toEqual([])
  })
})

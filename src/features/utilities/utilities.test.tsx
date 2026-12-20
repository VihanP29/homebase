import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import fixtures from '../../../contracts/fixtures/utilities.json'
import taskFixtures from '../../../contracts/fixtures/tasks.json'
import type { Task, TaskOverview } from '../../lib/contracts'
import { loadWidget, widgetType } from '../../widgets/catalog'
import type { LayoutWidget } from '../home/contract'
import { addWidget } from '../home/draft'
import { defaultRect, limitsFor, placementsAt, validItems } from '../home/geometry'
import { notesKey } from '../capture/query'
import { tasksKey } from '../tasks/query'
import { decodeBoards, decodeClocks, decodeLinks, decodePhotos, type TaskConfig } from './config'
import { isOverview, type Overview } from './contracts'
import { clockDisplay, customTaskSelection, moveOrder, visibleCountdowns } from './logic'
import { shortcutBoardsKey, utilitiesKey } from './query'

const ids = ['world-clocks', 'countdowns', 'birthdays', 'photos', 'quick-links', 'note', 'custom-list', 'board-shortcuts']
const { countdown, birthday, photo, link } = fixtures
const overview: Overview = {
  countdowns: [{ ...birthday, kind: 'birthday', next: { ...birthday.next, daysAway: 60 } }, { ...countdown, kind: 'travel' }],
  links: [link],
  photos: [photo],
}
const task: Task = { ...taskFixtures.task as Task, title: 'Visit Lisbon', status: 'open', priority: 1,
  dueDate: '2027-03-14', tags: ['Travel'] }
const areaId = countdown.id
const tagId = birthday.id
const tasks: TaskOverview = {
  areas: [{ id: areaId, name: 'Life', color: null, sortOrder: 0, revision: 1 }],
  lists: [{ id: task.listId, name: 'Plans', areaId, areaName: 'Life', sortOrder: 0, revision: 1 }],
  tasks: [task, { ...task, id: photo.id, title: 'Later', dueDate: '2027-03-24' }],
  tags: [{ id: tagId, name: 'Travel' }],
  dependencies: [],
}

function render(id: string, {
  seed = (client: QueryClient) => { client.setQueryData(utilitiesKey, overview) },
  config = {}, settings = false,
}: { seed?: (client: QueryClient) => void; config?: Record<string, unknown>; settings?: boolean } = {}) {
  const type = widgetType(id)!
  const value = { ...type.defaultConfig(), ...config }
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed(client)
  const node = settings ? type.renderSettings?.(value, () => {}) : type.render(value)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

describe('utility widget configuration and placement', () => {
  it('adds each widget to the layout and rounds its config through serialization', () => {
    let widgets: LayoutWidget[] = []
    const limit = (id: string, mode: 'wide' | 'compact') => limitsFor(widgetType(id)?.size, mode)
    const size = (id: string, mode: 'wide' | 'compact') => defaultRect(widgetType(id)?.size, mode)
    for (const id of ids) {
      const type = widgetType(id)!
      const config = type.defaultConfig()
      const version = type.version
      expect(type.renderSettings, id).toBeTypeOf('function')
      expect(loadWidget(id, version, JSON.parse(JSON.stringify(config)))?.config, id).toEqual(config)
      expect(loadWidget(id, version + 1, config), id).toBeUndefined()
      widgets = addWidget(widgets, { id, typeId: id, configVersion: version, config, pinned: false, collapsed: false }, size, limit)!
    }
    expect(validItems(placementsAt(widgets, 'wide', limit), 'wide')).toBe(true)
    expect(validItems(placementsAt(widgets, 'compact', limit), 'compact')).toBe(true)
  })

  it('preserves legacy link data and rejects unsupported zones, photo modes and duplicate board ids', () => {
    expect(decodeLinks(1, { title: 'Old links', links: [{ label: link.title, url: link.url }] }))
      .toEqual({ title: 'Old links', legacyLinks: [{ label: link.title, url: link.url }] })
    expect(decodeLinks(2, { title: 'Links', legacyLinks: [{ label: 'Bad', url: 'ftp://example.com' }] })).toBeUndefined()
    expect(decodeClocks(1, { title: 'Clocks', clocks: [{ zone: '+01:00', label: 'Offset' }], hour12: false })).toBeUndefined()
    expect(decodePhotos(1, { title: 'Photos', mode: 'grid', interval: 0 })).toBeUndefined()
    expect(decodeBoards(1, { title: 'Boards', boardIds: [photo.id, photo.id] })).toBeUndefined()
  })
})

describe('utilities widget logic', () => {
  it('validates the shared wire fixture and selects events and birthdays independently', () => {
    expect(isOverview(overview)).toBe(true)
    expect(isOverview({ ...overview, links: [{ ...link, url: 'file:///test' }] })).toBe(false)
    expect(isOverview({ ...overview, links: [{ ...link, url: link.url + '🌿'.repeat(1100) }] })).toBe(true)
    expect(visibleCountdowns(overview.countdowns, true, 10).map(item => item.id)).toEqual([birthday.id])
    expect(visibleCountdowns(overview.countdowns, false, 10).map(item => item.id)).toEqual([countdown.id])
    expect(visibleCountdowns([
      { ...overview.countdowns[0], next: { ...overview.countdowns[0].next, daysAway: 61 } },
      { ...overview.countdowns[0], archivedAt: 1 },
    ], true, 10)).toEqual([])
  })

  it('filters tasks by each of area, list, tag, due window and priority', () => {
    const config: TaskConfig = { title: 'Travel', areaId, tagId, listId: task.listId, window: 'week', priority: 1, limit: 10 }
    expect(customTaskSelection(tasks, config, '2027-03-12')).toEqual([task])
    for (const patch of [{ areaId: photo.id }, { listId: photo.id }, { tagId: photo.id }, { window: 'today' }, { priority: 2 }] as Partial<TaskConfig>[]) {
      expect(customTaskSelection(tasks, { ...config, ...patch }, '2027-03-12')).toEqual([])
    }
  })

  it('uses the selected time zone and preserves order when moving past an edge', () => {
    const now = new Date('2027-03-14T01:00:00Z')
    const utc = clockDisplay({ zone: 'UTC', label: '' }, false, now)
    const west = clockDisplay({ zone: 'America/Los_Angeles', label: '' }, false, now)
    expect(utc.date).not.toEqual(west.date)
    expect(utc.time).not.toEqual(west.time)
    expect(moveOrder(['a', 'b', 'c'], 1, -1)).toEqual(['b', 'a', 'c'])
    expect(moveOrder(['a', 'b', 'c'], 0, -1)).toEqual(['a', 'b', 'c'])
  })
})

describe('utility widget surfaces', () => {
  it('shows ready, empty and loading states with matching management forms', () => {
    expect(render('world-clocks')).toContain('UTC')
    expect(render('countdowns')).toContain(countdown.title)
    expect(render('birthdays')).toContain(birthday.title)
    expect(render('photos')).toContain(photo.caption)
    expect(render('quick-links')).toContain(link.title)
    expect(render('quick-links', { seed: () => {} })).toContain('Loading links')
    expect(render('photos', { seed: client => client.setQueryData(utilitiesKey, { ...overview, photos: [] }) })).toContain('Add photos')
    expect(render('countdowns', { settings: true })).toContain('Add countdown')
    expect(render('birthdays', { settings: true })).toContain('Add birthday')
    expect(render('photos', { settings: true })).toContain('Add photo')
    expect(render('quick-links', { settings: true })).toContain('Add link')
  })

  it('renders task and board shortcuts using their referenced records', () => {
    expect(render('custom-list', { seed: client => client.setQueryData(tasksKey, tasks) })).toContain(task.title)
    expect(render('board-shortcuts', {
      seed: client => client.setQueryData(shortcutBoardsKey, [{ id: photo.id, title: 'Sketches', parentTitle: 'Projects' }]),
      config: { boardIds: [photo.id] },
    })).toContain(`href="#boards/${photo.id}"`)
  })

  it('keeps private note titles and bodies out of both the widget and its picker', () => {
    const seed = (client: QueryClient) => client.setQueryData(notesKey, [{
      id: photo.id, title: 'Synthetic private title', body: 'Synthetic private body', privacy: 'private',
      attachments: [], archivedAt: null, revision: 1,
    }])
    for (const settings of [true, false]) {
      const markup = render('note', { seed, config: { noteId: photo.id }, settings })
      expect(markup).toMatch(/Private note|private note/)
      expect(markup).not.toContain('Synthetic private')
    }
  })
})

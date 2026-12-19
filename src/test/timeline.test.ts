import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/timeline.json'
import {
  isEntryResult, isExportResult, isHeatmapView, isTimelineItem, isTimelineSettings, isTimelineView,
  type HeatmapView, type TimelineItem, type TimelineSettings, type TimelineView,
} from '../features/timeline/contracts'
import {
  draftProblem, emptyDraft, entryEditOf, heatmapRange, heatmapWeeks, itemHref, newEntryOf, rangeLabel, rangeOf,
  shiftRange, stateNote, summaryLines, tabsFor, timelineMessage, validRange,
} from '../features/timeline/logic'
import { timelineScopes } from '../features/timeline/query'
import { queryOf } from '../features/timeline/TimelinePage'
import { changesOf, draftOf, groupKinds } from '../features/timeline/TimelineSettings'
import { decodeRecentActivity, recentItems, recentQuery } from '../features/timeline/widgets'

// Synthetic data only.
const event = fixtures.eventItem as TimelineItem
const manual = fixtures.manualItem as TimelineItem
const view = (items: TimelineItem[]): TimelineView =>
  ({ ...(fixtures.view as TimelineView), days: [{ date: '2027-01-15', items }] })

describe('timeline contracts', () => {
  it('accepts the shared fixtures and rejects invalid shapes', () => {
    expect(isTimelineItem(event)).toBe(true)
    expect(isTimelineItem(manual)).toBe(true)
    for (const patch of fixtures.invalidItems) {
      expect(isTimelineItem({ ...event, ...patch }), JSON.stringify(patch)).toBe(false)
    }
    const { entry: _entry, ...missing } = event
    expect(isTimelineItem(missing)).toBe(false)
    // A redacted manual entry must be private; an event never carries an entry.
    expect(isTimelineItem({ ...manual, entry: null, private: true, title: 'Private entry' })).toBe(true)
    expect(isTimelineItem({ ...manual, entry: null, private: false })).toBe(false)
    expect(isTimelineItem({ ...event, entry: manual.entry })).toBe(false)
    expect(isTimelineView(view([event, manual]))).toBe(true)
    expect(isTimelineView({ ...view([event]), days: [{ date: '2027-01-14', items: [event] }] })).toBe(false)
    expect(isTimelineView({ ...view([]), days: [{ date: '2027-01-15', items: [] }] })).toBe(false)
    expect(isTimelineSettings(fixtures.settings)).toBe(true)
    expect(isTimelineSettings({ ...fixtures.settings, kinds: [{ eventType: 'x', group: 'spy', label: '', recording: true }] })).toBe(false)
    expect(isHeatmapView(fixtures.heatmap)).toBe(true)
    expect(isHeatmapView({ ...fixtures.heatmap, days: [{ date: '2027-01-15', count: 0 }] })).toBe(false)
    expect(isExportResult(fixtures.exportResult)).toBe(true)
    expect(isExportResult({ ...fixtures.exportResult, fileName: 'timeline.json' })).toBe(false)
    expect(isEntryResult({ entry: manual.entry, created: true })).toBe(true)
  })
})

describe('timeline ranges', () => {
  it('builds Monday weeks, whole months and shifts by period', () => {
    expect(rangeOf('today', '2027-01-15')).toEqual({ from: '2027-01-15', to: '2027-01-15' })
    expect(rangeOf('week', '2027-01-17')).toEqual({ from: '2027-01-11', to: '2027-01-17' })
    expect(rangeOf('month', '2028-02-10')).toEqual({ from: '2028-02-01', to: '2028-02-29' })
    expect(shiftRange('week', rangeOf('week', '2027-01-15'), -1)).toEqual({ from: '2027-01-04', to: '2027-01-10' })
    expect(shiftRange('month', rangeOf('month', '2027-01-15'), 1)).toEqual({ from: '2027-02-01', to: '2027-02-28' })
    expect(shiftRange('today', rangeOf('today', '2027-01-01'), -1)).toEqual({ from: '2026-12-31', to: '2026-12-31' })
    expect(shiftRange('custom', { from: '2027-01-01', to: '2027-01-03' }, 1)).toEqual({ from: '2027-01-04', to: '2027-01-06' })
    expect(rangeLabel('week', rangeOf('week', '2027-01-15'), '2027-01-15')).toBe('This week')
    expect(rangeLabel('today', rangeOf('today', '2027-01-15'), '2027-01-15')).toBe('Today')
  })

  it('validates custom ranges like the native side', () => {
    expect(validRange({ from: '2027-01-01', to: '2027-01-01' })).toBe(true)
    expect(validRange({ from: '2027-01-02', to: '2027-01-01' })).toBe(false)
    expect(validRange({ from: '2000-01-01', to: '2027-01-01' })).toBe(false)
    expect(validRange({ from: '2027-02-30', to: '2027-03-01' })).toBe(false)
  })
})

describe('timeline presentation', () => {
  it('links to the originating entity and degrades for deleted targets', () => {
    expect(itemHref(event)).toBe(`#tasks/${event.target!.id}`)
    expect(itemHref({ state: 'live', target: { type: 'milestone', id: event.id } })).toBe(`#projects/milestone%2F${event.id}`)
    expect(itemHref({ state: 'live', target: { type: 'planner_day', id: '2027-01-15' } })).toBe('#planner/2027-01-15')
    expect(itemHref({ state: 'live', target: { type: 'learning_topic', id: event.id } })).toBe(`#learning/${event.id}`)
    expect(itemHref({ state: 'deleted', target: event.target })).toBeNull()
    expect(itemHref({ state: 'live', target: { type: 'unknown_kind', id: event.id } })).toBeNull()
    expect(itemHref(manual)).toBeNull()
    expect(stateNote({ state: 'archived', source: 'event' })).toBe('Archived')
    expect(stateNote({ state: 'deleted', source: 'event' })).toBe('No longer exists')
  })

  it('keeps the mock tabs and adds groups that have items; summaries hold counts only', () => {
    expect(tabsFor([])).toEqual(['tasks', 'projects', 'learning', 'journal', 'resources'])
    expect(tabsFor([{ group: 'goals', count: 1 }, { group: 'tasks', count: 2 }])).toContain('goals')
    expect(summaryLines([{ group: 'journal', count: 1 }, { group: 'tasks', count: 24 }]))
      .toEqual(['24 task updates', '1 journal entry'])
  })

  it('lays the heatmap out in Monday-first weeks with levels', () => {
    const map: HeatmapView = { from: '2027-01-06', to: '2027-01-15', max: 4, days: [{ date: '2027-01-06', count: 1 }, { date: '2027-01-15', count: 4 }] }
    const weeks = heatmapWeeks(map)
    expect(weeks).toHaveLength(2)
    expect(weeks[0][0].date).toBe('2027-01-04')
    expect(weeks[0][0].inRange).toBe(false)
    expect(weeks[0][2]).toMatchObject({ date: '2027-01-06', count: 1, level: 1, inRange: true })
    expect(weeks[1][4]).toMatchObject({ date: '2027-01-15', level: 4 })
    expect(weeks[1][6].inRange).toBe(false)
    const range = heatmapRange('2027-01-15')
    expect(range.to).toBe('2027-01-15')
    expect(heatmapWeeks({ ...range, days: [], max: 0 })).toHaveLength(26)
  })
})

describe('timeline entries and errors', () => {
  it('validates drafts with the field the native side would refuse', () => {
    const draft = emptyDraft('2027-01-15')
    expect(draft.privacy).toBe('private')
    expect(draftProblem(draft)).toBe('title')
    expect(draftProblem({ ...draft, title: 'Walk' })).toBeNull()
    expect(draftProblem({ ...draft, title: 'x'.repeat(201) })).toBe('title')
    expect(draftProblem({ ...draft, title: 'Walk', localDate: '2027-02-30' })).toBe('localDate')
    expect(draftProblem({ ...draft, title: 'Walk', localTime: '25:00' })).toBe('localTime')
    expect(draftProblem({ ...draft, title: 'Walk', note: 'n'.repeat(5001) })).toBe('note')
    expect(newEntryOf(event.id, { ...draft, title: '  Walk ', localTime: '' }))
      .toEqual({ id: event.id, localDate: '2027-01-15', localTime: null, title: 'Walk', note: '', areaId: null, privacy: 'private' })
    expect(entryEditOf(manual.entry!, { ...draft, title: 'Walk', localTime: '07:30', privacy: 'standard' }))
      .toMatchObject({ id: manual.id, expectedRevision: 0, localTime: '07:30', privacy: 'standard' })
  })

  it('gives specific messages per refused field', () => {
    expect(timelineMessage({ code: 'validation', field: 'title', retryable: false })).toContain('title')
    expect(timelineMessage({ code: 'validation', field: 'to', retryable: false })).toContain('end date')
    expect(timelineMessage({ code: 'validation', field: 'confirmed', retryable: false })).toContain('Confirm')
    expect(timelineMessage({ code: 'conflict', retryable: false })).toContain('changed elsewhere')
    expect(timelineMessage({ code: 'unavailable', retryable: false })).toBeNull()
    expect(timelineMessage(null)).toBeNull()
  })
})

describe('timeline queries, widget and settings', () => {
  it('the workspace shows its own entries; the widget keeps the redacted default', () => {
    const query = queryOf({ from: '2027-01-11', to: '2027-01-17' }, 'UTC',
      { group: 'tasks', projectId: '', topicId: '', areaId: '', search: '  lab ', includeHidden: false })
    expect(query).toMatchObject({ groups: ['tasks'], projectId: null, search: 'lab', redact: false })
    const widget = recentQuery('2027-01-15', 7, 'UTC')
    expect(widget).toEqual({ from: '2027-01-09', to: '2027-01-15', timeZone: 'UTC' })
    expect('redact' in widget).toBe(false)
    expect(recentItems([{ items: [event, manual] }, { items: [event] }], 2)).toEqual([event, manual])
  })

  it('decodes the recent-activity widget config strictly', () => {
    expect(decodeRecentActivity(1, { title: 'Recent', limit: 6, days: 7 })).toEqual({ title: 'Recent', limit: 6, days: 7 })
    for (const bad of [{ title: 'Recent', limit: 0, days: 7 }, { title: 'Recent', limit: 6, days: 40 }, { title: '', limit: 6, days: 7 },
      { title: 'Recent', limit: 6, days: 7, extra: true }]) {
      expect(decodeRecentActivity(1, bad), JSON.stringify(bad)).toBeUndefined()
    }
    expect(decodeRecentActivity(2, { title: 'Recent', limit: 6, days: 7 })).toBeUndefined()
  })

  it('sends only changed kinds and groups them for the card', () => {
    const saved: TimelineSettings = {
      recordActivity: true, revision: 3, kinds: [
        { eventType: 'task.completed', group: 'tasks', label: 'Completed task', recording: true },
        { eventType: 'task.reopened', group: 'tasks', label: 'Reopened task', recording: false },
        { eventType: 'goal.reached', group: 'goals', label: 'Reached goal', recording: true },
      ],
    }
    expect(changesOf(saved, draftOf(saved))).toEqual([])
    expect(changesOf(saved, { ...draftOf(saved), 'task.completed': false, 'task.reopened': true }))
      .toEqual([{ eventType: 'task.completed', recording: false }, { eventType: 'task.reopened', recording: true }])
    expect(groupKinds(saved.kinds).map(([group, kinds]) => [group, kinds.length])).toEqual([['tasks', 2], ['goals', 1]])
  })

  it('refreshes on every scope that can change timeline items', () => {
    for (const scope of ['timeline', 'tasks', 'projects', 'learning', 'resources', 'explore', 'settings']) {
      expect(timelineScopes).toContain(scope)
    }
  })
})

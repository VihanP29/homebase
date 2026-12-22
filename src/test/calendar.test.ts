import { describe, expect, it } from 'vitest'
import type { Task } from '../lib/contracts'
import { daysBetween } from '../lib/time'
import type { TimeBlock } from '../features/schedule/contracts'
import {
  isCalendarEvent, isEventResult, isImportReport, isOccurrence, isOccurrenceRange, type CalendarEvent, type Occurrence,
} from '../features/calendar/contracts'
import { draftOf, draftProblem, recurrenceOfDraft, timingOfDraft } from '../features/calendar/EventDialog'
import {
  allDayTiming, deadlinesOn, itinerary, layoutLanes, monthCells, nowIndex, occursOn, parseCalendarParam, plannedOn,
  recurrenceSummary, segmentOn, shiftedTiming, stepFocus, timedTiming, upcomingByDay, viewRange, weekdayCode,
} from '../features/calendar/grid'
import { downloadText, exportFileName, importMessages, importSummary, readIcsFile } from '../features/calendar/ics'
import { isExternalCalendar, isSnapshotChanges, snapshotSummary } from '../features/calendar/external'
import { keyShift } from '../features/calendar/TimeGrid'
import { decodeItineraryWidget, decodeUpcomingEventsWidget } from '../features/calendar/widgets'

const ms = (date: string, time: string) => {
  const [y, m, d] = date.split('-').map(Number)
  const [h, min] = time.split(':').map(Number)
  return new Date(y, m - 1, d, h, min).getTime()
}

const timed = (overrides: Partial<Occurrence> = {}): Occurrence => ({
  eventId: '6f1c2a40-0000-4000-8000-0000000000e1', occurrenceDate: '2027-01-13', title: 'COMP 301 – Lecture', notes: '',
  location: 'Sci Building 101', areaId: null, taskId: null, allDay: false, timeZone: 'America/New_York',
  startDate: '2027-01-13', startTime: '09:00', endDate: '2027-01-13', endTime: '10:15',
  startMs: ms('2027-01-13', '09:00'), endMs: ms('2027-01-13', '10:15'), recurring: false, overridden: false, revision: 0,
  ...overrides,
})
const allDay = (overrides: Partial<Occurrence> = {}): Occurrence => timed({
  eventId: '6f1c2a40-0000-4000-8000-0000000000e2', title: 'Travel – Home', allDay: true, startTime: null, endTime: null,
  startMs: null, endMs: null, startDate: '2027-01-12', endDate: '2027-01-15', ...overrides,
})
const block: TimeBlock = {
  id: '6f1c2a40-0000-4000-8000-0000000000b1', title: 'Finish HW6', taskId: null, areaId: null, kind: 'focus',
  startMs: ms('2027-01-13', '08:00'), endMs: ms('2027-01-13', '09:30'), timeZone: 'America/New_York', localDate: '2027-01-13',
  startTime: '08:00', durationMinutes: 90, notes: '', status: 'planned', revision: 0,
}
const task = (overrides: Partial<Task>): Task => ({
  id: '6f1c2a40-0000-4000-8000-0000000000c1', listId: '6f1c2a40-0000-4000-8000-0000000000a1', title: 'Essay', notes: '',
  status: 'open', priority: null, dueDate: null, plannedDate: null, completedAt: null, createdAt: 0, updatedAt: 0, revision: 0,
  parentTaskId: null, estimateMinutes: null, someday: false, stage: 'todo', tags: [], ...overrides,
})
const series: CalendarEvent = {
  id: timed().eventId, title: 'COMP 301 – Lecture', notes: '', location: '', areaId: null, taskId: null, allDay: false,
  timeZone: 'America/New_York', startDate: '2027-01-11', startTime: '09:00', endDate: '2027-01-11', endTime: '10:15',
  startMs: 1_800_000_000_000, endMs: 1_800_004_500_000,
  recurrence: { frequency: 'weekly', interval: 1, byDay: ['MO', 'WE'], count: null, until: '2027-05-01' },
  exceptions: [{ occurrenceDate: '2027-01-13', cancelled: true, title: null, notes: null, location: null, timeZone: null,
    startDate: null, startTime: null, endDate: null, endTime: null, startMs: null, endMs: null }],
  icsUid: null, importedAt: null, createdAt: 0, updatedAt: 0, revision: 3,
}

describe('calendar contract', () => {
  it('accepts timed and all-day occurrences and rejects mixed shapes', () => {
    expect(isOccurrence(timed())).toBe(true)
    expect(isOccurrence(allDay())).toBe(true)
    expect(isOccurrence({ ...timed(), startMs: null })).toBe(false)
    expect(isOccurrence({ ...allDay(), startTime: '09:00' })).toBe(false)
    expect(isOccurrence({ ...allDay(), endDate: '2027-01-12' })).toBe(false)
    expect(isOccurrence({ ...timed(), endMs: timed().startMs })).toBe(false)
    expect(isOccurrenceRange({ occurrences: [timed(), allDay()], truncated: false })).toBe(true)
    expect(isOccurrenceRange({ occurrences: [timed()] })).toBe(false)
  })

  it('validates events, results and import reports', () => {
    expect(isCalendarEvent(series)).toBe(true)
    expect(isEventResult({ event: series, changed: true })).toBe(true)
    expect(isCalendarEvent({ ...series, recurrence: { ...series.recurrence, frequency: 'hourly' } })).toBe(false)
    expect(isCalendarEvent({ ...series, recurrence: { ...series.recurrence, byDay: ['XX'] } })).toBe(false)
    expect(isImportReport({ created: 1, updated: 0, unchanged: 2, skipped: 1,
      notes: [{ uid: 'a@example.test', title: 'A', code: 'unsupported_rule' }] })).toBe(true)
    expect(isImportReport({ created: 1, updated: 0, unchanged: 0, skipped: 0, notes: [{ uid: null, title: null, code: 'other' }] })).toBe(false)
  })
})

describe('calendar date grid', () => {
  it('computes bounded view ranges and navigation', () => {
    expect(viewRange('day', '2027-01-13')).toEqual({ from: '2027-01-13', to: '2027-01-14' })
    expect(viewRange('week', '2027-01-13')).toEqual({ from: '2027-01-10', to: '2027-01-17' })
    const month = viewRange('month', '2025-12-15')
    expect(month.from).toBe('2025-11-30')
    expect(daysBetween(month.from, month.to)).toBe(42)
    for (const view of ['day', 'week', 'month', 'agenda', 'deadlines'] as const) {
      const range = viewRange(view, '2027-03-14')
      expect(daysBetween(range.from, range.to)).toBeLessThanOrEqual(62)
    }
    expect(stepFocus('month', '2027-01-31', 1)).toBe('2027-02-01')
    expect(stepFocus('week', '2027-01-13', -1)).toBe('2027-01-06')
    expect(stepFocus('agenda', '2027-01-01', 1)).toBe('2027-01-31')
  })

  it('lays out a Sunday-first month like the reference', () => {
    const cells = monthCells('2025-12-15')
    expect(cells).toHaveLength(42)
    expect(cells[0]).toEqual({ date: '2025-11-30', inMonth: false })
    expect(cells[1]).toEqual({ date: '2025-12-01', inMonth: true })
    expect(cells.filter(cell => cell.inMonth)).toHaveLength(31)
  })

  it('splits events into day segments and side-by-side lanes', () => {
    const overnight = timed({ startMs: ms('2027-01-13', '22:00'), endMs: ms('2027-01-14', '01:30') })
    expect(segmentOn(overnight.startMs!, overnight.endMs!, '2027-01-13')).toEqual({ start: 1320, end: 1440 })
    expect(segmentOn(overnight.startMs!, overnight.endMs!, '2027-01-14')).toEqual({ start: 0, end: 90 })
    expect(segmentOn(overnight.startMs!, overnight.endMs!, '2027-01-15')).toBeNull()
    expect(occursOn(allDay(), '2027-01-14')).toBe(true)
    expect(occursOn(allDay(), '2027-01-15')).toBe(false)
    const lanes = layoutLanes([
      { key: 'a', start: 540, end: 615 }, { key: 'b', start: 570, end: 630 }, { key: 'c', start: 630, end: 660 },
    ])
    expect(lanes.get('a')).toEqual({ lane: 0, lanes: 2 })
    expect(lanes.get('b')).toEqual({ lane: 1, lanes: 2 })
    expect(lanes.get('c')).toEqual({ lane: 0, lanes: 1 }) // half-open: touching items do not overlap
  })

  it('builds placements for drops, drags and keyboard moves', () => {
    expect(timedTiming('2027-01-13', 23 * 60, 90, 'UTC')).toEqual({
      allDay: false, startDate: '2027-01-13', startTime: '23:00', endDate: '2027-01-14', endTime: '00:30', timeZone: 'UTC',
    })
    expect(allDayTiming('2027-01-13', 2, 'UTC').endDate).toBe('2027-01-15')
    const moved = shiftedTiming(timed(), 1, 30, 'America/New_York')
    expect([moved.startDate, moved.startTime, moved.endTime]).toEqual(['2027-01-14', '09:30', '10:45'])
    const resized = shiftedTiming(timed(), 0, 0, 'America/New_York', 15)
    expect(resized.endTime).toBe('10:30')
    const later = shiftedTiming(timed({ startMs: ms('2027-01-13', '23:45'), endMs: ms('2027-01-14', '00:15') }), 0, 30, 'UTC')
    expect([later.startDate, later.startTime]).toEqual(['2027-01-14', '00:15'])
    expect(shiftedTiming(allDay(), 2, 0, 'UTC')).toMatchObject({ startDate: '2027-01-14', endDate: '2027-01-17' })
    expect(keyShift({ key: 'ArrowDown', altKey: true, shiftKey: false })).toEqual({ days: 0, minutes: 15, resize: 0 })
    expect(keyShift({ key: 'ArrowUp', altKey: true, shiftKey: true })).toEqual({ days: 0, minutes: 0, resize: -15 })
    expect(keyShift({ key: 'ArrowRight', altKey: true, shiftKey: false })).toEqual({ days: 1, minutes: 0, resize: 0 })
    expect(keyShift({ key: 'ArrowDown', altKey: false, shiftKey: false })).toBeNull()
  })

  it('parses deep links to a date or an event', () => {
    expect(parseCalendarParam('2027-01-13')).toEqual({ date: '2027-01-13', eventId: null })
    expect(parseCalendarParam(series.id)).toEqual({ date: null, eventId: series.id })
    expect(parseCalendarParam('2027-02-30')).toEqual({ date: null, eventId: null })
    expect(parseCalendarParam(null)).toEqual({ date: null, eventId: null })
  })
})

describe('recurrence display', () => {
  it('summarizes rules in words', () => {
    expect(recurrenceSummary(series.recurrence!, '2027-01-11')).toMatch(/^Every week on Mon, Wed · until /)
    expect(recurrenceSummary({ frequency: 'weekly', interval: 2, byDay: [], count: 6, until: null }, '2027-01-13'))
      .toBe('Every 2 weeks on Wed · 6 times')
    expect(recurrenceSummary({ frequency: 'monthly', interval: 1, byDay: [], count: null, until: null }, '2027-01-31'))
      .toBe('Every month on day 31')
    expect(recurrenceSummary({ frequency: 'daily', interval: 1, byDay: [], count: 1, until: null }, '2027-01-31'))
      .toBe('Every day · 1 time')
    expect(weekdayCode('2027-01-11')).toBe('MO')
    expect(weekdayCode('2027-01-17')).toBe('SU')
  })

  it('round-trips the event form through timing and rule', () => {
    const draft = draftOf(allDay(), { ...series, title: 'Trip' })
    expect(draft.endDate).toBe('2027-01-14') // all-day end shown inclusive
    expect(timingOfDraft(draft).endDate).toBe('2027-01-15')
    expect(recurrenceOfDraft(draft)).toEqual(series.recurrence)
    expect(draftProblem(draft)).toBeNull()
    expect(draftProblem({ ...draft, title: ' ' })).toBe('title')
    expect(draftProblem({ ...draft, endDate: '2027-01-11' })).toBe('end')
    const timedDraft = draftOf(timed(), { ...series, recurrence: null })
    expect(draftProblem({ ...timedDraft, endTime: '08:00' })).toBe('end')
    expect(draftProblem({ ...timedDraft, repeat: 'daily', ends: 'count', count: 0 })).toBe('count')
    expect(recurrenceOfDraft({ ...timedDraft, repeat: 'weekly', byDay: [] })?.byDay).toEqual(['WE'])
    expect(recurrenceOfDraft({ ...timedDraft, repeat: 'none' })).toBeNull()
  })
})

describe('itinerary selections', () => {
  it('orders today’s events and blocks and places the now marker', () => {
    const items = itinerary([timed(), allDay()], [block, { ...block, id: '6f1c2a40-0000-4000-8000-0000000000b2', status: 'skipped' }], '2027-01-13')
    expect(items.map(item => item.kind)).toEqual(['block', 'event'])
    expect(nowIndex(items, ms('2027-01-13', '07:00'))).toBe(0)
    expect(nowIndex(items, ms('2027-01-13', '09:40'))).toBe(1)
    expect(nowIndex(items, ms('2027-01-13', '12:00'))).toBe(2)
    const groups = upcomingByDay([timed(), allDay(), timed({ occurrenceDate: '2027-01-15', startDate: '2027-01-15',
      startMs: ms('2027-01-15', '09:00'), endMs: ms('2027-01-15', '10:00') })], '2027-01-13', 3)
    expect(groups.map(group => [group.date, group.items.map(item => item.title)])).toEqual([
      ['2027-01-13', ['Travel – Home', 'COMP 301 – Lecture']],
      ['2027-01-15', ['COMP 301 – Lecture']],
    ])
  })

  it('keeps deadlines and planned work as separate layers', () => {
    const due = task({ dueDate: '2027-01-15', plannedDate: '2027-01-13' })
    const done = task({ id: '6f1c2a40-0000-4000-8000-0000000000c2', status: 'completed', completedAt: 1, dueDate: '2027-01-15' })
    expect(deadlinesOn([due, done], '2027-01-15')).toEqual([due])
    expect(deadlinesOn([due], '2027-01-13')).toEqual([])
    expect(plannedOn([due], [], '2027-01-13')).toEqual([due])
    expect(plannedOn([due], [{ ...block, taskId: due.id, kind: 'task' }], '2027-01-13')).toEqual([]) // a scheduled block replaces the chip
  })
})

describe('ICS helpers and widgets', () => {
  it('names, bounds and saves files', async () => {
    expect(exportFileName('2027-01-13')).toBe('homebase-calendar-2027-01-13.ics')
    await expect(readIcsFile({ name: 'a.ics', size: 3, text: async () => 'ICS' })).resolves.toBe('ICS')
    await expect(readIcsFile({ name: 'big.ics', size: 3 * 1024 * 1024, text: async () => '' })).rejects.toThrow('too_large')
    const clicked: string[] = []
    const link = { href: '', download: '', hidden: false, click: () => clicked.push(link.download), remove: () => {} }
    const fakeDocument = { createElement: () => link, body: { append: () => {} } } as unknown as Document
    downloadText('BEGIN:VCALENDAR', 'x.ics', fakeDocument)
    expect(clicked).toEqual(['x.ics'])
    expect(link.href.startsWith('blob:')).toBe(true)
    expect(importSummary({ created: 2, updated: 1, unchanged: 0, skipped: 1, notes: [] })).toBe('2 added · 1 updated · 0 unchanged · 1 skipped')
    expect(importMessages.unsupported_rule).toContain('first occurrence')
  })

  it('decodes widget configs strictly', () => {
    expect(decodeItineraryWidget(1, { title: 'Today' })).toEqual({ title: 'Today' })
    expect(decodeItineraryWidget(2, { title: 'Today' })).toBeUndefined()
    expect(decodeItineraryWidget(1, { title: 'Today', extra: 1 })).toBeUndefined()
    expect(decodeUpcomingEventsWidget(1, { title: 'Soon', days: 7, limit: 8 })).toEqual({ title: 'Soon', days: 7, limit: 8 })
    expect(decodeUpcomingEventsWidget(1, { title: 'Soon', days: 31, limit: 8 })).toBeUndefined()
    expect(decodeUpcomingEventsWidget(1, { title: '', days: 7, limit: 8 })).toBeUndefined()
  })
})

describe('external calendar sync contracts', () => {
  it('accepts a cached source, counts snapshot changes, and refuses invalid revisions', () => {
    const source = { id: timed().eventId, name: 'Workshop', timeZone: 'UTC', enabled: false, lastSyncedAt: null, revision: 3, eventCount: 5 }
    expect(isExternalCalendar(source)).toBe(true)
    expect(isExternalCalendar({ ...source, revision: -1 })).toBe(false)
    const changes = { added: 1, updated: 2, removed: 3, unchanged: 4 }
    expect(isSnapshotChanges(changes)).toBe(true)
    expect(isSnapshotChanges({ ...changes, added: -1 })).toBe(false)
    expect(snapshotSummary(changes)).toBe('1 added · 2 updated · 3 removed · 4 unchanged')
    expect(isOccurrence(timed({ externalSource: 'Workshop' }))).toBe(true)
    expect(isOccurrence({ ...timed(), externalSource: 456 })).toBe(false)
  })
})

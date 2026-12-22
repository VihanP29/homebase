import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import type { Area, Task, TaskList, TaskOverview } from '../lib/contracts'
import { addDays, systemZone, today as todayOf } from '../lib/time'
import type { TimeBlock } from '../features/schedule/contracts'
import { blocksRangeKey } from '../features/schedule/query'
import { tasksKey } from '../features/tasks/query'
import CalendarPage from '../features/calendar/CalendarPage'
import type { Occurrence, OccurrenceRange } from '../features/calendar/contracts'
import { ExternalCalendarSettings } from '../features/calendar/ExternalCalendarSettings'
import { EventPanel } from '../features/calendar/EventPanel'
import { viewRange } from '../features/calendar/grid'
import { occurrencesKey } from '../features/calendar/query'
import { TimeGrid } from '../features/calendar/TimeGrid'
import { ItineraryWidget, UpcomingEventsWidget } from '../features/calendar/widgets'

// Render smoke tests with synthetic data: every calendar surface renders and
// shows its interactive controls.
const today = todayOf()
const at = (date: string, hour: number, minute = 0) => {
  const [y, m, d] = date.split('-').map(Number)
  return new Date(y, m - 1, d, hour, minute).getTime()
}
const area: Area = { id: '00000000-0000-4000-8000-0000000000a1', name: 'Classes', color: 'classes', sortOrder: 0, revision: 0 }
const list: TaskList = { id: '00000000-0000-4000-8000-0000000000b1', areaId: area.id, areaName: 'Classes', name: 'COMP 301', sortOrder: 0, revision: 0 }
const task: Task = {
  id: '00000000-0000-4000-8000-0000000000c1', listId: list.id, title: 'Review lecture notes', notes: '', status: 'open',
  priority: null, dueDate: today, plannedDate: null, completedAt: null, createdAt: 0, updatedAt: 0, revision: 0,
  parentTaskId: null, estimateMinutes: 45, someday: false, stage: 'todo', tags: [],
}
const overview: TaskOverview = { areas: [area], lists: [list], tasks: [task], tags: [], dependencies: [] }
const lecture: Occurrence = {
  eventId: '00000000-0000-4000-8000-0000000000e1', occurrenceDate: today, title: 'COMP 301 – Lecture', notes: 'Consensus & Replication',
  location: 'Sci Building 101', areaId: area.id, taskId: task.id, allDay: false, timeZone: systemZone(),
  startDate: today, startTime: '09:00', endDate: today, endTime: '10:15', startMs: at(today, 9), endMs: at(today, 10, 15),
  recurring: true, overridden: false, revision: 2,
}
const trip: Occurrence = {
  ...lecture, eventId: '00000000-0000-4000-8000-0000000000e2', title: 'Travel – Home', allDay: true, startTime: null, endTime: null,
  startMs: null, endMs: null, endDate: addDays(today, 2), recurring: false, areaId: null, taskId: null,
}
const block: TimeBlock = {
  id: '00000000-0000-4000-8000-0000000000f1', title: 'Siamux work', taskId: null, areaId: null, kind: 'focus',
  startMs: at(today, 11), endMs: at(today, 12), timeZone: systemZone(), localDate: today, startTime: '11:00',
  durationMinutes: 60, notes: '', status: 'planned', revision: 0,
}
const range: OccurrenceRange = { occurrences: [trip, lecture], truncated: false }

function render(node: ReactNode, ranges: { from: string; to: string }[]) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  client.setQueryData(tasksKey, overview)
  for (const { from, to } of ranges) {
    client.setQueryData(occurrencesKey(from, to, systemZone()), range)
    client.setQueryData(blocksRangeKey(from, to, systemZone()), [block])
  }
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const noop = () => {}
const handlers = { onSelect: noop, onCreate: noop, onShiftEvent: noop, onShiftBlock: noop, onDropTask: noop }

describe('calendar surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: `#calendar/${today}` } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders the month view with layers, views, navigation and items', () => {
    const html = render(<CalendarPage />, [viewRange('month', today)])
    for (const text of ['Calendar', 'Events', 'Deadlines', 'Tasks', 'Day', 'Week', 'Month', 'Agenda', 'Upcoming deadlines',
      '+ Event', 'Previous', 'Next', 'Today', 'More calendar actions', 'COMP 301 – Lecture', 'Travel – Home', '+2 more']) {
      expect(html).toContain(text)
    }
    expect(html).toContain('accept=".ics,text/calendar"')
  })

  it('renders the week grid with an all-day row, hour lines and draggable items', () => {
    const html = render(<TimeGrid dates={[today, addDays(today, 1)]} today={today} nowMs={at(today, 10)} occurrences={range.occurrences}
      blocks={[block]} tasks={{ deadlines: () => [task], planned: () => [], milestones: () => [{ id: 'm1', projectId: 'p1', projectName: 'Siamux', title: 'Load tests', dueDate: '2026-12-16', status: 'open', revision: 0 }] }} layers={{ events: true, deadlines: true, tasks: true }}
      areas={new Map([[area.id, area]])} selected={null} handlers={handlers} />, [])
    expect(html).toContain('all-day')
    expect(html).toContain('Alt plus arrow keys move it')
    expect(html).toContain('calendar-resize')
    expect(html).toContain('time block')
    expect(html).toContain('aria-label="Now"')
    expect(html).toContain('draggable="true"')
  })

  it('renders the detail panel like the reference', () => {
    const html = render(<EventPanel selection={{ kind: 'event', occurrence: lecture }} areas={[area]} tasks={[task]} onClose={noop}
      onEdit={noop} onDuplicate={noop} onDeleted={noop} onScheduleTask={noop} onDeleteBlock={noop} scheduling={false} schedulingError={null} />, [])
    for (const text of ['COMP 301 – Lecture', 'Sci Building 101', 'Classes', 'Consensus &amp; Replication', 'Related task',
      'Review lecture notes', 'Edit event', 'Duplicate event', 'Delete event']) expect(html).toContain(text)
    const taskHtml = render(<EventPanel selection={{ kind: 'task', task, reason: 'deadline' }} areas={[area]} tasks={[task]} onClose={noop}
      onEdit={noop} onDuplicate={noop} onDeleted={noop} onScheduleTask={noop} onDeleteBlock={noop} scheduling={false} schedulingError={null} />, [])
    expect(taskHtml).toContain('Schedule time block')
    expect(taskHtml).toContain('The deadline stays as it is')
  })

  it('renders the Home widgets from the shared queries', () => {
    const itinerary = render(<ItineraryWidget config={{ title: 'Today' }} />, [{ from: today, to: addDays(today, 1) }])
    for (const text of ['All day', 'Travel – Home', 'COMP 301 – Lecture', 'Siamux work', 'Plan today', 'Open calendar']) expect(itinerary).toContain(text)
    const upcoming = render(<UpcomingEventsWidget config={{ title: 'Soon', days: 7, limit: 8 }} />, [{ from: today, to: addDays(today, 7) }])
    expect(upcoming).toContain('Today')
    expect(upcoming).toContain('COMP 301 – Lecture')
    const empty = render(<UpcomingEventsWidget config={{ title: 'Soon', days: 3, limit: 8 }} />, [])
    expect(empty).toContain('Loading events')
  })
})


describe('external calendars', () => {
  const incoming: Occurrence = { ...lecture, externalSource: 'Synthetic source', areaId: null, taskId: null }

  it('offers opt-in Settings and presents the file-only policy', () => {
    const client = new QueryClient()
    client.setQueryData(['calendar', 'external-sources'], [
      { id: lecture.eventId, name: 'Synthetic source', timeZone: 'UTC', enabled: true, eventCount: 3, revision: 0, lastSyncedAt: 1_800_000_000_000 },
      { id: trip.eventId, name: 'Paused source', timeZone: 'UTC', enabled: false, eventCount: 1, revision: 0, lastSyncedAt: null },
    ])
    const html = renderToString(<QueryClientProvider client={client}><ExternalCalendarSettings /></QueryClientProvider>)
    for (const text of ['External calendars', 'Enable read-only file sync', 'Add external calendar',
      'Choose latest .ics export', 'Paused source', 'Disable', 'read-only']) {
      expect(html).toContain(text)
    }
    expect(html.match(/type="file"/g)).toHaveLength(1)
  })

  it('renders synced events as selectable and read-only in the detail panel and time grid', () => {
    const details = render(<EventPanel selection={{ kind: 'event', occurrence: incoming }} areas={[]} tasks={[]} onClose={noop}
      onEdit={noop} onDuplicate={noop} onDeleted={noop} onScheduleTask={noop} onDeleteBlock={noop}
      scheduling={false} schedulingError={null} />, [])
    expect(details).toContain('Synthetic source')
    expect(details).toContain('Read-only')
    expect(details).not.toContain('Edit event')
    expect(details).not.toContain('Delete event')
    const grid = render(<TimeGrid dates={[today]} today={today} nowMs={at(today, 10)}
      occurrences={[incoming, { ...trip, externalSource: 'Synthetic source' }]} blocks={[]}
      tasks={{ deadlines: () => [], planned: () => [], milestones: () => [] }}
      layers={{ events: true, deadlines: false, tasks: false }} areas={new Map()} selected={null} handlers={handlers} />, [])
    expect(grid).toContain('draggable="false"')
    expect(grid).toContain('read-only')
    expect(grid).not.toContain('calendar-resize')
    expect(grid).not.toContain('Alt plus arrow keys move it')
  })
})

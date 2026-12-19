import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/timeline.json'
import type { TimelineItem, TimelineSettings as Saved, TimelineView } from '../features/timeline/contracts'
import { EntryDialog } from '../features/timeline/EntryDialog'
import { ExportDialog } from '../features/timeline/ExportDialog'
import { heatmapRange, rangeOf } from '../features/timeline/logic'
import { heatmapKey, timelineSettingsKey, timelineViewKey } from '../features/timeline/query'
import TimelinePage, { emptyMessage, queryOf, TimelineRow } from '../features/timeline/TimelinePage'
import TimelineSettings from '../features/timeline/TimelineSettings'
import { recentQuery, RecentActivityWidget } from '../features/timeline/widgets'
import { systemZone, today as todayOf } from '../lib/time'

// Render smoke tests with synthetic data: every timeline surface renders its
// controls and its empty, loading and error-free states.
const today = todayOf()
const zone = systemZone()
const event = { ...(fixtures.eventItem as TimelineItem), localDate: today }
const manual = { ...(fixtures.manualItem as TimelineItem), localDate: today, entry: { ...fixtures.manualItem.entry!, localDate: today } } as TimelineItem
const journal: TimelineItem = {
  ...event, id: '6a1b2c3d-4e5f-4a60-8b1c-2d3e4f5a6b09', eventType: 'journal.entry_created', group: 'journal',
  label: 'Wrote in journal', title: 'Journal entry', private: true, project: null, area: null,
  target: { type: 'journal_entry', id: '6a1b2c3d-4e5f-4a60-8b1c-2d3e4f5a6b10' }, entityType: 'journal_entry',
}
const gone: TimelineItem = { ...event, id: '6a1b2c3d-4e5f-4a60-8b1c-2d3e4f5a6b11', title: 'Deleted item', state: 'deleted', target: null, project: null }
const view: TimelineView = {
  ...(fixtures.view as TimelineView), from: rangeOf('week', today).from, to: rangeOf('week', today).to,
  days: [{ date: today, items: [event, journal, manual, gone] }], total: 4, hiddenCount: 1,
  counts: [{ group: 'tasks', count: 2 }, { group: 'journal', count: 1 }, { group: 'manual', count: 1 }],
}
const settings: Saved = {
  recordActivity: false, revision: 0, kinds: [
    { eventType: 'task.completed', group: 'tasks', label: 'Completed task', recording: true },
    { eventType: 'journal.entry_created', group: 'journal', label: 'Wrote in journal', recording: false },
  ],
}
const noFilters = { group: null, projectId: '', topicId: '', areaId: '', search: '', includeHidden: false }

function render(node: ReactNode, seed: (client: QueryClient) => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const seedPage = (data: TimelineView) => (client: QueryClient) => {
  client.setQueryData(timelineViewKey(queryOf(rangeOf('week', today), zone, noFilters)), data)
  client.setQueryData(heatmapKey({ ...heatmapRange(today), timeZone: zone }), {
    ...heatmapRange(today), days: [{ date: today, count: 4 }], max: 4,
  })
}

describe('timeline surfaces render', () => {
  it('renders the workspace: periods, tabs, filters, days, links and the side panel', () => {
    const html = render(<TimelinePage />, seedPage(view))
    for (const text of ['Timeline', 'Today', 'This week', 'This month', 'Range', 'Previous period', 'All', 'Tasks', 'Projects',
      'Learning', 'Journal', 'Resources', 'Manual', 'Search the timeline…', 'Every project', 'Every area', 'Show hidden (1)',
      'Completed task', 'Write lab report', 'Thesis', 'Wrote in journal', 'Journal entry', 'Private', 'Walked by the river',
      'Deleted item', 'No longer exists', '+ Add entry', 'Export…', 'Activity', 'Last 6 months', '1 active day',
      '2 task updates', '1 journal entry']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain(`href="#tasks/${event.target!.id}"`)
    expect(html).toContain('href="#journal/6a1b2c3d-4e5f-4a60-8b1c-2d3e4f5a6b10"')
    expect(html).toContain('aria-pressed="true"')
  })

  it('shows loading and empty states', () => {
    expect(render(<TimelinePage />)).toContain('Loading your timeline…')
    const empty = render(<TimelinePage />, seedPage({ ...view, days: [], total: 0, counts: [], hiddenCount: 0 }))
    expect(empty).toContain('Nothing recorded in this period yet')
    expect(empty).toContain('Add an entry')
    expect(empty).toContain('Nothing recorded in this period.')
    expect(emptyMessage(true, 0)).toBe('Nothing matches these filters in this period.')
    expect(emptyMessage(false, 2)).toContain('2 hidden entries')
  })

  it('renders row actions for events and manual entries', () => {
    const row = render(<ol><TimelineRow item={{ ...event, hiddenAt: 1 }} onEdit={() => {}} onDelete={() => {}} onStatus={() => {}} /></ol>)
    expect(row).toContain('Hidden')
    expect(row).toContain('Actions for Write lab report')
    const entry = render(<ol><TimelineRow item={manual} onEdit={() => {}} onDelete={() => {}} onStatus={() => {}} /></ol>)
    expect(entry).toContain('Manual entry')
    expect(entry).not.toContain('href=')
  })

  it('renders the recent-activity widget redacted, with its empty and loading states', () => {
    const redacted: TimelineItem = { ...manual, title: 'Private entry', private: true, entry: null }
    const seeded = (items: TimelineItem[]) => (client: QueryClient) => {
      client.setQueryData(timelineViewKey(recentQuery(today, 7, zone)), {
        ...view, days: items.length ? [{ date: today, items }] : [], total: items.length,
      })
      client.setQueryData(timelineSettingsKey, { ...settings, recordActivity: true })
    }
    const html = render(<RecentActivityWidget config={{ title: 'Recent', limit: 5, days: 7 }} />, seeded([event, journal, redacted]))
    for (const text of ['Write lab report', 'Journal entry', 'Private entry', 'Completed task · Today', 'Open Timeline']) {
      expect(html, text).toContain(text)
    }
    expect(html).not.toContain('Walked by the river')
    expect(render(<RecentActivityWidget config={{ title: 'Recent', limit: 5, days: 7 }} />, seeded([]))).toContain('Nothing recorded in the last 7 days.')
    expect(render(<RecentActivityWidget config={{ title: 'Recent', limit: 5, days: 7 }} />)).toContain('Loading recent activity…')
  })

  it('renders the Settings card with per-kind toggles and the global notice', () => {
    const html = render(<TimelineSettings />, client => client.setQueryData(timelineSettingsKey, settings))
    for (const text of ['Activity and timeline', 'Record activity is off', 'Tasks', 'Completed task', 'Journal', 'Wrote in journal',
      'Record all', 'Record none', 'Save activity choices']) {
      expect(html, text).toContain(text)
    }
    expect(render(<TimelineSettings />)).toContain('Loading activity settings…')
  })

  it('renders the entry and export dialogs with privacy and confirmation', () => {
    const entry = render(<EntryDialog defaultDate={today} areas={view.options.areas} onClose={() => {}} onSaved={() => {}} />)
    for (const text of ['Add to timeline', 'What happened', 'Date', 'Time', 'Note', 'No area', 'Personal', 'Private —', 'Add entry']) {
      expect(entry, text).toContain(text)
    }
    const editing = render(<EntryDialog entry={manual.entry!} defaultDate={today} areas={[]} onClose={() => {}} onSaved={() => {}} />)
    expect(editing).toContain('Edit entry')
    expect(editing).toContain('Walked by the river')
    const exporter = render(<ExportDialog range={rangeOf('week', today)} label="this week" timeZone={zone} groups={['tasks']} onClose={() => {}} />)
    for (const text of ['Export timeline', 'CSV (spreadsheets)', 'JSON (structured)', 'Only Tasks', 'Include hidden entries',
      'I understand this file contains my personal activity history.', 'Export CSV']) {
      expect(exporter, text).toContain(text)
    }
    expect(exporter).toMatch(/<button[^>]*disabled=""[^>]*>Export CSV/)
  })
})

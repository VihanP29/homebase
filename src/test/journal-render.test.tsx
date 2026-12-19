import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterEach, describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/journal.json'
import type { Entry, JournalMonth, JournalStatus, Template } from '../features/journal/contracts'
import { JournalEditor } from '../features/journal/JournalEditor'
import JournalPage, { MonthCalendar } from '../features/journal/JournalPage'
import { monthOf } from '../features/journal/logic'
import { entryKey, monthKey, statusKey, templatesKey } from '../features/journal/query'
import { TemplatesPanel } from '../features/journal/Templates'
import { JournalWidget } from '../features/journal/widgets'
import { localDate } from '../features/tasks/views'

// Render smoke tests with synthetic data: every Journal surface renders its
// controls and its empty, loading and error-free states.
const entry = fixtures.entry as Entry
const month = fixtures.month as JournalMonth
const template = fixtures.template as Template
const today = localDate()

function render(node: ReactNode, seed: (client: QueryClient) => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const saved = globalThis.location
const at = (hash: string) => Object.assign(globalThis, { location: { hash } })
afterEach(() => { Object.assign(globalThis, { location: saved }) })

describe('journal surfaces render', () => {
  it('renders the workspace with tabs, list, search and an open entry', () => {
    at(`#journal/${entry.id}`)
    const html = render(<JournalPage />, client => {
      client.setQueryData(entryKey(entry.id), entry)
      client.setQueryData(monthKey('2026-12', false), month)
      client.setQueryData(templatesKey, [template])
    })
    for (const text of ['Journal', 'Entries', 'Calendar', 'Templates', '+ Entry', 'Search your journal…', 'Include archived',
      'Reflections on the quarter', 'Mood', 'Energy', 'Good', 'High', 'Bold', 'Bulleted list', 'Preview',
      'Insert day’s activity', 'Template…', 'Evening reflection', 'Images and files', 'mountain.png', 'Related',
      'Ship Homebase', 'Beta', 'Archived', 'Private', 'Allow rediscovery', 'Archive', 'Delete…', 'Saved']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain('aria-current="true"')
    expect(html).toContain(`href="#goals/${entry.links[0].targetId}"`)
    expect(html).toContain(`href="#projects/${entry.links[1].context}"`)
  })

  it('shows loading, empty and invalid states', () => {
    at('#journal')
    const loading = render(<JournalPage />)
    expect(loading).toContain('Loading entries…')
    expect(loading).toContain('Write today’s entry')
    const empty = render(<JournalPage />, client => {
      client.setQueryData(monthKey(monthOf(today), false), { month: monthOf(today), days: [], entries: [], tags: [] })
    })
    expect(empty).toContain('No entries in')
    expect(empty).toContain('Write one')
    at('#journal/nonsense')
    expect(render(<JournalPage />)).toContain('That Journal link isn’t valid.')
    at(`#journal/${entry.id}`)
    expect(render(<JournalPage />)).toContain('Loading entry…')
  })

  it('opens a composer for a day without entries', () => {
    at('#journal/day/2026-12-20')
    const html = render(<JournalPage />, client => {
      client.setQueryData(monthKey('2026-12', false), month)
    })
    expect(html).toContain('Save entry')
    expect(html).toContain('aria-label="New entry"')
    expect(html).not.toContain('Delete…')
  })

  it('renders an archived entry read-only with restore', () => {
    const html = render(<JournalEditor entry={{ ...entry, archivedAt: 1 }} date={entry.localDate} templates={[]} onClose={() => {}} />)
    expect(html).toContain('archived and read-only')
    expect(html).toContain('Restore')
    expect(html).not.toContain('Save</button>')
  })

  it('renders the month calendar with entry counts', () => {
    const html = render(<MonthCalendar data={month} today="2026-12-15" selected="2026-12-15" />)
    expect(html).toContain('aria-current="date"')
    expect(html).toContain('1 entry')
    expect(html).toContain('href="#journal/day/2026-12-15"')
  })

  it('renders templates with empty and filled states', () => {
    expect(render(<TemplatesPanel onWrite={() => {}} />)).toContain('Loading templates…')
    const empty = render(<TemplatesPanel onWrite={() => {}} />, client => client.setQueryData(templatesKey, []))
    expect(empty).toContain('No templates yet')
    expect(empty).toContain('Add “Evening reflection”')
    const filled = render(<TemplatesPanel onWrite={() => {}} />, client => client.setQueryData(templatesKey, [template]))
    expect(filled).toContain('Evening reflection')
    expect(filled).toContain('+ Template')
  })

  it('renders the Home widget without any entry text', () => {
    const status: JournalStatus = { date: today, todayCount: 1, lastEntryDate: today, totalCount: 3 }
    const html = render(<JournalWidget config={{ title: 'Journal', showPrompt: true }} />,
      client => client.setQueryData(statusKey(today), status))
    expect(html).toContain('1 entry today.')
    expect(html).toContain(`href="#journal/day/${today}"`)
    expect(html).toContain('Write')
    for (const secret of [entry.title!, 'Feeling good', 'Quarter']) expect(html).not.toContain(secret)
    expect(render(<JournalWidget config={{ title: 'Journal', showPrompt: false }} />)).toContain('Loading…')
  })
})

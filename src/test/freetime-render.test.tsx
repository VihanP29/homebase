import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterEach, describe, expect, it } from 'vitest'
import type { Rediscovery, SuggestQuery, TimeWindow } from '../features/freetime/contracts'
import FreeTimePage from '../features/freetime/FreeTimePage'
import { hiddenKey, recommendationSettingsKey, rediscoveryKey, suggestionsKey } from '../features/freetime/query'
import RecommendationSettings from '../features/freetime/RecommendationSettings'
import { RediscoveryWidget } from '../features/freetime/widgets'
import { set, settings, suggestion } from './freetime-fixtures'

// Render smoke tests with synthetic data. FreeTimePage picks a random seed,
// so suggestion queries are seeded through a fixed `crypto` stub.
const saved = { location: globalThis.location, crypto: globalThis.crypto }
const seedQuery = (window: TimeWindow = 'short'): SuggestQuery => ({ context: { window }, seed: 99, skipped: [], mode: 'best' })

function render(node: ReactNode, seed: (client: QueryClient) => void = () => {}, hash = '#free-time') {
  Object.assign(globalThis, { location: { hash } })
  Object.defineProperty(globalThis, 'crypto', {
    configurable: true,
    value: { getRandomValues: (array: Uint32Array) => { array[0] = 99; return array }, randomUUID: () => '7a1c2a40-0000-4000-8000-000000000099' },
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

afterEach(() => {
  Object.assign(globalThis, { location: saved.location })
  Object.defineProperty(globalThis, 'crypto', { configurable: true, value: saved.crypto })
})

const forgotten: Rediscovery = {
  enabled: true, frequency: 'sometimes', total: 5,
  items: [
    suggestion({ reasons: [{ code: 'source', text: 'a video you saved to watch' }], why: 'a video you saved to watch' }),
    suggestion({ entity: { entityType: 'project', entityId: '7a1c2a40-0000-4000-8000-000000000005' }, title: 'Agent handoff ideas',
      category: 'project', categoryLabel: 'Project idea', activity: 'make', group: 'ideas', minutes: null,
      reasons: [{ code: 'source', text: 'an older idea in your project backlog' }], why: 'an older idea in your project backlog' }),
  ],
}

describe('Free-Time Mode renders', () => {
  it('shows the chooser, the suggestion with its reasons and every action', () => {
    const html = render(<FreeTimePage />, client => {
      client.setQueryData(suggestionsKey(seedQuery()), set())
      client.setQueryData(rediscoveryKey(false), forgotten)
    })
    for (const text of ['Free-Time Mode', 'Surprise me', 'Available time', '5–15 min', '15–30 min', 'An afternoon', 'Energy',
      'Activity', 'Go out', 'More filters', 'Recommended for you', 'How databases store data', 'Video · 24 min',
      'Saved ', 'Why this?', 'fits a 30-minute break · you rated it 4/5', '▶ Start', 'Another suggestion',
      'Save for later', 'Experienced', 'Snooze', 'Hide', 'Other ideas', 'Modern concurrency patterns', 'Rediscover',
      '5 saved interests haven’t been revisited in a while.', 'Browse forgotten items']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain('aria-pressed="true"')
    expect(html).not.toMatch(/fail|wasted|overdue/i)
  })

  it('shows loading, disabled and gentle nothing-fits states', () => {
    expect(render(<FreeTimePage />)).toContain('Finding something for your free time…')
    expect(render(<FreeTimePage />, client => client.setQueryData(suggestionsKey(seedQuery()),
      set({ enabled: false, hasCandidates: false, primary: null, others: [], remaining: 0 })))).toContain('Recommendations are turned off.')
    const hint = render(<FreeTimePage />, client => client.setQueryData(suggestionsKey(seedQuery()),
      set({ primary: null, others: [], remaining: 0, nothingFits: { longerWindow: 'long', relaxFilters: true, allSeen: false } })))
    expect(hint).toContain('Nothing quite fits 15–30 min')
    expect(hint).toContain('Try 1–2 hours')
    expect(hint).toContain('Clear filters')
    const empty = render(<FreeTimePage />, client => client.setQueryData(suggestionsKey(seedQuery()),
      set({ hasCandidates: false, primary: null, others: [], remaining: 0 })))
    expect(empty).toContain('Nothing saved yet')
    expect(empty).toContain('Save ideas in Explore')
  })

  it('renders Rediscover with tabs and card actions', () => {
    const html = render(<FreeTimePage />, client => client.setQueryData(rediscoveryKey(true), forgotten), '#free-time/rediscover')
    for (const text of ['Rediscover', 'For you', 'Watch &amp; listen', 'Places', 'Learning', 'No deadlines, no backlog pressure',
      'Video · 24 min', 'Project idea', 'A video you saved to watch.', 'An older idea in your project backlog.', 'Revisit', 'Preferences']) {
      expect(html, text).toContain(text)
    }
    expect(render(<FreeTimePage />, client => client.setQueryData(rediscoveryKey(true), { ...forgotten, items: [], total: 0 }), '#free-time/rediscover'))
      .toContain('Nothing is waiting')
  })
})

describe('rediscovery widget and settings card render', () => {
  it('lists items with snooze, dismiss and archive only where available', () => {
    const html = render(<RediscoveryWidget config={{ title: 'Rediscover', limit: 3 }} />, client => client.setQueryData(rediscoveryKey(false), forgotten))
    expect(html).toContain('Snooze How databases store data for a week')
    expect(html).toContain('Dismiss Agent handoff ideas')
    expect(html).toContain('Archive Agent handoff ideas')
    expect(html).not.toContain('Archive How databases store data')
    expect(html).toContain('3 more to rediscover')
    expect(render(<RediscoveryWidget config={{ title: 'Rediscover', limit: 3 }} />)).toContain('Looking for forgotten items…')
    expect(render(<RediscoveryWidget config={{ title: 'Rediscover', limit: 3 }} />, client => client.setQueryData(rediscoveryKey(false), { ...forgotten, items: [], total: 0 })))
      .toContain('Nothing forgotten right now')
  })

  it('renders every preference control', () => {
    const html = render(<RecommendationSettings />, client => {
      client.setQueryData(recommendationSettingsKey, { ...settings, excludedCategories: ['book'], dismissedCount: 2 })
      client.setQueryData(hiddenKey, [])
    })
    for (const text of ['Recommendations', 'Suggest things to do and resurface forgotten items', 'Rarely', 'Sometimes', 'Often',
      'days', 'Never suggest', 'Books', 'Someday projects', 'Reset recommendation history…', 'Hidden items', '(2)', 'Show hidden items']) {
      expect(html, text).toContain(text)
    }
    expect(render(<RecommendationSettings />)).toContain('Loading recommendation settings…')
  })
})

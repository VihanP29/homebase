import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/reviews.json'
import type { DailyExtras, Objectives, Overview, ReviewView } from '../features/reviews/contracts'
import { DailyReviewExtras } from '../features/reviews/DailyReviewExtras'
import { HistoryView } from '../features/reviews/History'
import { dailyKey, objectivesKey, overviewKey, viewKey } from '../features/reviews/query'
import { ReviewScreen } from '../features/reviews/ReviewScreen'
import WeeklyResetPage, { StartCard } from '../features/reviews/WeeklyResetPage'
import { WeeklyObjectivesWidget } from '../features/reviews/widgets'
import { systemZone } from '../lib/time'

// Render smoke tests with synthetic data: every Weekly Reset surface renders
// its controls and its empty and loading states, and none shows private text.
const draft = fixtures.draft as unknown as ReviewView
const completed = fixtures.completed as unknown as ReviewView
const overview = fixtures.overview as unknown as Overview
const objectives = fixtures.objectives as unknown as Objectives
const daily = fixtures.daily as unknown as DailyExtras
const zone = systemZone()

function render(node: ReactNode, seed: (client: QueryClient) => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

describe('weekly reset surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: '#weekly-reset' } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders a draft per the mock with stats, highlights, priorities and sections', () => {
    const html = render(<ReviewScreen view={draft} thisYear={2027} />)
    for (const text of ['Weekly Reset', 'Jan 11 – Jan 17', 'Draft', 'Tasks completed', 'Projects worked on',
      'Learning sessions', '1.5 h', 'Journal entries', 'Highlights', 'Kept up with gym', 'Next week priorities',
      'Write design doc', '+ Add', 'Responsibilities', 'Projects', 'Learning', 'Personal life', 'Inbox',
      'Weekly spending', 'Monthly budgets', 'Studio rental', 'Shopping needs', 'Pears', 'Private capture', 'Plan Jan 18', 'Archive',
      'Skip', 'Reflection', 'Private', 'Save Review', 'Save to Journal']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain('Synthetic reflection') // the user's own textarea
    expect(html).not.toContain('zanzibar')
  })

  it('renders a completed review read-only from its snapshot', () => {
    const html = render(<ReviewScreen view={completed} thisYear={2027} />)
    for (const text of ['Saved', 'Later changes elsewhere don’t alter it', 'Priorities chosen', 'Show reflection']) {
      expect(html, text).toContain(text)
    }
    for (const text of ['Save Review', 'Plan Jan 18', '>Skip<', '+ Add']) expect(html, text).not.toContain(text)
    // Private until the user opens it.
    expect(html).not.toContain('<p>Synthetic reflection</p>')
  })

  it('shows skipped sections as skipped', () => {
    const skipped: ReviewView = {
      ...draft, review: { ...draft.review, skippedSections: ['learning', 'finances'] },
      week: { ...draft.week, learning: null, finances: null },
    }
    const html = render(<ReviewScreen view={skipped} thisYear={2027} />)
    expect(html).toContain('Skipped this week.')
    expect(html).toContain('Include')
    expect(html).not.toContain('Studio rental')
  })

  it('offers to start a week and shows loading, history and empty states', () => {
    const empty: Overview = { ...overview, current: null, history: [] }
    const start = render(<StartCard overview={empty} thisYear={2027} />)
    expect(start).toContain('Start this week’s reset')
    expect(start).toContain('Review last week instead')
    expect(render(<WeeklyResetPage />)).toContain('Loading Weekly Reset…')
    const current = render(<WeeklyResetPage />, client => {
      client.setQueryData(overviewKey(zone), overview)
      client.setQueryData(viewKey(overview.current!.id), completed)
    })
    expect(current).toContain('Priorities chosen')
    const history = render(<HistoryView overview={overview} thisYear={2027} />)
    for (const text of ['Review history', 'Past reviews', 'Compare selected', 'Sections in new reviews', 'Finances &amp; shopping']) {
      expect(history, text).toContain(text)
    }
    expect(render(<HistoryView overview={empty} thisYear={2027} />)).toContain('No reviews yet')
  })

  it('renders the weekly-objectives widget with data, empty and loading states', () => {
    const config = { title: 'Weekly objectives', showDone: true }
    expect(render(<WeeklyObjectivesWidget config={config} />)).toContain('Loading weekly objectives…')
    const html = render(<WeeklyObjectivesWidget config={config} />, client => client.setQueryData(objectivesKey(zone), objectives))
    expect(html).toContain('Write design doc')
    expect(html).toContain('From the week of Jan 11')
    expect(html).not.toContain('Synthetic reflection')
    const none: Objectives = { ...objectives, reviewId: null, reviewWeekStart: null, priorities: [], thisWeekState: null, thisWeekReviewId: null }
    const empty = render(<WeeklyObjectivesWidget config={config} />, client => client.setQueryData(objectivesKey(zone), none))
    expect(empty).toContain('No priorities yet')
    expect(empty).toContain('Start Weekly Reset')
  })

  it('renders DailyReviewExtras with completed tasks, focus and the journal link', () => {
    expect(render(<DailyReviewExtras date={daily.date} />)).toContain('Loading today’s summary…')
    const html = render(<DailyReviewExtras date={daily.date} />, client => client.setQueryData(dailyKey(daily.date), daily))
    for (const text of ['Completed today', 'Ship retry logic', 'Focus', 'No focus sessions finished today.', 'Journal',
      '#journal/day%2F2027-01-14']) {
      expect(html, text).toContain(text)
    }
  })
})

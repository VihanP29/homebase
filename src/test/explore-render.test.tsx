import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/explore.json'
import captureFixtures from '../../contracts/fixtures/capture.json'
import type { InboxItem } from '../features/capture/contracts'
import type { ExploreItem, ExploreOverview } from '../features/explore/contracts'
import { ConvertPanel } from '../features/explore/ConvertPanel'
import { ExploreDetail } from '../features/explore/ExploreDetail'
import ExplorePage from '../features/explore/ExplorePage'
import { ConvertToExploreButton, ExploreConversionInfo } from '../features/explore/InboxConversion'
import { overviewKey } from '../features/explore/query'
import { QuickAdd } from '../features/explore/QuickAdd'
import { SavedPlacesWidget } from '../features/explore/widgets'

// Render smoke tests with synthetic data: every Explore surface renders its
// controls and its empty and loading states, without deadline language.
const video = fixtures.item as ExploreItem
const cafe = fixtures.place as ExploreItem
const overview: ExploreOverview = {
  items: [video, { ...cafe, state: 'saved', experiencedAt: null }], tags: video.tags,
  inboxConversions: [{ itemId: cafe.sourceInboxItemId!, exploreItemId: cafe.id, convertedAt: 1800000000000 }],
}

function render(node: ReactNode, data: ExploreOverview | null = overview) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  if (data) client.setQueryData(overviewKey, data)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const noObligation = (html: string) => {
  for (const word of ['Overdue', 'overdue', 'Due ', 'Deadline', 'deadline', 'Failed']) expect(html, word).not.toContain(word)
}

describe('explore surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: `#explore/${video.id}` } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders the workspace with tabs, filters, cards and the open item', () => {
    const html = render(<ExplorePage />)
    for (const text of ['Explore', '+ Add', 'All', 'Watch', 'Read', 'Eat', 'Visit', 'Try', 'Ideas', 'Search Explore…',
      'Any length', 'Any cost', 'Any interest', 'Modern database systems explained', 'Somi Cafe', 'A cozy cafe to try',
      '22 min', 'Bookmark Somi Cafe', 'Remove bookmark from Modern', 'Open link', 'Mark experienced', 'Keep in Library',
      'Make a task…', 'Make a project…', 'Archive']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain('aria-current="true"')
    noObligation(html)
  })

  it('shows loading and empty states', () => {
    expect(render(<ExplorePage />, null)).toContain('Loading Explore…')
    const empty = render(<ExplorePage />, { items: [], tags: [], inboxConversions: [] })
    expect(empty).toContain('Nothing saved yet')
    expect(empty).toContain('Save your first idea')
  })

  it('renders the detail for an experienced, converted item and an archived one', () => {
    const html = render(<ExploreDetail item={cafe} onClose={() => {}} />)
    for (const text of ['Revisit', 'Experienced 2 times', 'Riverside', 'Low cost', 'Inbox capture', 'Add image…',
      'Add a link to keep it in your Library too.', 'Task']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain(`href="#tasks/${cafe.conversions[0].taskId}"`)
    noObligation(html)
    const archived = render(<ExploreDetail item={{ ...video, archivedAt: 1 }} onClose={() => {}} />)
    expect(archived).toContain('Restore')
    expect(archived).toContain('Restore this item to turn it into a task or project.')
    expect(archived).not.toContain('Make a task…')
    const linked = render(<ExploreDetail item={video} onClose={() => {}} />)
    expect(linked).toContain(`href="#library/${video.resourceId}"`)
  })

  it('renders quick add, the convert panel and the Inbox pieces', () => {
    const add = render(<QuickAdd />)
    for (const text of ['Add to Explore', 'Category', 'Also keep in Library', 'No dates or reminders']) expect(add).toContain(text)
    expect(render(<ConvertPanel item={video} />)).toContain('Pursue it')

    const capture = captureFixtures.inboxItem as InboxItem
    const button = render(<ConvertToExploreButton item={{ ...capture, state: 'inbox', conversion: null }} />)
    expect(button).toContain('Explore')
    expect(button).not.toContain('disabled=""')
    expect(render(<ConvertToExploreButton item={{ ...capture, state: 'archived' }} />)).toContain('disabled=""')
    expect(render(<ExploreConversionInfo itemId={cafe.sourceInboxItemId!} />)).toContain('Open “Somi Cafe”')
  })

  it('renders the saved-places widget with data, empty and loading states', () => {
    const html = render(<SavedPlacesWidget config={{ title: 'Saved places', limit: 5, bookmarkedOnly: false }} />)
    expect(html).toContain('Somi Cafe')
    expect(html).not.toContain('Modern database systems')
    expect(render(<SavedPlacesWidget config={{ title: 'x', limit: 5, bookmarkedOnly: true }} />)).toContain('No bookmarked places yet')
    expect(render(<SavedPlacesWidget config={{ title: 'x', limit: 5, bookmarkedOnly: false }} />, null)).toContain('Loading saved places…')
  })
})

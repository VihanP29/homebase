import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/library.json'
import resourceFixtures from '../../contracts/fixtures/resources.json'
import type { Collection, Enrichment, Overview, RecentResource, ResourceDetails } from '../features/library/contracts'
import { CollectionCardBody } from '../features/library/CollectionCard'
import { CollectionPicker } from '../features/library/CollectionPicker'
import { CollectionView } from '../features/library/CollectionView'
import { ContinueShelf, ResourceRowMeta } from '../features/library/ContinueShelf'
import { LibraryCollections } from '../features/library/LibraryCollections'
import { NoteResources } from '../features/library/NoteResources'
import { enrichmentKey, overviewKey, recentKey } from '../features/library/query'
import { ResourceEnrichment } from '../features/library/ResourceEnrichment'
import { RecentlyAccessedWidget } from '../features/library/widgets'
import type { Library, Resource } from '../features/resources/contracts'
import { libraryKey } from '../features/resources/query'

// Render smoke tests with synthetic data: every enrichment surface renders
// its controls and its empty and loading states.
const link = resourceFixtures.resource as Resource
const file = resourceFixtures.fileResource as Resource
const library: Library = {
  resources: [link, file], projects: [resourceFixtures.projectOption], tags: link.tags,
  inboxConversions: [resourceFixtures.convertedItem],
}
const collection = fixtures.collection as Collection
const overview: Overview = {
  details: [fixtures.details as ResourceDetails, fixtures.fileDetails as ResourceDetails],
  collections: [collection, fixtures.archivedCollection as Collection],
  topics: [fixtures.topic], topicLinks: [fixtures.topicLink], notes: [fixtures.note], noteLinks: [fixtures.noteLink],
  continueIds: [link.id],
}
const enrichment = {
  ...fixtures.enrichment, annotations: [fixtures.annotation], duplicateHints: [fixtures.hint],
  suggestedTitle: 'Database storage internals', collectionIds: [collection.id],
} as Enrichment
const empty: Overview = { details: [], collections: [], topics: [], topicLinks: [], notes: [], noteLinks: [], continueIds: [] }

function render(node: ReactNode, data: { overview?: Overview | null; library?: Library | null; enrichment?: Enrichment; recent?: RecentResource[] } = {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  if (data.overview !== null) client.setQueryData(overviewKey, data.overview ?? overview)
  if (data.library !== null) client.setQueryData(libraryKey, data.library ?? library)
  client.setQueryData(enrichmentKey(link.id), data.enrichment ?? enrichment)
  if (data.recent) client.setQueryData(recentKey(6), data.recent)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

describe('library enrichment surfaces render', () => {
  it('renders the collections strip with reorder controls and archived collections', () => {
    const html = render(<LibraryCollections activeId={collection.id} />)
    for (const text of ['Collections', '+ New collection', 'Database internals', '2 resources', 'Archived collections']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain(`href="#library/collection/${collection.id}"`)
    expect(html).toContain('aria-current="page"')
    expect(render(<LibraryCollections />, { overview: empty })).toContain('No collections yet')
    expect(render(<LibraryCollections />, { overview: null })).toContain('Loading collections…')
  })

  it('renders a collection page with ordered members and states', () => {
    const html = render(<CollectionView collectionId={collection.id} />)
    for (const text of ['Database internals', 'Storage, indexes and replication.', 'Rename', '+ Add resource', 'Archive',
      'Interesting video on database storage internals', 'consensus.pdf', '21 min', 'At 12:30',
      `Move ${link.title} down`, `Remove ${link.title} from Database internals`]) {
      expect(html, text).toContain(text)
    }
    expect(html.indexOf(link.title)).toBeLessThan(html.indexOf('Consensus and replication'))
    const archivedHtml = render(<CollectionView collectionId={fixtures.archivedCollection.id} />)
    expect(archivedHtml).toContain('Restore')
    expect(archivedHtml).toContain('This archived collection is empty.')
    expect(archivedHtml).not.toContain('+ Add resource')
    expect(render(<CollectionView collectionId="7c2e4a6b-8d0f-4a1c-9e3b-5d7f9a1c3e0f" />)).toContain('This collection no longer exists.')
    expect(render(<CollectionView collectionId={collection.id} />, { overview: null })).toContain('Loading collection…')
  })

  it('renders enrichment in the inspector: progress, suggestion, hints, links and annotations', () => {
    const html = render(<ResourceEnrichment resource={link} />)
    for (const text of ['Progress', 'Stopped at', '12:30', 'Continue', 'Estimated time', 'Where you stopped', '21 min',
      'Suggested title from the address', 'Use this title', 'Possible duplicates', 'Same title on the same site',
      'Not a duplicate', 'Collections', 'Database internals', 'Learning topics', 'Database storage internals',
      'Referenced in notes', 'Storage engine notes', 'Annotations', '14:05', 'Pages are 8 KB', 'Add annotation', 'Delete…']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain(`href="#learning/${fixtures.topic.id}"`)
    expect(html).toContain(`href="#notes/${fixtures.note.id}"`)
    const readOnly = render(<ResourceEnrichment resource={{ ...link, archivedAt: 1 }} />)
    expect(readOnly).not.toContain('Add annotation')
    expect(readOnly).not.toContain('Use this title')
    expect(render(<ResourceEnrichment resource={link} />, { overview: null })).toContain('Loading progress')
  })

  it('renders the Continue shelf, row chips, picker, card, note resources and widget', () => {
    const shelf = render(<ContinueShelf />)
    expect(shelf).toContain('Continue')
    expect(shelf).toContain(`Continue ${link.title} at 12:30`)
    expect(render(<ContinueShelf />, { overview: empty })).toBe('')
    expect(render(<ResourceRowMeta resourceId={link.id} />)).toContain('At 12:30')
    expect(render(<ResourceRowMeta resourceId={file.id} />)).toBe('')

    const picker = render(<CollectionPicker onPick={() => {}} />)
    expect(picker).toContain('role="combobox"')
    expect(picker).toContain('aria-selected="true"')
    expect(picker).toContain('+ New collection')
    expect(picker).not.toContain('Old reading')
    expect(render(<CollectionPicker onPick={() => {}} exclude={[collection.id]} />)).toContain('No collections to place yet')
    expect(render(<CollectionPicker onPick={() => {}} />, { overview: null })).toContain('Loading collections…')

    const card = render(<CollectionCardBody collectionId={collection.id} />)
    expect(card).toContain('Database internals')
    expect(card).toContain(link.title)
    expect(render(<CollectionCardBody collectionId={null} />)).toContain('This collection was deleted.')

    const note = render(<NoteResources noteId={fixtures.note.id} />)
    expect(note).toContain(link.title)
    expect(note).toContain('+ Reference a resource')
    expect(render(<NoteResources noteId={fixtures.annotation.id} readOnly />)).toContain('doesn’t reference any resources')

    const widget = render(<RecentlyAccessedWidget config={{ title: 'Recently accessed', limit: 6 }} />,
      { recent: [fixtures.recent as RecentResource] })
    expect(widget).toContain(link.title)
    expect(widget).toContain('at 12:30')
    expect(widget).toContain(`Continue ${link.title}`)
    expect(render(<RecentlyAccessedWidget config={{ title: 'Recently accessed', limit: 6 }} />, { recent: [] }))
      .toContain('Resources you open from the Library appear here.')
    expect(render(<RecentlyAccessedWidget config={{ title: 'Recently accessed', limit: 6 }} />)).toContain('Loading recent resources…')
  })
})

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/resources.json'
import captureFixtures from '../../contracts/fixtures/capture.json'
import type { InboxItem } from '../features/capture/contracts'
import type { Library, Resource } from '../features/resources/contracts'
import { ConvertToResourceButton, ResourceConversionInfo } from '../features/resources/InboxConversion'
import LibraryPage from '../features/resources/LibraryPage'
import { ProjectResources } from '../features/resources/ProjectResources'
import { ResourceDetail } from '../features/resources/ResourceDetail'
import { ResourcePicker } from '../features/resources/ResourcePicker'
import { libraryKey } from '../features/resources/query'

// Render smoke tests with synthetic data: every Library surface renders its
// interactive controls and its empty and loading states.
const link = fixtures.resource as Resource
const file = fixtures.fileResource as Resource
const library: Library = {
  resources: [link, file], projects: [fixtures.projectOption], tags: link.tags, inboxConversions: [fixtures.convertedItem],
}

function render(node: ReactNode, data: Library | null = library) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  if (data) client.setQueryData(libraryKey, data)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

describe('library surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: `#library/${link.id}` } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders the Library with tabs, filters, rows and the open resource', () => {
    const html = render(<LibraryPage />)
    for (const text of ['Library', '+ Add', 'Articles', 'Videos', 'Files', 'Search library…', 'All projects',
      'Sort: Recent', 'Favorites', 'Archived', 'Interesting video on database storage internals',
      'consensus.pdf · 471 KB', 'In progress', '1 project', 'Open link', 'Mark link broken', 'Siamux']) {
      expect(html, text).toContain(text)
    }
    expect(html).toContain('aria-current="true"')
  })

  it('shows loading and empty states', () => {
    expect(render(<LibraryPage />, null)).toContain('Loading library…')
    const empty = render(<LibraryPage />, { resources: [], projects: [], tags: [], inboxConversions: [] })
    expect(empty).toContain('Your Library is empty')
    expect(empty).toContain('Add a link or file')
  })

  it('renders the inspector for a file resource with project link controls', () => {
    const html = render(<ResourceDetail resource={file} library={library} onClose={() => {}} />)
    expect(html).toContain('Save a copy')
    expect(html).not.toContain('Mark link broken')
    expect(html).toContain('Not linked to a project.')
    expect(html).toContain('Choose a project…')
    expect(html).toContain('Inbox capture')
    const archived = render(<ResourceDetail resource={{ ...link, archivedAt: 1 }} library={library} onClose={() => {}} />)
    expect(archived).toContain('Restore')
    expect(archived).toContain('Archived. Restore it to edit or link it.')
  })

  it('renders the picker as an accessible combobox and the project resources section', () => {
    const picker = render(<ResourcePicker onPick={() => {}} />)
    expect(picker).toContain('role="combobox"')
    expect(picker).toContain('role="listbox"')
    expect(picker).toContain('aria-selected="true"')
    expect(picker).toContain('+ New link or file')
    expect(render(<ResourcePicker onPick={() => {}} exclude={[link.id, file.id]} />)).toContain('Your Library is empty')
    expect(render(<ResourcePicker onPick={() => {}} />, null)).toContain('Loading resources…')

    const linked = render(<ProjectResources projectId={fixtures.projectOption.id} />)
    expect(linked).toContain('Unlink Interesting video')
    expect(linked).toContain('+ Link resource')
    const none = render(<ProjectResources projectId={fixtures.projectOption.id} readOnly />, { ...library, resources: [file] })
    expect(none).toContain('No resources linked yet.')
    expect(none).not.toContain('+ Link resource')
  })

  it('renders the Inbox conversion pieces', () => {
    const item = { ...(captureFixtures.inboxItem as InboxItem), state: 'inbox', conversion: null } as InboxItem
    expect(render(<ConvertToResourceButton item={item} />)).toContain('Resource')
    expect(render(<ConvertToResourceButton item={{ ...item, url: null }} />)).toContain('disabled')
    const info = render(<ResourceConversionInfo itemId={fixtures.convertedItem.itemId} />)
    expect(info).toContain('Saved to the Library')
    expect(info).toContain('Open “Consensus and replication”')
    expect(render(<ResourceConversionInfo itemId={link.id} />)).toBe('')
  })
})

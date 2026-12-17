import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/resources.json'
import {
  isCreateResult, isInboxConversion, isLibrary, isResource, type Library, type Resource,
} from '../features/resources/contracts'
import {
  activeFilterCount, defaultFilter, filterResources, groupCounts, inGroup, looksLikeUrl, matchesQuery, mergeResource,
  parseTags, pickerResults, resourceMessage, sortResources, subtitle,
} from '../features/resources/logic'
import { createdMessage } from '../features/resources/AddResource'
import { canConvertToResource, conversionMessage } from '../features/resources/InboxConversion'
import type { InboxItem } from '../features/capture/contracts'
import captureFixtures from '../../contracts/fixtures/capture.json'

const link = fixtures.resource as Resource
const file = fixtures.fileResource as Resource
let counter = 0
function resource(patch: Partial<Resource>): Resource {
  counter += 1
  return { ...link, id: `00000000-0000-4000-8000-${String(counter).padStart(12, '0')}`, ...patch }
}

describe('resource wire contract', () => {
  it('accepts the shared fixtures and rejects invalid shapes', () => {
    expect(isResource(link)).toBe(true)
    expect(isResource(file)).toBe(true)
    for (const patch of fixtures.invalidResources) expect(isResource({ ...link, ...patch }), JSON.stringify(patch)).toBe(false)
    expect(isResource({ ...file, attachment: null })).toBe(false)
    expect(isResource({ ...file, url: 'https://example.com' })).toBe(false)
    const library: Library = { resources: [link, file], projects: [fixtures.projectOption], tags: link.tags, inboxConversions: [fixtures.convertedItem] }
    expect(isLibrary(library)).toBe(true)
    expect(isLibrary({ ...library, inboxConversions: [{ ...fixtures.convertedItem, resourceId: 'x' }] })).toBe(false)
    expect(isLibrary({ resources: [], projects: [], tags: [] })).toBe(false)
    expect(isCreateResult({ resource: link, created: true, duplicate: false, linked: true })).toBe(true)
    expect(isCreateResult({ resource: link, created: true, duplicate: false })).toBe(false)
    const conversion = {
      itemId: fixtures.convertedItem.itemId, operationId: link.id, resourceId: file.id, createdResource: true,
      convertedAt: 1, resource: file, created: true,
    }
    expect(isInboxConversion(conversion)).toBe(true)
    expect(isInboxConversion({ ...conversion, resourceId: link.id })).toBe(false)
    expect(isInboxConversion({ ...conversion, resourceId: null, resource: null })).toBe(true)
  })
})

describe('library logic', () => {
  const article = resource({ title: 'B-tree internals', contentType: 'article', favorite: false, readingStatus: 'unread',
    projectIds: [], updatedAt: 3, lastOpenedAt: null, tags: [], notes: 'pages and splits', host: 'example.com', url: 'https://example.com/btree' })
  const video = resource({ title: 'Raft explained', contentType: 'video', updatedAt: 5, lastOpenedAt: 10 })
  const pdf = { ...file, id: '00000000-0000-4000-8000-0000000000f1', updatedAt: 4 }
  const old = resource({ title: 'Archived post', contentType: 'article', archivedAt: 9, updatedAt: 9 })
  const all = [article, video, pdf, old]

  it('filters by type tab, project, favorite, status, archive and search words', () => {
    expect(filterResources(all, defaultFilter).map(r => r.id)).toEqual([video.id, pdf.id, article.id])
    expect(filterResources(all, { ...defaultFilter, group: 'files' })).toEqual([pdf])
    expect(filterResources(all, { ...defaultFilter, group: 'videos' })).toEqual([video])
    expect(filterResources(all, { ...defaultFilter, favorites: true })).toEqual([video])
    expect(filterResources(all, { ...defaultFilter, status: 'unread' }).map(r => r.title)).toEqual(['Consensus and replication', 'B-tree internals'])
    expect(filterResources(all, { ...defaultFilter, projectId: link.projectIds[0] })).toEqual([video])
    expect(filterResources(all, { ...defaultFilter, archived: true })).toEqual([old])
    expect(filterResources(all, { ...defaultFilter, query: 'SPLITS example' })).toEqual([article])
    expect(filterResources(all, { ...defaultFilter, query: 'consensus.pdf' })).toEqual([pdf])
    expect(matchesQuery(video, 'databases'), 'tags are searchable').toBe(true)
    expect(matchesQuery(video, 'databases missing')).toBe(false)
    expect(inGroup(pdf, 'all')).toBe(true)
    const counts = groupCounts(all, defaultFilter)
    expect([counts.all, counts.articles, counts.videos, counts.files, counts.books]).toEqual([3, 1, 1, 1, 0])
    expect(activeFilterCount({ ...defaultFilter, favorites: true, status: 'done' })).toBe(2)
  })

  it('sorts by recent, title and last opened', () => {
    expect(sortResources([article, video], 'title').map(r => r.title)).toEqual(['B-tree internals', 'Raft explained'])
    expect(sortResources([article, video, pdf], 'opened')[0]).toBe(video)
    expect(sortResources([article, video], 'recent')[0]).toBe(video)
  })

  it('ranks picker results, skips archived and excluded resources', () => {
    expect(pickerResults(all, '').map(r => r.id)).toEqual([video.id, pdf.id, article.id])
    expect(pickerResults(all, 'raft')).toEqual([video])
    expect(pickerResults(all, '', [video.id]).map(r => r.id)).toEqual([pdf.id, article.id])
    expect(pickerResults(all, 'archived')).toEqual([])
    expect(pickerResults(all, '', [], 1)).toHaveLength(1)
  })

  it('merges confirmed resources without regressing revisions', () => {
    const library: Library = { resources: [article], projects: [], tags: [], inboxConversions: [] }
    expect(mergeResource(undefined, article)).toBeUndefined()
    expect(mergeResource(library, video)!.resources[0]).toBe(video)
    const newer = { ...article, revision: 5, title: 'New' }
    const merged = mergeResource({ ...library, resources: [newer] }, { ...article, revision: 4 })
    expect(merged!.resources[0].title).toBe('New')
    const opened = { ...newer, lastOpenedAt: 99 }
    expect(mergeResource({ ...library, resources: [newer] }, opened)!.resources[0].lastOpenedAt, 'same revision wins').toBe(99)
  })

  it('checks URLs, tags, subtitles and messages', () => {
    expect(looksLikeUrl(' https://example.com/a?b=1#c ')).toBe(true)
    for (const bad of ['example.com', 'ftp://x.y', 'https://', 'https://a b', 'https://user@x.y', 'javascript:alert(1)']) {
      expect(looksLikeUrl(bad), bad).toBe(false)
    }
    expect(parseTags(' Databases , databases, Deep   work ,, ')).toEqual(['Databases', 'Deep work'])
    expect(subtitle(link)).toBe('www.youtube.com')
    expect(subtitle(file)).toBe('consensus.pdf · 471 KB')
    expect(resourceMessage({ code: 'conflict', field: 'url', retryable: false })).toMatch(/already uses this URL/)
    expect(resourceMessage({ code: 'conflict', retryable: false })).toMatch(/changed elsewhere/)
    expect(resourceMessage({ code: 'validation', field: 'itemId', retryable: false })).toMatch(/link or a file/)
    expect(resourceMessage({ code: 'unavailable', retryable: false })).toMatch(/local database/)
    expect(createdMessage({ resource: link, created: true, duplicate: false, linked: false })).toMatch(/^Added/)
    expect(createdMessage({ resource: link, created: false, duplicate: true, linked: false })).toMatch(/already in your Library/)
    expect(createdMessage({ resource: { ...link, archivedAt: 1 }, created: false, duplicate: true, linked: false })).toMatch(/Restore/)
  })

  it('offers Inbox conversion only for open link or file captures', () => {
    const item = { ...(captureFixtures.inboxItem as InboxItem), state: 'inbox', conversion: null } as InboxItem
    expect(canConvertToResource(item)).toBe(true)
    expect(canConvertToResource({ ...item, url: null })).toBe(false)
    expect(canConvertToResource({ ...item, url: null, attachment: captureFixtures.attachment })).toBe(true)
    expect(canConvertToResource({ ...item, state: 'archived' })).toBe(false)
    expect(canConvertToResource(captureFixtures.inboxItem as InboxItem)).toBe(false)
    const result = { itemId: item.id, operationId: link.id, resourceId: link.id, createdResource: false, convertedAt: 1, resource: link, created: true }
    expect(conversionMessage(result)).toMatch(/already in your Library/)
    expect(conversionMessage({ ...result, createdResource: true })).toMatch(/^Saved/)
  })
})

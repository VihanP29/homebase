import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/library.json'
import resourceFixtures from '../../contracts/fixtures/resources.json'
import {
  isAnnotation, isCollection, isEnrichment, isOverview, isRecentResource, isResourceDetails,
  type Collection, type Overview, type ResourceDetails,
} from '../features/library/contracts'
import {
  collectionHref, collectionIdFrom, collectionIdsFor, collectionResults, continueResources, formatMinutes,
  isCollectionParam, libraryMessage, mergeCollection, mergeDetails, moveItem, noteIdsFor, parseMinutes, parsePosition,
  resourceIdsForNote, topicIdsFor,
} from '../features/library/logic'
import { parseHash } from '../app/routes'
import type { Resource } from '../features/resources/contracts'

const collection = fixtures.collection as Collection
const archived = fixtures.archivedCollection as Collection
const details = fixtures.details as ResourceDetails
const overview: Overview = {
  details: [details, fixtures.fileDetails as ResourceDetails], collections: [collection, archived],
  topics: [fixtures.topic], topicLinks: [fixtures.topicLink], notes: [fixtures.note], noteLinks: [fixtures.noteLink],
  continueIds: [details.resourceId],
}

describe('library wire contract', () => {
  it('accepts the shared fixtures', () => {
    expect(isOverview(overview)).toBe(true)
    expect(isOverview(fixtures.overview)).toBe(true)
    expect(isCollection(collection)).toBe(true)
    expect(isResourceDetails(fixtures.fileDetails)).toBe(true)
    expect(isAnnotation(fixtures.annotation)).toBe(true)
    expect(isRecentResource(fixtures.recent)).toBe(true)
    expect(isEnrichment({ ...fixtures.enrichment, annotations: [fixtures.annotation], duplicateHints: [fixtures.hint] })).toBe(true)
  })

  it('rejects invalid shapes', () => {
    expect(isCollection({ ...collection, title: ' ' })).toBe(false)
    expect(isCollection({ ...collection, resourceIds: [details.resourceId, details.resourceId] })).toBe(false)
    expect(isCollection({ ...collection, extra: 1 })).toBe(false)
    expect(isResourceDetails({ ...details, estimatedMinutes: 0 })).toBe(false)
    expect(isResourceDetails({ ...details, estimatedMinutes: 1.5 })).toBe(false)
    expect(isResourceDetails({ ...details, resumeUpdatedAt: null })).toBe(false)
    expect(isAnnotation({ ...fixtures.annotation, body: '' })).toBe(false)
    expect(isEnrichment({ ...fixtures.enrichment, duplicateHints: [{ ...fixtures.hint, reason: 'same_vibe' }] })).toBe(false)
    expect(isEnrichment({ ...fixtures.enrichment, metadata: { ...fixtures.enrichment.metadata, source: 'network' } })).toBe(false)
    // Annotations must belong to the enriched resource.
    expect(isEnrichment({ ...fixtures.enrichment, annotations: [{ ...fixtures.annotation, resourceId: fixtures.hint.resourceId }] })).toBe(false)
    expect(isRecentResource({ ...fixtures.recent, contentType: 'gif' })).toBe(false)
    expect(isOverview({ ...overview, continueIds: ['nope'] })).toBe(false)
  })
})

describe('collection routes', () => {
  it('reads #library/collection/<id> and rejects malformed ids', () => {
    const hash = collectionHref(collection.id)
    expect(hash).toBe(`#library/collection/${collection.id}`)
    const { route, param } = parseHash(hash)
    expect(route).toBe('library')
    expect(collectionIdFrom(param)).toBe(collection.id)
    expect(collectionIdFrom(`collection/${collection.id.toUpperCase()}`)).toBeNull()
    expect(collectionIdFrom('collection/')).toBeNull()
    expect(collectionIdFrom(collection.id)).toBeNull()
    expect(collectionIdFrom(null)).toBeNull()
    expect(isCollectionParam('collection/x')).toBe(true)
    expect(isCollectionParam(collection.id)).toBe(false)
  })
})

describe('minutes and positions', () => {
  it('parses estimates in common forms', () => {
    expect(parseMinutes('')).toBeNull()
    expect(parseMinutes(' 45 ')).toBe(45)
    expect(parseMinutes('45 min')).toBe(45)
    expect(parseMinutes('1:30')).toBe(90)
    expect(parseMinutes('1h 30m')).toBe(90)
    expect(parseMinutes('2 h')).toBe(120)
    expect(parseMinutes('2 hours')).toBe(120)
    for (const bad of ['0', 'abc', '1:75', '-5', '100001', '1.5']) expect(parseMinutes(bad), bad).toBeUndefined()
  })

  it('formats minutes and validates positions', () => {
    expect(formatMinutes(21)).toBe('21 min')
    expect(formatMinutes(60)).toBe('1 h')
    expect(formatMinutes(95)).toBe('1 h 35 min')
    expect(parsePosition('  12:30 ')).toBe('12:30')
    expect(parsePosition('   ')).toBeNull()
    expect(parsePosition('x'.repeat(101))).toBeUndefined()
    expect(parsePosition('page\n4')).toBeUndefined()
  })
})

describe('ordering, lookups and merges', () => {
  it('moves items within bounds', () => {
    expect(moveItem(['a', 'b', 'c'], 0, 1)).toEqual(['b', 'a', 'c'])
    expect(moveItem(['a', 'b', 'c'], 2, -2)).toEqual(['c', 'a', 'b'])
    expect(moveItem(['a', 'b'], 0, -1)).toEqual(['a', 'b'])
    expect(moveItem(['a', 'b'], 5, 1)).toEqual(['a', 'b'])
  })

  it('searches active collections, title matches first', () => {
    const second = { ...collection, id: '7c2e4a6b-8d0f-4a1c-9e3b-5d7f9a1c3e09', title: 'Reading on databases', description: '', sortOrder: 0 }
    const all = [collection, second, archived]
    expect(collectionResults(all, '').map(c => c.id)).toEqual([second.id, collection.id])
    expect(collectionResults(all, 'database').map(c => c.id)).toEqual([collection.id, second.id])
    expect(collectionResults(all, 'replication').map(c => c.id)).toEqual([collection.id])
    expect(collectionResults(all, 'old')).toEqual([])
    expect(collectionResults(all, '', [collection.id]).map(c => c.id)).toEqual([second.id])
  })

  it('looks up links per resource and note', () => {
    expect(topicIdsFor(overview, details.resourceId)).toEqual([fixtures.topic.id])
    expect(noteIdsFor(overview, details.resourceId)).toEqual([fixtures.note.id])
    expect(resourceIdsForNote(overview, fixtures.note.id)).toEqual([details.resourceId])
    expect(collectionIdsFor(overview, fixtures.fileDetails.resourceId)).toEqual([collection.id])
    expect(topicIdsFor(undefined, details.resourceId)).toEqual([])
  })

  it('builds the Continue list from active resources in stored order', () => {
    const link = resourceFixtures.resource as Resource
    const file = resourceFixtures.fileResource as Resource
    const both = { ...overview, continueIds: [file.id, link.id] }
    expect(continueResources(both, [link, file]).map(r => r.id)).toEqual([file.id, link.id])
    expect(continueResources(both, [link, { ...file, archivedAt: 1 }]).map(r => r.id)).toEqual([link.id])
    expect(continueResources(undefined, [link])).toEqual([])
  })

  it('never replaces newer cached rows with older replies', () => {
    const newer = { ...collection, revision: 5, title: 'Newer' }
    const cached = { ...overview, collections: [newer] }
    expect(mergeCollection(cached, collection)).toBe(cached)
    const added = mergeCollection(overview, { ...collection, id: '7c2e4a6b-8d0f-4a1c-9e3b-5d7f9a1c3e08' })
    expect(added?.collections).toHaveLength(3)
    expect(mergeDetails({ ...overview, details: [{ ...details, revision: 9 }] }, details)?.details[0].revision).toBe(9)
    expect(mergeDetails(overview, { ...details, revision: 4, estimatedMinutes: 30 })?.details[0].estimatedMinutes).toBe(30)
    expect(mergeCollection(undefined, collection)).toBeUndefined()
  })

  it('explains errors by field', () => {
    expect(libraryMessage({ code: 'conflict', retryable: false })).toContain('changed elsewhere')
    expect(libraryMessage({ code: 'validation', field: 'estimatedMinutes', retryable: false })).toContain('1:30')
    expect(libraryMessage({ code: 'validation', field: 'topicId', retryable: false })).toContain('topic')
    expect(libraryMessage({ code: 'validation', field: 'title', retryable: false })).toContain('200')
  })
})

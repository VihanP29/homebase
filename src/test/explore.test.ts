import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/explore.json'
import {
  categories, isConversionResult, isExploreInboxConversion, isExploreItem, isExploreOverview, type ExploreItem,
} from '../features/explore/contracts'
import { suggestCategory } from '../features/explore/InboxConversion'
import {
  activeFilterCount, defaultFilter, durationLabel, exploreMessage, filterItems, groupCounts, groupOf, groups,
  mergeItem, parseTags, savedAgo, savedPlaces, subtitle,
} from '../features/explore/logic'
import { decodeSavedPlaces } from '../features/explore/widgets'

// Synthetic data only.
const video = fixtures.item as ExploreItem
const cafe = fixtures.place as ExploreItem
const item = (patch: Partial<ExploreItem>): ExploreItem => ({ ...video, ...patch })
const id = (n: number) => `7e1a2b3c-4d5e-4f60-8a1b-2c3d4e5f6b${String(n).padStart(2, '0')}`

describe('explore contracts', () => {
  it('accepts the shared fixtures and rejects invalid shapes', () => {
    expect(isExploreItem(video)).toBe(true)
    expect(isExploreItem(cafe)).toBe(true)
    for (const patch of fixtures.invalidItems) {
      expect(isExploreItem({ ...video, ...patch }), JSON.stringify(patch)).toBe(false)
    }
    const { revision: _revision, ...missing } = video
    expect(isExploreItem(missing)).toBe(false)
    expect(isExploreOverview({ items: [video, cafe], tags: video.tags, inboxConversions: [] })).toBe(true)
    expect(isExploreOverview({ items: [video], tags: [] })).toBe(false)
  })

  it('checks conversion results against their item', () => {
    const conversion = cafe.conversions[0]
    expect(isConversionResult({ item: cafe, conversion, created: true })).toBe(true)
    expect(isConversionResult({ item: video, conversion, created: true })).toBe(false)
    const inbox = { itemId: id(1), operationId: id(2), exploreItemId: cafe.id, convertedAt: 1, exploreItem: cafe, created: true }
    expect(isExploreInboxConversion(inbox)).toBe(true)
    expect(isExploreInboxConversion({ ...inbox, exploreItemId: video.id })).toBe(false)
  })

  it('covers every category in exactly one tab group', () => {
    expect(categories).toHaveLength(15)
    for (const category of categories) {
      expect(groups.filter(group => group.categories.includes(category))).toHaveLength(1)
    }
    expect(groupOf('restaurant')).toBe('eat')
    expect(groupOf('travel')).toBe('visit')
    expect(groupOf('startup_idea')).toBe('ideas')
  })
})

describe('explore filters', () => {
  const items = [
    item({ id: id(1), title: 'Short video', category: 'video', estimatedMinutes: 20, costLevel: 0, bookmarkedAt: null, createdAt: 3 }),
    item({ id: id(2), title: 'Fancy dinner', category: 'restaurant', estimatedMinutes: 120, costLevel: 3, setting: 'indoor',
      medium: 'physical', interestLevel: 2, bookmarkedAt: null, createdAt: 2, tags: [], description: '' }),
    item({ id: id(3), title: 'Hike', category: 'place', estimatedMinutes: null, costLevel: null, setting: 'outdoor',
      medium: 'physical', interestLevel: 5, bookmarkedAt: 10, createdAt: 1, location: 'Ridge trail', tags: [], description: '' }),
    item({ id: id(4), title: 'Old trip', category: 'travel', archivedAt: 5, bookmarkedAt: null }),
    item({ id: id(5), title: 'Seen film', category: 'movie_tv', state: 'experienced', experiencedAt: 4, bookmarkedAt: null }),
  ]
  const titles = (filter: Partial<typeof defaultFilter>) => filterItems(items, { ...defaultFilter, ...filter }).map(i => i.title)

  it('shows saved items, bookmarked first, then newest', () => {
    expect(titles({})).toEqual(['Hike', 'Short video', 'Fancy dinner'])
    expect(titles({ show: 'archived' })).toEqual(['Old trip'])
    expect(titles({ show: 'experienced' })).toEqual(['Seen film'])
    expect(titles({ show: 'bookmarked' })).toEqual(['Hike'])
  })

  it('filters by group, category, duration, cost, context, interest, tag and text', () => {
    expect(titles({ group: 'watch' })).toEqual(['Short video'])
    expect(titles({ group: 'visit', category: 'travel' })).toEqual([])
    expect(titles({ duration: 'short' })).toEqual(['Short video'])
    expect(titles({ duration: 'medium' })).toEqual(['Fancy dinner'])
    // Unknown cost or context never hides an item.
    expect(titles({ maxCost: 1 })).toEqual(['Hike', 'Short video'])
    expect(titles({ setting: 'outdoor' })).toEqual(['Hike'])
    expect(titles({ medium: 'digital' })).toEqual(['Short video'])
    expect(titles({ minInterest: 4 })).toEqual(['Hike', 'Short video'])
    expect(titles({ tag: video.tags[0].id })).toEqual(['Short video'])
    expect(titles({ query: 'ridge' })).toEqual(['Hike'])
    expect(titles({ query: 'storage engines' })).toEqual(['Short video'])
    expect(activeFilterCount({ ...defaultFilter, maxCost: 0, tag: 'x' })).toBe(2)
  })

  it('counts per group with the other filters applied', () => {
    const counts = groupCounts(items, defaultFilter)
    expect(counts).toMatchObject({ all: 3, watch: 1, eat: 1, visit: 1, read: 0 })
    expect(groupCounts(items, { ...defaultFilter, show: 'archived' }).visit).toBe(1)
  })

  it('selects saved places for the widget', () => {
    expect(savedPlaces(items, false).map(i => i.title)).toEqual(['Hike', 'Fancy dinner'])
    expect(savedPlaces(items, true).map(i => i.title)).toEqual(['Hike'])
  })
})

describe('explore labels and helpers', () => {
  it('formats durations and saved age gently', () => {
    expect(durationLabel(22)).toBe('22 min')
    expect(durationLabel(90)).toBe('1 h 30 min')
    expect(durationLabel(120)).toBe('2 h')
    expect(durationLabel(4320)).toBe('3 days')
    const day = 86_400_000
    expect(savedAgo(10 * day, 10 * day)).toBe('Saved today')
    expect(savedAgo(8 * day, 10 * day)).toBe('Saved 2 days ago')
    expect(subtitle(cafe, 0)).toBe('A cozy cafe to try')
    expect(subtitle({ ...cafe, description: '', location: 'Riverside', createdAt: 0 }, 0)).toBe('Riverside · Saved today')
  })

  it('never uses deadline or failure wording', () => {
    const copy = [
      exploreMessage({ code: 'conflict', retryable: false }),
      exploreMessage({ code: 'validation', field: 'estimatedMinutes', retryable: false }),
      savedAgo(0, 400 * 86_400_000),
    ].join(' ').toLowerCase()
    for (const word of ['overdue', 'late', 'missed', 'failed', 'deadline', 'due']) expect(copy).not.toMatch(new RegExp(`\\b${word}\\b`))
  })

  it('merges items by revision and parses tags', () => {
    const overview = { items: [video], tags: [], inboxConversions: [] }
    expect(mergeItem(overview, { ...video, revision: 0, title: 'Old' })!.items[0].title).toBe(video.title)
    expect(mergeItem(overview, { ...video, revision: 2, title: 'New' })!.items[0].title).toBe('New')
    expect(mergeItem(overview, cafe)!.items).toHaveLength(2)
    expect(parseTags(' a, b ,a,, ')).toEqual(['a', 'b'])
  })

  it('suggests a category from a capture and decodes widget config', () => {
    expect(suggestCategory({ url: 'https://www.youtube.com/watch?v=1', attachment: null })).toBe('video')
    expect(suggestCategory({ url: 'https://blog.example/post', attachment: null })).toBe('article')
    expect(suggestCategory({ url: null, attachment: null })).toBe('try')
    expect(decodeSavedPlaces(1, { title: 'Places', limit: 6, bookmarkedOnly: true })).toEqual({ title: 'Places', limit: 6, bookmarkedOnly: true })
    expect(decodeSavedPlaces(2, { title: 'Places', limit: 6, bookmarkedOnly: true })).toBeUndefined()
    expect(decodeSavedPlaces(1, { title: 'Places', limit: 0, bookmarkedOnly: true })).toBeUndefined()
    expect(decodeSavedPlaces(1, { title: 'Places', limit: 6 })).toBeUndefined()
  })
})

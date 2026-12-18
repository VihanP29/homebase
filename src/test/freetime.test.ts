import { describe, expect, it } from 'vitest'
import {
  isEntityRef, isHiddenItems, isRecommendationSettings, isRediscovery, isResetResult, isSuggestion, isSuggestionSet,
} from '../features/freetime/contracts'
import { draftChanged, draftOf, toggleCategory, validCooldown } from '../features/freetime/RecommendationSettings'
import {
  activeFilters, ago, canArchive, cleanContext, entityRoute, feedbackStatus, filterByTab, metaLine, minutesLabel, newSession,
  nothingFitsMessage, seenLabel, skip, undoable,
} from '../features/freetime/rules'
import { rediscoveryWidget } from '../features/freetime/widgets'

import { DAY, id, NOW, set, settings, suggestion } from './freetime-fixtures'

describe('recommendation guards', () => {
  it('accept the Rust shapes', () => {
    expect(isSuggestion(suggestion())).toBe(true)
    expect(isSuggestionSet(set())).toBe(true)
    expect(isSuggestionSet(set({ primary: null, others: [], nothingFits: { longerWindow: 'long', relaxFilters: true, allSeen: false } }))).toBe(true)
    expect(isRediscovery({ enabled: true, frequency: 'often', items: [suggestion()], total: 4 })).toBe(true)
    expect(isRecommendationSettings(settings)).toBe(true)
    expect(isResetResult({ removed: 2, settings })).toBe(true)
    expect(isHiddenItems([{ entity: { entityType: 'project', entityId: id(4) }, title: null, kind: 'hidden', at: NOW }])).toBe(true)
  })

  it('reject malformed values', () => {
    expect(isEntityRef({ entityType: 'task', entityId: id(1) })).toBe(false)
    expect(isEntityRef({ entityType: 'resource', entityId: 'nope' })).toBe(false)
    expect(isSuggestion(suggestion({ costLevel: 4 }))).toBe(false)
    expect(isSuggestion(suggestion({ reasons: [{ code: 'duration', text: '' }] }))).toBe(false)
    expect(isSuggestion({ ...suggestion(), category: 'chores' })).toBe(false)
    // A primary and a "nothing fits" hint are exclusive.
    expect(isSuggestionSet(set({ nothingFits: { longerWindow: null, relaxFilters: false, allSeen: true } }))).toBe(false)
    expect(isRecommendationSettings({ ...settings, cooldownDays: 0 })).toBe(false)
    expect(isRecommendationSettings({ ...settings, frequency: 'always' })).toBe(false)
    expect(isRediscovery({ enabled: true, frequency: 'often', items: [], total: -1 })).toBe(false)
  })
})

describe('free-time rules', () => {
  it('cleans the context for requests', () => {
    expect(cleanContext({ window: 'short', setting: 'either', medium: 'either', budget: 'any', location: '  ' })).toEqual({ window: 'short' })
    expect(cleanContext({ window: 'hour', energy: 'low', activity: 'go_out', setting: 'outdoor', location: ' Park ' }))
      .toEqual({ window: 'hour', energy: 'low', activity: 'go_out', setting: 'outdoor', location: 'Park' })
    expect(cleanContext({ window: 'quick', location: 'x'.repeat(200) }).location).toHaveLength(120)
    expect(activeFilters({ window: 'short', energy: 'low', budget: 'free', medium: 'physical' })).toBe(2)
  })

  it('never repeats a skipped item within a session', () => {
    const session = newSession(42)
    const once = skip(session, { entityType: 'resource', entityId: id(1) })
    const twice = skip(once, { entityType: 'resource', entityId: id(1) })
    expect(twice).toBe(once)
    expect(twice.skipped).toHaveLength(1)
    expect(skip(once, { entityType: 'explore_item', entityId: id(1) }).skipped).toHaveLength(2)
    expect(newSession(1).seed).toBe(1)
    expect(Number.isInteger(newSession().seed)).toBe(true)
  })

  it('explains an empty result gently', () => {
    const empty = nothingFitsMessage(null, false, 'short')
    expect(empty.title).toBe('Nothing saved yet')
    expect(nothingFitsMessage({ longerWindow: null, relaxFilters: false, allSeen: true }, true, 'short').title).toContain('every idea')
    const hint = nothingFitsMessage({ longerWindow: 'long', relaxFilters: true, allSeen: false }, true, 'quick')
    expect(hint.title).toBe('Nothing quite fits 5–15 min')
    expect(hint.detail).toBe('Try a longer time, like 1–2 hours or fewer filters. Or simply enjoy the time as it is.')
    for (const message of [empty, hint]) {
      expect(`${message.title} ${message.detail}`).not.toMatch(/fail|wasted|overdue|missed|behind/i)
    }
  })

  it('formats labels', () => {
    expect(ago(NOW - 42 * DAY, NOW)).toBe('6 weeks ago')
    expect(ago(NOW, NOW)).toBe('today')
    expect(ago(NOW - 95 * DAY, NOW)).toBe('3 months ago')
    expect(minutesLabel(24)).toBe('24 min')
    expect(minutesLabel(120)).toBe('2 hours')
    expect(minutesLabel(90)).toBe('1 h 30 min')
    expect(minutesLabel(null)).toBeNull()
    expect(metaLine(suggestion())).toBe('Video · 24 min')
    expect(metaLine(suggestion({ minutes: null, location: 'Brooklyn', categoryLabel: 'Place' }))).toBe('Place · Brooklyn')
    expect(seenLabel(suggestion(), NOW)).toBe('Saved 6 weeks ago')
    expect(seenLabel(suggestion({ entity: { entityType: 'learning_topic', entityId: id(1) }, lastSeenAt: NOW - 35 * DAY }), NOW))
      .toBe('Last studied 5 weeks ago')
  })

  it('routes, archive availability and feedback copy', () => {
    expect(entityRoute({ entityType: 'resource', entityId: id(1) })).toEqual(['library', id(1)])
    expect(entityRoute({ entityType: 'explore_item', entityId: id(1) })).toEqual(['explore', id(1)])
    expect(entityRoute({ entityType: 'learning_topic', entityId: id(1) })).toEqual(['learning', id(1)])
    expect(entityRoute({ entityType: 'project', entityId: id(1) })).toEqual(['projects', id(1)])
    expect(canArchive({ entityType: 'resource', entityId: id(1) })).toBe(true)
    expect(canArchive({ entityType: 'explore_item', entityId: id(1) })).toBe(false)
    expect(feedbackStatus('snoozed', 'Hike', 30)).toBe('“Hike” is snoozed for a month.')
    expect(feedbackStatus('shown', 'Hike')).toBe('')
    expect(undoable('hidden') && undoable('snoozed') && !undoable('started') && !undoable('shown')).toBe(true)
    const items = set().others
    expect(filterByTab(items, 'read').map(item => item.title)).toEqual(['Modern concurrency patterns'])
    expect(filterByTab(items, 'all')).toHaveLength(2)
  })
})

describe('recommendation settings draft', () => {
  it('detects changes, validates cooldown and toggles categories', () => {
    expect(draftChanged(settings, draftOf(settings))).toBe(false)
    expect(draftChanged(settings, { ...draftOf(settings), frequency: 'often' })).toBe(true)
    expect(draftChanged({ ...settings, excludedCategories: ['book', 'video'] }, { ...draftOf(settings), excludedCategories: ['video', 'book'] })).toBe(false)
    expect([0, 1, 365, 366, 2.5, NaN].map(validCooldown)).toEqual([false, true, true, false, false, false])
    expect(toggleCategory(['video'], 'book', true)).toEqual(['book', 'video'])
    expect(toggleCategory(['book', 'video'], 'book', false)).toEqual(['video'])
    expect(toggleCategory(['book'], 'book', true)).toEqual(['book'])
  })
})

describe('rediscovery widget config', () => {
  it('decodes version 1 with at most six items', () => {
    expect(rediscoveryWidget.decode(1, rediscoveryWidget.defaultConfig())).toEqual({ title: 'Rediscover', limit: 3 })
    expect(rediscoveryWidget.decode(1, { title: 'Later', limit: 7 })).toBeUndefined()
    expect(rediscoveryWidget.decode(2, { title: 'Later', limit: 3 })).toBeUndefined()
    expect(rediscoveryWidget.decode(1, { title: 'Later', limit: 3, extra: true })).toBeUndefined()
  })
})

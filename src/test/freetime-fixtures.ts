import type { RecommendationSettings, Suggestion, SuggestionSet } from '../features/freetime/contracts'

// Synthetic data only.
export const id = (n: number) => `7a1c2a40-0000-4000-8000-${String(n).padStart(12, '0')}`
export const DAY = 86_400_000
export const NOW = 1_800_000_000_000

export const suggestion = (overrides: Partial<Suggestion> = {}): Suggestion => ({
  entity: { entityType: 'explore_item', entityId: id(1) },
  title: 'How databases store data', description: 'Pages, indexes and storage engines.',
  category: 'video', categoryLabel: 'Video', activity: 'watch', group: 'watch', minutes: 24, location: null, url: null,
  costLevel: null, savedAt: NOW - 42 * DAY, lastSeenAt: null, score: 80,
  reasons: [
    { code: 'duration', text: 'fits a 30-minute break' },
    { code: 'interest', text: 'you rated it 4/5' },
    { code: 'recency', text: 'saved 6 weeks ago, not seen since' },
  ],
  why: 'fits a 30-minute break · you rated it 4/5 · saved 6 weeks ago, not seen since', revision: 0,
  ...overrides,
})

export const set = (overrides: Partial<SuggestionSet> = {}): SuggestionSet => ({
  enabled: true, hasCandidates: true, primary: suggestion(), remaining: 3, nothingFits: null,
  others: [
    suggestion({ entity: { entityType: 'resource', entityId: id(2) }, title: 'Modern concurrency patterns', category: 'article', categoryLabel: 'Article', activity: 'read', group: 'read', minutes: 12 }),
    suggestion({ entity: { entityType: 'learning_topic', entityId: id(3) }, title: 'Resume vector databases', category: 'learning', categoryLabel: 'Learning topic', activity: 'learn', group: 'learning', minutes: null }),
  ],
  ...overrides,
})

export const settings: RecommendationSettings = {
  enabled: true, frequency: 'sometimes', cooldownDays: 7, excludedCategories: [], historyResetAt: null, dismissedCount: 0, revision: 2,
}


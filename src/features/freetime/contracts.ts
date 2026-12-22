/** Recommendations contract (owner: Agent M, mirrors `src-tauri/src/recommend/`). */
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'

export const entityTypes = ['explore_item', 'resource', 'learning_topic', 'project', 'journal_entry'] as const
export type EntityType = typeof entityTypes[number]
export type EntityRef = { entityType: EntityType; entityId: string }

export const categories = [
  'movie_tv', 'book', 'podcast', 'video', 'article', 'restaurant', 'place', 'travel', 'hobby',
  'recipe', 'interest', 'startup_idea', 'question', 'inspiration', 'try', 'learning', 'project', 'journal',
] as const
export type Category = typeof categories[number]

export const activities = ['watch', 'read', 'listen', 'learn', 'go_out', 'make', 'reflect'] as const
export type Activity = typeof activities[number]
export const groups = ['watch', 'read', 'ideas', 'places', 'learning'] as const
export type Group = typeof groups[number]

export const timeWindows = ['quick', 'short', 'hour', 'long', 'afternoon'] as const
export type TimeWindow = typeof timeWindows[number]
export const energies = ['low', 'medium', 'high'] as const
export type Energy = typeof energies[number]
export type Setting = 'indoor' | 'outdoor' | 'either'
export type Medium = 'digital' | 'physical' | 'either'
export const budgets = ['free', 'low', 'medium', 'any'] as const
export type Budget = typeof budgets[number]

export type FreeTimeContext = {
  window: TimeWindow
  energy?: Energy
  activity?: Activity
  setting?: Setting
  medium?: Medium
  budget?: Budget
  location?: string
}
export type SuggestMode = 'best' | 'surprise'
export type SuggestQuery = { context: FreeTimeContext; seed: number; skipped: EntityRef[]; mode: SuggestMode }

export const reasonCodes = [
  'duration', 'interest', 'recency', 'state', 'saved_for_later', 'energy', 'setting', 'medium', 'budget',
  'location', 'source', 'related', 'random',
] as const
export type Reason = { code: typeof reasonCodes[number]; text: string }

export type Suggestion = {
  entity: EntityRef
  title: string
  description: string
  category: Category
  categoryLabel: string
  activity: Activity
  group: Group
  minutes: number | null
  location: string | null
  url: string | null
  costLevel: number | null
  savedAt: number
  lastSeenAt: number | null
  score: number
  reasons: Reason[]
  /** "fits a 30-minute break · you rated it 4/5 · saved 3 months ago, not seen since" */
  why: string
  revision: number
}

export type NothingFits = { longerWindow: TimeWindow | null; relaxFilters: boolean; allSeen: boolean }
export type SuggestionSet = {
  enabled: boolean
  hasCandidates: boolean
  primary: Suggestion | null
  others: Suggestion[]
  remaining: number
  nothingFits: NothingFits | null
}

export const frequencies = ['rarely', 'sometimes', 'often'] as const
export type Frequency = typeof frequencies[number]
export type Rediscovery = { enabled: boolean; frequency: Frequency; items: Suggestion[]; total: number }

export type RecommendationSettings = {
  enabled: boolean
  frequency: Frequency
  cooldownDays: number
  excludedCategories: Category[]
  historyResetAt: number | null
  dismissedCount: number
  revision: number
}
export type SettingsUpdate = Omit<RecommendationSettings, 'historyResetAt' | 'dismissedCount' | 'revision'> & { expectedRevision: number }

export const feedbackKinds = ['shown', 'started', 'saved_for_later', 'experienced', 'hidden', 'snoozed', 'no_longer_relevant'] as const
export type FeedbackKind = typeof feedbackKinds[number]
export type Surface = 'free_time' | 'rediscovery' | 'weekly_review'
export type FeedbackInput = { id: string; entity: EntityRef; kind: FeedbackKind; surface: Surface; snoozeDays?: number }
export type FeedbackResult = { changed: boolean }
export type HistoryReset = { clearDismissals: boolean }
export type ResetResult = { removed: number; settings: RecommendationSettings }
export type HiddenItem = { entity: EntityRef; title: string | null; kind: FeedbackKind; at: number }

// ---- Validators ----

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const int = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const nonNegative = (value: unknown): value is number => int(value) && value >= 0
const text = (value: unknown): value is string => typeof value === 'string'
const bool = (value: unknown): value is boolean => typeof value === 'boolean'
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export const isEntityRef = (value: unknown): value is EntityRef =>
  object(value) && oneOf(entityTypes)(value.entityType) && isId(value.entityId)

const isReason = (value: unknown): value is Reason =>
  object(value) && oneOf(reasonCodes)(value.code) && text(value.text) && value.text.length > 0

export function isSuggestion(value: unknown): value is Suggestion {
  return object(value) && isEntityRef(value.entity) && text(value.title) && text(value.description)
    && oneOf(categories)(value.category) && text(value.categoryLabel) && oneOf(activities)(value.activity)
    && oneOf(groups)(value.group) && nullable(nonNegative)(value.minutes) && nullable(text)(value.location)
    && nullable(text)(value.url) && nullable((cost: unknown): cost is number => int(cost) && cost >= 0 && cost <= 3)(value.costLevel)
    && isInstant(value.savedAt) && nullable(isInstant)(value.lastSeenAt) && int(value.score)
    && arrayOf(isReason)(value.reasons) && text(value.why) && isRevision(value.revision)
}
export const isSuggestions = arrayOf(isSuggestion)

const isNothingFits = (value: unknown): value is NothingFits =>
  object(value) && nullable(oneOf(timeWindows))(value.longerWindow) && bool(value.relaxFilters) && bool(value.allSeen)

export function isSuggestionSet(value: unknown): value is SuggestionSet {
  return object(value) && bool(value.enabled) && bool(value.hasCandidates) && nullable(isSuggestion)(value.primary)
    && arrayOf(isSuggestion)(value.others) && nonNegative(value.remaining) && nullable(isNothingFits)(value.nothingFits)
    // A primary and a hint are exclusive.
    && (value.primary === null || value.nothingFits === null)
}

export const isRediscovery = (value: unknown): value is Rediscovery =>
  object(value) && bool(value.enabled) && oneOf(frequencies)(value.frequency) && arrayOf(isSuggestion)(value.items)
    && nonNegative(value.total)

export function isRecommendationSettings(value: unknown): value is RecommendationSettings {
  return object(value) && bool(value.enabled) && oneOf(frequencies)(value.frequency) && int(value.cooldownDays)
    && value.cooldownDays >= 1 && value.cooldownDays <= 365 && arrayOf(oneOf(categories))(value.excludedCategories)
    && nullable(isInstant)(value.historyResetAt) && nonNegative(value.dismissedCount) && isRevision(value.revision)
}

export const isFeedbackResult = (value: unknown): value is FeedbackResult => object(value) && bool(value.changed)

export const isResetResult = (value: unknown): value is ResetResult =>
  object(value) && nonNegative(value.removed) && isRecommendationSettings(value.settings)

const isHiddenItem = (value: unknown): value is HiddenItem =>
  object(value) && isEntityRef(value.entity) && nullable(text)(value.title) && oneOf(feedbackKinds)(value.kind)
    && isInstant(value.at)
export const isHiddenItems = arrayOf(isHiddenItem)

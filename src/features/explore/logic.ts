// Owner: Agent L (M4). Pure Explore logic: category groups (the mock's
// All / Watch / Read / Eat / Visit / Try / Ideas tabs), labels, filters and
// the saved-places selection. Explore has no deadlines, so nothing here
// computes overdue or failure states.
import { errorMessage } from '../../components/ui'
import type { ExploreError } from './client'
import type { Category, CostLevel, Energy, ExploreItem, ExploreOverview, Medium, Setting } from './contracts'

export const categoryLabels: Record<Category, string> = {
  movie_tv: 'Movie or show', book: 'Book', podcast: 'Podcast', video: 'Video', article: 'Article',
  restaurant: 'Restaurant', place: 'Place', travel: 'Travel', hobby: 'Hobby', recipe: 'Recipe',
  interest: 'Interest', startup_idea: 'Startup idea', question: 'Question', inspiration: 'Inspiration',
  try: 'Thing to try',
}

export const categoryGlyphs: Record<Category, string> = {
  movie_tv: '▶', book: '❏', podcast: '◉', video: '▶', article: '☰', restaurant: '◍', place: '⌖',
  travel: '✈', hobby: '✿', recipe: '◒', interest: '✦', startup_idea: '◇', question: '?',
  inspiration: '☼', try: '✧',
}

export type GroupId = 'all' | 'watch' | 'read' | 'eat' | 'visit' | 'try' | 'ideas'
export const groups: readonly { id: GroupId; label: string; categories: readonly Category[] }[] = [
  { id: 'all', label: 'All', categories: [] },
  { id: 'watch', label: 'Watch', categories: ['movie_tv', 'video', 'podcast'] },
  { id: 'read', label: 'Read', categories: ['book', 'article'] },
  { id: 'eat', label: 'Eat', categories: ['restaurant', 'recipe'] },
  { id: 'visit', label: 'Visit', categories: ['place', 'travel'] },
  { id: 'try', label: 'Try', categories: ['try', 'hobby', 'interest'] },
  { id: 'ideas', label: 'Ideas', categories: ['startup_idea', 'question', 'inspiration'] },
]

/** The short chip on a card, as in the mock ("Eat", "Visit", "Read"…). */
export function groupOf(category: Category): GroupId {
  return groups.find(group => group.categories.includes(category))?.id ?? 'all'
}
export const groupLabel = (category: Category) => groups.find(group => group.id === groupOf(category))!.label

export const costLabels: Record<CostLevel, string> = { 0: 'Free', 1: '$', 2: '$$', 3: '$$$' }
export const costNames: Record<CostLevel, string> = { 0: 'Free', 1: 'Low cost', 2: 'Medium cost', 3: 'High cost' }
export const settingLabels: Record<Setting, string> = { indoor: 'Indoor', outdoor: 'Outdoor', either: 'Indoor or outdoor' }
export const mediumLabels: Record<Medium, string> = { digital: 'Digital', physical: 'Physical', either: 'Digital or physical' }
export const energyLabels: Record<Energy, string> = { low: 'Low energy', medium: 'Medium energy', high: 'High energy' }

/** "22 min", "1 h 30 min", "3 days". */
export function durationLabel(minutes: number): string {
  if (minutes < 60) return `${minutes} min`
  if (minutes < 24 * 60) {
    const hours = Math.floor(minutes / 60)
    const rest = minutes % 60
    return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`
  }
  const days = Math.round(minutes / (24 * 60))
  return `${days} day${days === 1 ? '' : 's'}`
}

export type DurationBucket = 'any' | 'short' | 'medium' | 'long' | 'day'
export const durationBuckets: readonly { id: DurationBucket; label: string; min: number; max: number }[] = [
  { id: 'any', label: 'Any length', min: 0, max: Infinity },
  { id: 'short', label: 'Under 30 min', min: 0, max: 29 },
  { id: 'medium', label: '30 min to 2 h', min: 30, max: 120 },
  { id: 'long', label: '2 h to a day', min: 121, max: 24 * 60 },
  { id: 'day', label: 'More than a day', min: 24 * 60 + 1, max: Infinity },
]

export type ShowFilter = 'saved' | 'bookmarked' | 'experienced' | 'archived'
export const showLabels: Record<ShowFilter, string> = {
  saved: 'Saved', bookmarked: 'Bookmarked', experienced: 'Experienced', archived: 'Archived',
}

export type ExploreFilter = {
  group: GroupId; show: ShowFilter; query: string
  /** A single category inside the group (null: every category). */
  category: Category | null
  duration: DurationBucket
  /** Highest cost level shown (null: any). */
  maxCost: CostLevel | null
  setting: Setting | null; medium: Medium | null
  /** Lowest interest level shown (null: any). */
  minInterest: number | null
  tag: string | null
}

export const defaultFilter: ExploreFilter = {
  group: 'all', show: 'saved', query: '', category: null, duration: 'any', maxCost: null,
  setting: null, medium: null, minInterest: null, tag: null,
}

export function activeFilterCount(filter: ExploreFilter): number {
  return [filter.category !== null, filter.duration !== 'any', filter.maxCost !== null, filter.setting !== null,
    filter.medium !== null, filter.minInterest !== null, filter.tag !== null].filter(Boolean).length
}

/** `either` matches both sides; unknown context never hides an item. */
const fits = <T extends string>(wanted: T | null, value: T | null) =>
  wanted === null || value === null || value === wanted || value === 'either' || wanted === 'either'

function inShow(item: ExploreItem, show: ShowFilter): boolean {
  if (show === 'archived') return item.archivedAt !== null
  if (item.archivedAt !== null) return false
  if (show === 'bookmarked') return item.bookmarkedAt !== null
  if (show === 'experienced') return item.state === 'experienced'
  return item.state === 'saved'
}

function matchesQuery(item: ExploreItem, query: string): boolean {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length === 0) return true
  const haystack = [item.title, item.description, item.location ?? '', item.host ?? '', categoryLabels[item.category],
    ...item.tags.map(tag => tag.name)].join(' ').toLowerCase()
  return words.every(word => haystack.includes(word))
}

/** Everything but the group and show tab (counts use this). */
function matchesFilters(item: ExploreItem, filter: ExploreFilter): boolean {
  if (filter.category !== null && item.category !== filter.category) return false
  if (filter.duration !== 'any') {
    const bucket = durationBuckets.find(entry => entry.id === filter.duration)!
    if (item.estimatedMinutes === null || item.estimatedMinutes < bucket.min || item.estimatedMinutes > bucket.max) return false
  }
  if (filter.maxCost !== null && item.costLevel !== null && item.costLevel > filter.maxCost) return false
  if (!fits(filter.setting, item.setting) || !fits(filter.medium, item.medium)) return false
  if (filter.minInterest !== null && (item.interestLevel ?? 0) < filter.minInterest) return false
  if (filter.tag !== null && !item.tags.some(tag => tag.id === filter.tag)) return false
  return matchesQuery(item, filter.query)
}

const inGroup = (item: ExploreItem, group: GroupId) =>
  group === 'all' || groups.find(entry => entry.id === group)!.categories.includes(item.category)

/** Bookmarked first, then most recently saved (the Rust order, kept stable). */
export function filterItems(items: readonly ExploreItem[], filter: ExploreFilter): ExploreItem[] {
  return items
    .filter(item => inShow(item, filter.show) && inGroup(item, filter.group) && matchesFilters(item, filter))
    .sort((a, b) => (b.bookmarkedAt ?? -1) - (a.bookmarkedAt ?? -1) || b.createdAt - a.createdAt || a.id.localeCompare(b.id))
}

export function groupCounts(items: readonly ExploreItem[], filter: ExploreFilter): Record<GroupId, number> {
  const counts = Object.fromEntries(groups.map(group => [group.id, 0])) as Record<GroupId, number>
  for (const item of items) {
    if (!inShow(item, filter.show) || !matchesFilters(item, filter)) continue
    counts.all += 1
    const group = groupOf(item.category)
    if (group !== 'all') counts[group] += 1
  }
  return counts
}

/** Places, restaurants and travel for the Home `saved-places` widget. */
export const placeCategories: readonly Category[] = ['place', 'restaurant', 'travel']
export function savedPlaces(items: readonly ExploreItem[], bookmarkedOnly: boolean): ExploreItem[] {
  return filterItems(items, { ...defaultFilter, show: bookmarkedOnly ? 'bookmarked' : 'saved' })
    .filter(item => placeCategories.includes(item.category))
}

export function mergeItem(overview: ExploreOverview | undefined, item: ExploreItem): ExploreOverview | undefined {
  if (!overview) return overview
  const index = overview.items.findIndex(entry => entry.id === item.id)
  if (index >= 0 && overview.items[index].revision > item.revision) return overview
  const items = index >= 0
    ? overview.items.map(entry => entry.id === item.id ? item : entry)
    : [item, ...overview.items]
  return { ...overview, items }
}

export function formatDay(instant: number): string {
  return new Date(instant).toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
}

/** Gentle relative age for "Saved 2 days ago". Never framed as late. */
export function savedAgo(instant: number, now: number): string {
  const days = Math.floor((now - instant) / 86_400_000)
  if (days <= 0) return 'Saved today'
  if (days === 1) return 'Saved yesterday'
  if (days < 30) return `Saved ${days} days ago`
  return `Saved ${formatDay(instant)}`
}

/** The card's second line: source or description. */
export function subtitle(item: ExploreItem, now: number): string {
  const source = item.host ?? item.location
  if (item.description.trim()) return item.description.trim().split('\n')[0]
  return source ? `${source} · ${savedAgo(item.createdAt, now)}` : savedAgo(item.createdAt, now)
}

export function parseTags(value: string): string[] {
  return [...new Set(value.split(',').map(tag => tag.trim()).filter(Boolean))]
}

export function looksLikeUrl(value: string): boolean {
  return /^https?:\/\/[^\s/?#]+/i.test(value.trim())
}

/** Error copy. Technical failures only; leisure itself never "fails". */
export function exploreMessage(error: ExploreError): string {
  if (error.code === 'conflict') return 'This item changed elsewhere or is archived. The latest version is loading.'
  if (error.code === 'validation') {
    switch (error.field) {
      case 'title': return 'Titles need 1 to 200 characters.'
      case 'url': return 'Enter a full web address starting with http:// or https://.'
      case 'description': return 'Descriptions can be up to 5,000 characters.'
      case 'location': return 'Locations can be up to 300 characters.'
      case 'tags': return 'Use up to 20 tags of at most 60 characters, without commas.'
      case 'estimatedMinutes': return 'Durations go from 1 minute to about 69 days.'
      case 'imageAttachmentId': return 'Choose an image file (PNG, JPEG, GIF or WebP).'
      case 'resourceId': return 'That Library resource is archived or no longer exists.'
      case 'listId': return 'That task list is archived or no longer exists.'
      case 'file': return 'Choose a file between 1 byte and 25 MB.'
    }
  }
  return errorMessage(error)
}

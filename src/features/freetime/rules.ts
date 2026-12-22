// Pure Free-Time and Rediscover logic (owner: Agent M). Everything here is
// display and session bookkeeping; ranking stays in Rust (`recommend`).
import type { RouteId } from '../../app/routes'
import type {
  Activity, Budget, Category, EntityRef, Energy, FeedbackKind, FreeTimeContext, Frequency, Group, NothingFits,
  Suggestion, TimeWindow,
} from './contracts'

export const windowLabels: Record<TimeWindow, string> = {
  quick: '5–15 min', short: '15–30 min', hour: '30–60 min', long: '1–2 hours', afternoon: 'An afternoon',
}
export const activityLabels: Record<Activity, string> = {
  watch: 'Watch', read: 'Read', listen: 'Listen', learn: 'Learn', go_out: 'Go out', make: 'Make or try', reflect: 'Think',
}
export const energyLabels: Record<Energy, string> = { low: 'Low', medium: 'Medium', high: 'High' }
export const budgetLabels: Record<Budget, string> = { free: 'Free', low: 'Low cost', medium: 'Moderate', any: 'Any budget' }
export const groupLabels: Record<Group, string> = {
  watch: 'Watch & listen', read: 'Read', ideas: 'Ideas', places: 'Places', learning: 'Learning',
}
export const frequencyLabels: Record<Frequency, { label: string; detail: string }> = {
  rarely: { label: 'Rarely', detail: 'One item at a time, after two months untouched.' },
  sometimes: { label: 'Sometimes', detail: 'A few items, after a month untouched.' },
  often: { label: 'Often', detail: 'Up to six items, after two weeks untouched.' },
}
export const categoryLabels: Record<Category, string> = {
  movie_tv: 'Movies & shows', book: 'Books', podcast: 'Podcasts', video: 'Videos', article: 'Articles',
  restaurant: 'Restaurants', place: 'Places', travel: 'Travel', hobby: 'Hobbies', recipe: 'Recipes',
  interest: 'Personal interests', startup_idea: 'Startup ideas', question: 'Questions', inspiration: 'Inspiration',
  try: 'Things to try', learning: 'Learning topics', project: 'Someday projects', journal: 'Journal entries',
}
export const snoozeChoices = [
  { days: 1, label: 'Until tomorrow' },
  { days: 7, label: 'For a week' },
  { days: 30, label: 'For a month' },
] as const

/** Activity tag tone in the suggestion lists, by activity. */
export const activityTone: Record<Activity, string> = {
  watch: 'watch', read: 'read', listen: 'watch', learn: 'learn', go_out: 'out', make: 'try', reflect: 'try',
}

export const defaultContext: FreeTimeContext = { window: 'short' }

/** The request form of a context: no empty or "either" filters, trimmed location. */
export function cleanContext(context: FreeTimeContext): FreeTimeContext {
  const clean: FreeTimeContext = { window: context.window }
  if (context.energy) clean.energy = context.energy
  if (context.activity) clean.activity = context.activity
  if (context.setting && context.setting !== 'either') clean.setting = context.setting
  if (context.medium && context.medium !== 'either') clean.medium = context.medium
  if (context.budget && context.budget !== 'any') clean.budget = context.budget
  const location = context.location?.trim()
  if (location) clean.location = location.slice(0, 120)
  return clean
}

/** How many optional filters are set, for the "More filters" button. */
export const activeFilters = (context: FreeTimeContext) =>
  Object.keys(cleanContext(context)).filter(key => !['window', 'energy', 'activity'].includes(key)).length

export const sameEntity = (a: EntityRef, b: EntityRef) => a.entityType === b.entityType && a.entityId === b.entityId

/** One visit to Free-Time Mode: a seed for tie-breaks and what was passed over. */
export type Session = { seed: number; skipped: EntityRef[] }

export function newSeed(): number {
  const values = new Uint32Array(1)
  globalThis.crypto.getRandomValues(values)
  return values[0]
}

export const newSession = (seed = newSeed()): Session => ({ seed, skipped: [] })

/** Pass over a suggestion; it is never shown again this session. */
export function skip(session: Session, entity: EntityRef): Session {
  if (session.skipped.some(item => sameEntity(item, entity))) return session
  return { ...session, skipped: [...session.skipped, entity].slice(-500) }
}

/** Calm copy for an empty result. Never framed as a failure. */
export function nothingFitsMessage(hint: NothingFits | null, hasCandidates: boolean, window: TimeWindow): { title: string; detail: string } {
  if (!hasCandidates) return {
    title: 'Nothing saved yet',
    detail: 'Save a video, a place or a topic you are curious about, and it can show up here when you have time.',
  }
  if (hint?.allSeen) return {
    title: 'That’s every idea that fits right now',
    detail: 'Start over to see them again, or change your time.',
  }
  const options: string[] = []
  if (hint?.longerWindow) options.push(`a longer time, like ${windowLabels[hint.longerWindow].toLowerCase()}`)
  if (hint?.relaxFilters) options.push('fewer filters')
  return {
    title: `Nothing quite fits ${windowLabels[window].toLowerCase()}`,
    detail: options.length > 0
      ? `Try ${options.join(' or ')}. Or simply enjoy the time as it is.`
      : 'Everything saved is hidden, snoozed or resting for now. Enjoy the time as it is.',
  }
}

export function ago(at: number, now: number): string {
  const days = Math.max(0, Math.floor((now - at) / 86_400_000))
  if (days === 0) return 'today'
  if (days === 1) return 'yesterday'
  if (days < 14) return `${days} days ago`
  if (days < 60) return `${Math.floor(days / 7)} weeks ago`
  if (days < 365) return `${Math.floor(days / 30)} months ago`
  return 'over a year ago'
}

export function minutesLabel(minutes: number | null): string | null {
  if (minutes === null) return null
  if (minutes < 60) return `${minutes} min`
  const hours = Math.floor(minutes / 60)
  const rest = minutes % 60
  return rest === 0 ? `${hours} ${hours === 1 ? 'hour' : 'hours'}` : `${hours} h ${rest} min`
}

/** "Video · 24 min", "Learning topic", "Place · Brooklyn". */
export function metaLine(suggestion: Suggestion): string {
  const parts = [suggestion.categoryLabel]
  const length = minutesLabel(suggestion.minutes)
  if (length) parts.push(length)
  if (suggestion.location) parts.push(suggestion.location)
  return parts.join(' · ')
}

export function seenLabel(suggestion: Suggestion, now: number): string {
  if (suggestion.lastSeenAt !== null && suggestion.lastSeenAt > suggestion.savedAt) {
    const verb = suggestion.entity.entityType === 'learning_topic' ? 'Last studied'
      : suggestion.entity.entityType === 'project' ? 'Last worked on' : 'Last opened'
    return `${verb} ${ago(suggestion.lastSeenAt, now)}`
  }
  return `Saved ${ago(suggestion.savedAt, now)}`
}

/** Where "Start" or "Revisit" opens the item. */
export function entityRoute(entity: EntityRef): [RouteId, string] {
  switch (entity.entityType) {
    case 'explore_item': return ['explore', entity.entityId]
    case 'resource': return ['library', entity.entityId]
    case 'learning_topic': return ['learning', entity.entityId]
    case 'project': return ['projects', entity.entityId]
    case 'journal_entry': return ['journal', entity.entityId]
  }
}

/** Sources whose owner module already offers archive (Library, Projects). */
export const canArchive = (entity: EntityRef) => entity.entityType === 'resource' || entity.entityType === 'project'

export function feedbackStatus(kind: FeedbackKind, title: string, snoozeDays?: number): string {
  switch (kind) {
    case 'hidden': return `“${title}” won’t be suggested again.`
    case 'no_longer_relevant': return `“${title}” is marked no longer relevant.`
    case 'snoozed': return `“${title}” is snoozed ${snoozeDays === 1 ? 'until tomorrow' : snoozeDays === 30 ? 'for a month' : 'for a week'}.`
    case 'saved_for_later': return `“${title}” is saved for later. It will come back another time.`
    case 'experienced': return `Nice. “${title}” won’t be suggested again.`
    case 'started': return `Enjoy “${title}”.`
    case 'shown': return ''
  }
}

/** Undo is offered for actions that take an item away. */
export const undoable = (kind: FeedbackKind) =>
  kind === 'hidden' || kind === 'no_longer_relevant' || kind === 'snoozed' || kind === 'experienced' || kind === 'saved_for_later'

export type RediscoverTab = 'all' | Group
export const rediscoverTabs: RediscoverTab[] = ['all', 'watch', 'read', 'ideas', 'places', 'learning']
export const filterByTab = (items: Suggestion[], tab: RediscoverTab) =>
  tab === 'all' ? items : items.filter(item => item.group === tab)

/** Abstract art tone for a card, matching the DESIGN_SYSTEM category tints. */
export function artTone(group: Group): string {
  switch (group) {
    case 'watch': return 'classes'
    case 'read': return 'personal'
    case 'places': return 'projects'
    case 'learning': return 'learning'
    case 'ideas': return 'career'
  }
}

export const groupGlyph: Record<Group, string> = { watch: '▷', read: '▤', ideas: '▱', places: '△', learning: '◉' }

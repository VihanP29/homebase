/** Pure learning view logic (owner: Agent K). Tested in src/test/learning.test.ts. */
import type { LearningItem, Session, SessionFields, TopicEdit, TopicState, TopicSummary } from './contracts'

export const stateLabels: Record<TopicState, string> = {
  curious: 'Curious', queued: 'Queued', exploring: 'Exploring', in_progress: 'In progress',
  completed: 'Completed', revisit_later: 'Revisit later',
}

export type LearningView = 'library' | 'queue' | 'continue' | 'paths'
export const learningViews: { id: LearningView; label: string }[] = [
  { id: 'library', label: 'Topic library' },
  { id: 'queue', label: 'Queue' },
  { id: 'continue', label: 'Continue learning' },
  { id: 'paths', label: 'Paths' },
]

export type LibraryFilter = 'all' | TopicState | 'archived'
export const libraryFilters: { id: LibraryFilter; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'curious', label: 'Curious' },
  { id: 'queued', label: 'Queued' },
  { id: 'exploring', label: 'Exploring' },
  { id: 'in_progress', label: 'In progress' },
  { id: 'revisit_later', label: 'Revisit later' },
  { id: 'completed', label: 'Completed' },
  { id: 'archived', label: 'Archived' },
]

/** Topics in a library filter. `all` shows every unarchived topic. */
export function topicsInFilter(topics: TopicSummary[], filter: LibraryFilter): TopicSummary[] {
  if (filter === 'archived') return topics.filter(topic => topic.archivedAt !== null)
  const active = topics.filter(topic => topic.archivedAt === null)
  return filter === 'all' ? active : active.filter(topic => topic.state === filter)
}

export function filterCounts(topics: TopicSummary[]): Record<LibraryFilter, number> {
  return Object.fromEntries(libraryFilters.map(filter => [filter.id, topicsInFilter(topics, filter.id).length])) as Record<LibraryFilter, number>
}

export const topicTabs = [
  { id: 'overview', label: 'Overview' },
  { id: 'resources', label: 'Resources' },
  { id: 'notes', label: 'Notes' },
  { id: 'sessions', label: 'Sessions' },
  { id: 'board', label: 'Knowledge board' },
] as const
export type TopicTab = typeof topicTabs[number]['id']

/** `#learning/queue`, `#learning/continue` or `#learning/paths` open a view. */
export function parseLearningView(param: string | null): LearningView | null {
  return learningViews.find(view => view.id === param && view.id !== 'library')?.id ?? null
}

/** `#learning/<topicId>[/<tab>]`; a view name or nothing shows the overview. */
export function parseLearningParam(param: string | null): { topicId: string; tab: TopicTab } | null {
  if (!param || parseLearningView(param)) return null
  const [topicId, tab] = param.split('/')
  if (!topicId) return null
  const known = topicTabs.find(item => item.id === tab)
  return { topicId, tab: known ? known.id : 'overview' }
}

export const topicParam = (topicId: string, tab: TopicTab = 'overview') => tab === 'overview' ? topicId : `${topicId}/${tab}`

/** Moves `id` by `delta` places in the queue (clamped). */
export function moveInQueue(queue: readonly string[], id: string, delta: number): string[] {
  const from = queue.indexOf(id)
  if (from < 0) return [...queue]
  const to = Math.max(0, Math.min(queue.length - 1, from + delta))
  const next = [...queue]
  next.splice(from, 1)
  next.splice(to, 0, id)
  return next
}

/** A running timer as `m:ss` or `h:mm:ss`. Never negative. */
export function elapsedLabel(startedAt: number, now: number): string {
  const total = Math.max(0, Math.floor((now - startedAt) / 1000))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = String(total % 60).padStart(2, '0')
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, '0')}:${seconds}` : `${minutes}:${seconds}`
}

export function minutesLabel(minutes: number): string {
  if (minutes < 1) return 'under a minute'
  if (minutes < 60) return `${minutes} min`
  const rest = minutes % 60
  return rest === 0 ? `${minutes / 60} h` : `${Math.floor(minutes / 60)} h ${rest} min`
}

const monthDay = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' })
export const dayLabel = (at: number) => monthDay.format(new Date(at))

/** Gentle recency, never a nag: "today", "yesterday", "3 days ago", or a date. */
export function lastSessionLabel(at: number | null, now: number): string {
  if (at === null) return 'No sessions yet'
  const days = Math.floor((startOfDay(now) - startOfDay(at)) / 86_400_000)
  if (days <= 0) return 'Last session today'
  if (days === 1) return 'Last session yesterday'
  if (days < 14) return `Last session ${days} days ago`
  return `Last session ${dayLabel(at)}`
}

function startOfDay(at: number) {
  const date = new Date(at)
  date.setHours(0, 0, 0, 0)
  return date.getTime()
}

/**
 * Optional progress (only when the user opts in): reached milestones and
 * practiced exercises. `null` when there is nothing to count.
 */
export function optionalProgress(topic: TopicSummary): { done: number; total: number; percent: number } | null {
  const done = topic.milestonesReached + topic.exercisesDone
  const total = topic.milestonesTotal + topic.exercisesTotal
  if (total === 0) return null
  return { done, total, percent: Math.round((done * 100) / total) }
}

export function editFrom(topic: TopicSummary): TopicEdit {
  return {
    id: topic.id, expectedRevision: topic.revision, title: topic.title, description: topic.description,
    motivation: topic.motivation, category: topic.category, understanding: topic.understanding, nextStep: topic.nextStep,
    interestLevel: topic.interestLevel, estimatedMinutes: topic.estimatedMinutes, areaId: topic.areaId,
  }
}

export function fieldsFrom(session: Session): SessionFields {
  return {
    notes: session.notes, insights: session.insights, questionsRemaining: session.questionsRemaining,
    nextStep: session.nextStep, topicIds: [...session.topicIds], resourceIds: [...session.resourceIds],
  }
}

export const sameFields = (a: SessionFields, b: SessionFields) =>
  a.notes === b.notes && a.insights === b.insights && a.questionsRemaining === b.questionsRemaining
  && a.nextStep.trim() === b.nextStep.trim() && sameSet(a.topicIds, b.topicIds) && sameSet(a.resourceIds, b.resourceIds)

const sameSet = (a: string[], b: string[]) => a.length === b.length && a.every(id => b.includes(id))

export const toggle = (ids: string[], id: string) => ids.includes(id) ? ids.filter(other => other !== id) : [...ids, id]

export const itemsOf = (items: LearningItem[], kind: LearningItem['kind']) => items.filter(item => item.kind === kind)

export const itemLabels: Record<LearningItem['kind'], { title: string; add: string; done: string; details: string }> = {
  question: { title: 'Questions to investigate', add: 'Add a question', done: 'Answered', details: 'Answer' },
  exercise: { title: 'Exercises', add: 'Add an exercise', done: 'Practiced', details: 'Instructions' },
  milestone: { title: 'Milestones', add: 'Add an optional milestone', done: 'Reached', details: 'Notes' },
}

/** What the continue card suggests: the latest stopping point, else the topic's next step. */
export function stoppingPoint(topic: TopicSummary): string {
  return topic.latestSession?.nextStep.trim() || topic.nextStep.trim()
}

/** Number from an input, or null when blank. Invalid text becomes NaN for validation. */
export const optionalNumber = (value: string): number | null => value.trim() === '' ? null : Number(value)
export const validOptional = (value: number | null, min: number, max: number) =>
  value === null || (Number.isInteger(value) && value >= min && value <= max)

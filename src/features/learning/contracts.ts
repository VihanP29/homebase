/** Learning contract (owner: Agent K, M4; mirrors `src-tauri/src/learning/`). */
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'

export const topicStates = ['curious', 'queued', 'exploring', 'in_progress', 'completed', 'revisit_later'] as const
export type TopicState = typeof topicStates[number]
export const itemKinds = ['question', 'exercise', 'milestone'] as const
export type ItemKind = typeof itemKinds[number]
export type LinkKind = 'prerequisite' | 'related'

export type Topic = {
  id: string; title: string; description: string; motivation: string; category: string; state: TopicState
  understanding: string; nextStep: string; interestLevel: number | null; estimatedMinutes: number | null
  boardId: string | null; areaId: string | null; queuePosition: number | null; lastSessionAt: number | null
  sortOrder: number; createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type SessionRef = { id: string; startedAt: number; endedAt: number; minutes: number; nextStep: string }
export type TopicSummary = Topic & {
  openQuestions: number; answeredQuestions: number; exercisesDone: number; exercisesTotal: number
  milestonesReached: number; milestonesTotal: number; resourceCount: number; projectCount: number
  sessionCount: number; latestSession: SessionRef | null
}
export type Session = {
  id: string; topicId: string; topicTitle: string; resumedFromId: string | null; startingPoint: string
  startedAt: number; endedAt: number | null; notes: string; insights: string; questionsRemaining: string
  nextStep: string; topicIds: string[]; resourceIds: string[]; createdAt: number; updatedAt: number
  revision: number; minutes: number | null
}
export type PathSummary = {
  id: string; title: string; description: string; sortOrder: number; createdAt: number; updatedAt: number
  archivedAt: number | null; revision: number; topicIds: string[]; nextTopicId: string | null
}
export type QueueResource = {
  resourceId: string; title: string; url: string | null; contentType: string; readingStatus: string; topicId: string
}
export type LearningSettings = { showProgress: boolean; revision: number }
export type LearningOverview = {
  topics: TopicSummary[]; queue: string[]; continueLearning: string[]; queueResources: QueueResource[]
  paths: PathSummary[]; openSession: Session | null; settings: LearningSettings
}
export type LearningItem = {
  id: string; topicId: string; kind: ItemKind; text: string; details: string; doneAt: number | null
  sortOrder: number; createdAt: number; updatedAt: number; revision: number
}
export type TopicRef = { id: string; title: string; state: TopicState; archived: boolean }
export type TopicResource = {
  id: string; kind: 'link' | 'file'; title: string; url: string | null; contentType: string; readingStatus: string; archived: boolean
}
export type ProjectRef = { id: string; name: string; archived: boolean }
export type TopicNote = { id: string; title: string; excerpt: string; private: boolean; updatedAt: number }
export type PathRef = { id: string; title: string }
export type TopicDetail = {
  summary: TopicSummary; items: LearningItem[]; prerequisites: TopicRef[]; dependents: TopicRef[]; related: TopicRef[]
  resources: TopicResource[]; projects: ProjectRef[]; notes: TopicNote[]; paths: PathRef[]; sessions: Session[]
}
export type InboxTopicConversion = {
  itemId: string; operationId: string; topicId: string | null; convertedAt: number; topic: TopicSummary | null; created: boolean
}

// ---- Requests ----

export type NewTopic = {
  id: string; title: string; description?: string; motivation?: string; category?: string; state?: TopicState
  interestLevel?: number | null; estimatedMinutes?: number | null; areaId?: string | null
}
export type TopicEdit = {
  id: string; expectedRevision: number; title: string; description: string; motivation: string; category: string
  understanding: string; nextStep: string; interestLevel: number | null; estimatedMinutes: number | null; areaId: string | null
}
export type StateChange = { id: string; expectedRevision: number; state: TopicState }
export type TopicArchive = { id: string; expectedRevision: number; archived: boolean }
export type QueueChange = { id: string; queued: boolean }
export type QueueOrder = { ids: string[] }
export type KnowledgeBoard = { topicId: string; boardId: string }
export type ProjectLink = { topicId: string; projectId: string; linked: boolean }
export type ResourceLink = { topicId: string; resourceId: string; linked: boolean }
export type TopicLink = { topicId: string; otherId: string; kind: LinkKind; linked: boolean }
export type NoteCapture = { id: string; topicId: string; text: string }
export type NoteLink = { topicId: string; noteId: string; linked: boolean }
export type NewItem = { id: string; topicId: string; kind: ItemKind; text: string; details?: string }
export type ItemEdit = { id: string; expectedRevision: number; text: string; details: string; done: boolean }
export type ItemDelete = { id: string; expectedRevision: number }
export type NewPath = { id: string; title: string; description?: string; topicIds?: string[] }
export type PathEdit = { id: string; expectedRevision: number; title: string; description: string; topicIds: string[] }
export type PathArchive = { id: string; expectedRevision: number; archived: boolean }
export type SessionStart = { id: string; topicId: string; resume?: boolean }
export type SessionFields = {
  notes: string; insights: string; questionsRemaining: string; nextStep: string; topicIds: string[]; resourceIds: string[]
}
export type SessionSave = SessionFields & { id: string; expectedRevision: number }
export type SessionDiscard = { id: string; expectedRevision: number }
export type SettingsEdit = { expectedRevision: number; showProgress: boolean }
export type InboxToTopic = { itemId: string; operationId: string; topicId: string; title?: string | null; state?: TopicState }

// ---- Validators ----

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const text = (value: unknown): value is string => typeof value === 'string'
const named = (value: unknown): value is string => typeof value === 'string' && value.trim().length > 0
const count = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const order = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const bool = (value: unknown): value is boolean => typeof value === 'boolean'
const intIn = (min: number, max: number) => (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

/** Exactly these keys: a contract drift is a visible error, never silent. */
function shaped(value: unknown, keys: readonly string[]): value is Record<string, unknown> {
  if (!object(value)) return false
  const own = Object.keys(value)
  return own.length === keys.length && keys.every(key => key in value)
}

export const isTopicState = oneOf(topicStates)
export const isItemKind = oneOf(itemKinds)

const isSessionRef = (value: unknown): value is SessionRef =>
  shaped(value, ['id', 'startedAt', 'endedAt', 'minutes', 'nextStep']) && isId(value.id) && isInstant(value.startedAt)
  && isInstant(value.endedAt) && value.endedAt >= value.startedAt && count(value.minutes) && text(value.nextStep)

const topicKeys = ['id', 'title', 'description', 'motivation', 'category', 'state', 'understanding', 'nextStep',
  'interestLevel', 'estimatedMinutes', 'boardId', 'areaId', 'queuePosition', 'lastSessionAt', 'sortOrder', 'createdAt',
  'updatedAt', 'archivedAt', 'revision'] as const
const summaryKeys = [...topicKeys, 'openQuestions', 'answeredQuestions', 'exercisesDone', 'exercisesTotal',
  'milestonesReached', 'milestonesTotal', 'resourceCount', 'projectCount', 'sessionCount', 'latestSession'] as const

export function isTopicSummary(value: unknown): value is TopicSummary {
  return shaped(value, summaryKeys) && isId(value.id) && named(value.title) && text(value.description)
    && text(value.motivation) && text(value.category) && isTopicState(value.state) && text(value.understanding)
    && text(value.nextStep) && nullable(intIn(1, 5))(value.interestLevel) && nullable(intIn(1, 100_000))(value.estimatedMinutes)
    && nullable(isId)(value.boardId) && nullable(isId)(value.areaId) && nullable(order)(value.queuePosition)
    && nullable(isInstant)(value.lastSessionAt) && order(value.sortOrder) && isInstant(value.createdAt)
    && isInstant(value.updatedAt) && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
    && count(value.openQuestions) && count(value.answeredQuestions) && count(value.exercisesDone)
    && count(value.exercisesTotal) && value.exercisesDone <= value.exercisesTotal && count(value.milestonesReached)
    && count(value.milestonesTotal) && value.milestonesReached <= value.milestonesTotal && count(value.resourceCount)
    && count(value.projectCount) && count(value.sessionCount) && nullable(isSessionRef)(value.latestSession)
}

export function isSession(value: unknown): value is Session {
  return shaped(value, ['id', 'topicId', 'topicTitle', 'resumedFromId', 'startingPoint', 'startedAt', 'endedAt', 'notes',
    'insights', 'questionsRemaining', 'nextStep', 'topicIds', 'resourceIds', 'createdAt', 'updatedAt', 'revision', 'minutes'])
    && isId(value.id) && isId(value.topicId) && named(value.topicTitle) && nullable(isId)(value.resumedFromId)
    && text(value.startingPoint) && isInstant(value.startedAt) && nullable(isInstant)(value.endedAt)
    && (value.endedAt === null || (value.endedAt as number) >= value.startedAt) && text(value.notes)
    && text(value.insights) && text(value.questionsRemaining) && text(value.nextStep) && arrayOf(isId)(value.topicIds)
    && arrayOf(isId)(value.resourceIds) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && isRevision(value.revision) && nullable(count)(value.minutes) && (value.endedAt === null) === (value.minutes === null)
}

export function isPathSummary(value: unknown): value is PathSummary {
  return shaped(value, ['id', 'title', 'description', 'sortOrder', 'createdAt', 'updatedAt', 'archivedAt', 'revision',
    'topicIds', 'nextTopicId'])
    && isId(value.id) && named(value.title) && text(value.description) && order(value.sortOrder)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && nullable(isInstant)(value.archivedAt)
    && isRevision(value.revision) && arrayOf(isId)(value.topicIds) && nullable(isId)(value.nextTopicId)
    && (value.nextTopicId === null || value.topicIds.includes(value.nextTopicId as string))
}

const isQueueResource = (value: unknown): value is QueueResource =>
  shaped(value, ['resourceId', 'title', 'url', 'contentType', 'readingStatus', 'topicId']) && isId(value.resourceId)
  && named(value.title) && nullable(text)(value.url) && named(value.contentType) && named(value.readingStatus) && isId(value.topicId)

export const isLearningSettings = (value: unknown): value is LearningSettings =>
  shaped(value, ['showProgress', 'revision']) && bool(value.showProgress) && isRevision(value.revision)

export function isLearningOverview(value: unknown): value is LearningOverview {
  if (!shaped(value, ['topics', 'queue', 'continueLearning', 'queueResources', 'paths', 'openSession', 'settings'])) return false
  if (!arrayOf(isTopicSummary)(value.topics) || !arrayOf(isId)(value.queue) || !arrayOf(isId)(value.continueLearning)) return false
  const ids = new Set(value.topics.map(topic => topic.id))
  return value.queue.every(id => ids.has(id)) && value.continueLearning.every(id => ids.has(id))
    && arrayOf(isQueueResource)(value.queueResources) && arrayOf(isPathSummary)(value.paths)
    && nullable(isSession)(value.openSession) && isLearningSettings(value.settings)
}

export function isLearningItem(value: unknown): value is LearningItem {
  return shaped(value, ['id', 'topicId', 'kind', 'text', 'details', 'doneAt', 'sortOrder', 'createdAt', 'updatedAt', 'revision'])
    && isId(value.id) && isId(value.topicId) && isItemKind(value.kind) && named(value.text) && text(value.details)
    && nullable(isInstant)(value.doneAt) && order(value.sortOrder) && isInstant(value.createdAt)
    && isInstant(value.updatedAt) && isRevision(value.revision)
}

export const isTopicRef = (value: unknown): value is TopicRef =>
  shaped(value, ['id', 'title', 'state', 'archived']) && isId(value.id) && named(value.title) && isTopicState(value.state)
  && bool(value.archived)
export const isTopicRefs = arrayOf(isTopicRef)

const isTopicResource = (value: unknown): value is TopicResource =>
  shaped(value, ['id', 'kind', 'title', 'url', 'contentType', 'readingStatus', 'archived']) && isId(value.id)
  && (value.kind === 'link' || value.kind === 'file') && named(value.title) && nullable(text)(value.url)
  && (value.kind === 'link') === (value.url !== null) && named(value.contentType) && named(value.readingStatus) && bool(value.archived)

const isProjectRef = (value: unknown): value is ProjectRef =>
  shaped(value, ['id', 'name', 'archived']) && isId(value.id) && named(value.name) && bool(value.archived)

const isTopicNote = (value: unknown): value is TopicNote =>
  shaped(value, ['id', 'title', 'excerpt', 'private', 'updatedAt']) && isId(value.id) && named(value.title)
  && text(value.excerpt) && bool(value.private) && isInstant(value.updatedAt)

const isPathRef = (value: unknown): value is PathRef => shaped(value, ['id', 'title']) && isId(value.id) && named(value.title)

export function isTopicDetail(value: unknown): value is TopicDetail {
  return shaped(value, ['summary', 'items', 'prerequisites', 'dependents', 'related', 'resources', 'projects', 'notes',
    'paths', 'sessions'])
    && isTopicSummary(value.summary) && arrayOf(isLearningItem)(value.items)
    && value.items.every(item => item.topicId === (value.summary as TopicSummary).id)
    && isTopicRefs(value.prerequisites) && isTopicRefs(value.dependents) && isTopicRefs(value.related)
    && arrayOf(isTopicResource)(value.resources) && arrayOf(isProjectRef)(value.projects) && arrayOf(isTopicNote)(value.notes)
    && arrayOf(isPathRef)(value.paths) && arrayOf(isSession)(value.sessions)
}

export const isQueue = arrayOf(isId)
export const isFlag = bool

export const isInboxTopicConversion = (value: unknown): value is InboxTopicConversion =>
  shaped(value, ['itemId', 'operationId', 'topicId', 'convertedAt', 'topic', 'created']) && isId(value.itemId)
  && isId(value.operationId) && nullable(isId)(value.topicId) && isInstant(value.convertedAt)
  && nullable(isTopicSummary)(value.topic) && bool(value.created)

/** Field limits shared with Rust validation. */
export const limits = {
  title: 200, description: 5000, motivation: 2000, category: 80, understanding: 5000, nextStep: 1000,
  itemText: 500, itemDetails: 5000, pathTitle: 200, pathDescription: 2000, sessionNotes: 10_000,
  insights: 5000, questionsRemaining: 5000, noteText: 100_000,
} as const

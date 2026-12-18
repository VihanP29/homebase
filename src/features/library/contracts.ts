// Owner: Agent N (M4). Wire contracts for Library enrichment: collections,
// resource details (estimated minutes, resume position), annotations, topic
// links, note references, duplicate hints and recently accessed resources.
// Mirrors `src-tauri/src/library`.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isContentType, type ContentType } from '../resources/contracts'

export type ResourceDetails = {
  resourceId: string; estimatedMinutes: number | null; resumePosition: string | null
  resumeUpdatedAt: number | null; revision: number
}
export type Collection = {
  id: string; title: string; description: string; sortOrder: number; resourceIds: string[]
  createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type TopicOption = { id: string; title: string; state: string; archived: boolean }
export type NoteOption = { id: string; title: string; private: boolean; archived: boolean }
export type TopicLink = { topicId: string; resourceId: string }
export type NoteLink = { noteId: string; resourceId: string }
export type Overview = {
  details: ResourceDetails[]; collections: Collection[]; topics: TopicOption[]; topicLinks: TopicLink[]
  notes: NoteOption[]; noteLinks: NoteLink[]; continueIds: string[]
}
export type Annotation = {
  id: string; resourceId: string; body: string; positionLabel: string | null
  createdAt: number; updatedAt: number; revision: number
}
export const hintReasons = ['same_title_and_host', 'similar_address', 'same_file_name'] as const
export type HintReason = typeof hintReasons[number]
export type DuplicateHint = { resourceId: string; title: string; reason: HintReason; archived: boolean }
export type Metadata = { title: string; contentType: ContentType; site: string | null; source: 'local' }
export type Enrichment = {
  resourceId: string; annotations: Annotation[]; duplicateHints: DuplicateHint[]; metadata: Metadata
  suggestedTitle: string | null; collectionIds: string[]
}
export type RecentResource = {
  id: string; title: string; kind: 'link' | 'file'; url: string | null; host: string | null
  contentType: ContentType; lastOpenedAt: number; resumePosition: string | null; estimatedMinutes: number | null
}

export type NewCollection = { id: string; title: string; description?: string }
export type CollectionEdit = { id: string; expectedRevision: number; title: string; description: string }
export type CollectionArchive = { id: string; expectedRevision: number; archived: boolean }
export type Membership = { collectionId: string; resourceId: string }
export type MemberOrder = { collectionId: string; resourceIds: string[] }
export type DetailsEdit = {
  resourceId: string; expectedRevision: number; estimatedMinutes: number | null; resumePosition: string | null
}
export type NewAnnotation = { id: string; resourceId: string; body: string; positionLabel?: string | null }
export type AnnotationEdit = { id: string; expectedRevision: number; body: string; positionLabel: string | null }
export type AnnotationRef = { id: string; expectedRevision: number }
export type DuplicateDismissal = { resourceId: string; otherResourceId: string }

/** Matches the Rust limits. */
export const libraryLimits = {
  collectionTitleChars: 200, collectionDescriptionChars: 2000, positionChars: 100, annotationChars: 5000,
  minutes: 100_000, recent: 50,
} as const

const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'
const isText = (value: unknown): value is string => isString(value) && value.trim().length > 0
const isMinutes = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 1 && value <= libraryLimits.minutes
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export function isResourceDetails(value: unknown): value is ResourceDetails {
  return object(value) && keys(value, 5) && isId(value.resourceId) && nullable(isMinutes)(value.estimatedMinutes)
    && nullable(isText)(value.resumePosition) && nullable(isInstant)(value.resumeUpdatedAt) && isRevision(value.revision)
    // A position always has the time it was set.
    && (value.resumePosition === null) === (value.resumeUpdatedAt === null)
}

export function isCollection(value: unknown): value is Collection {
  return object(value) && keys(value, 9) && isId(value.id) && isText(value.title) && isString(value.description)
    && typeof value.sortOrder === 'number' && Number.isSafeInteger(value.sortOrder)
    && arrayOf(isId)(value.resourceIds) && new Set(value.resourceIds).size === value.resourceIds.length
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && nullable(isInstant)(value.archivedAt)
    && isRevision(value.revision)
}
export const isCollections = arrayOf(isCollection)

const isTopicOption = (value: unknown): value is TopicOption =>
  object(value) && keys(value, 4) && isId(value.id) && isText(value.title) && isString(value.state) && isBool(value.archived)
const isNoteOption = (value: unknown): value is NoteOption =>
  object(value) && keys(value, 4) && isId(value.id) && isText(value.title) && isBool(value.private) && isBool(value.archived)
const isTopicLink = (value: unknown): value is TopicLink =>
  object(value) && keys(value, 2) && isId(value.topicId) && isId(value.resourceId)
const isNoteLink = (value: unknown): value is NoteLink =>
  object(value) && keys(value, 2) && isId(value.noteId) && isId(value.resourceId)

export function isOverview(value: unknown): value is Overview {
  return object(value) && keys(value, 7) && arrayOf(isResourceDetails)(value.details) && isCollections(value.collections)
    && arrayOf(isTopicOption)(value.topics) && arrayOf(isTopicLink)(value.topicLinks)
    && arrayOf(isNoteOption)(value.notes) && arrayOf(isNoteLink)(value.noteLinks) && arrayOf(isId)(value.continueIds)
}

export function isAnnotation(value: unknown): value is Annotation {
  return object(value) && keys(value, 7) && isId(value.id) && isId(value.resourceId) && isText(value.body)
    && nullable(isText)(value.positionLabel) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && isRevision(value.revision)
}

const isHint = (value: unknown): value is DuplicateHint =>
  object(value) && keys(value, 4) && isId(value.resourceId) && isText(value.title)
  && hintReasons.some(reason => reason === value.reason) && isBool(value.archived)
const isMetadata = (value: unknown): value is Metadata =>
  object(value) && keys(value, 4) && isString(value.title) && isContentType(value.contentType)
  && nullable(isString)(value.site) && value.source === 'local'

export function isEnrichment(value: unknown): value is Enrichment {
  return object(value) && keys(value, 6) && isId(value.resourceId) && arrayOf(isAnnotation)(value.annotations)
    && value.annotations.every(annotation => annotation.resourceId === value.resourceId)
    && arrayOf(isHint)(value.duplicateHints) && isMetadata(value.metadata) && nullable(isText)(value.suggestedTitle)
    && arrayOf(isId)(value.collectionIds)
}

export function isRecentResource(value: unknown): value is RecentResource {
  return object(value) && keys(value, 9) && isId(value.id) && isText(value.title)
    && (value.kind === 'link' || value.kind === 'file') && nullable(isString)(value.url) && nullable(isString)(value.host)
    && isContentType(value.contentType) && isInstant(value.lastOpenedAt) && nullable(isText)(value.resumePosition)
    && nullable(isMinutes)(value.estimatedMinutes)
}
export const isRecentResources = arrayOf(isRecentResource)

export const isBoolean = isBool
export const isIdValue = isId

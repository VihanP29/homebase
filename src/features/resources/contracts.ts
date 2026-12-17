// Owner: Agent J (M3). Wire contracts for Library resources, project links and
// Inbox-to-resource conversion. Mirrors `src-tauri/src/resources`.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isAttachment, isTag, type Attachment, type Tag } from '../capture/contracts'

export const contentTypes = [
  'article', 'video', 'website', 'pdf', 'image', 'file', 'documentation',
  'repository', 'podcast', 'course', 'book', 'other',
] as const
export type ContentType = typeof contentTypes[number]
export const readingStatuses = ['unread', 'in_progress', 'done'] as const
export type ReadingStatus = typeof readingStatuses[number]
export type ResourceKind = 'link' | 'file'

export type Resource = {
  id: string; kind: ResourceKind; title: string
  url: string | null; host: string | null; attachment: Attachment | null
  notes: string; contentType: ContentType; favorite: boolean; readingStatus: ReadingStatus
  lastOpenedAt: number | null; linkBrokenAt: number | null
  tags: Tag[]; projectIds: string[]; sourceInboxItemId: string | null
  createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type ProjectOption = { id: string; name: string; archived: boolean }
export type ConvertedItem = { itemId: string; resourceId: string | null; convertedAt: number }
export type Library = { resources: Resource[]; projects: ProjectOption[]; tags: Tag[]; inboxConversions: ConvertedItem[] }

/** Exactly one of `url` and `attachmentId`. */
export type NewResource = {
  id: string; url?: string; attachmentId?: string; title?: string; notes?: string
  contentType?: ContentType; tags?: string[]; projectId?: string
}
export type CreateResult = { resource: Resource; created: boolean; duplicate: boolean; linked: boolean }
export type ResourceEdit = {
  id: string; expectedRevision: number; title: string; url?: string; notes: string
  contentType: ContentType; tags: string[]
}
export type ResourceFlags = {
  id: string; expectedRevision: number; favorite?: boolean; readingStatus?: ReadingStatus; linkBroken?: boolean
}
export type ResourceArchive = { id: string; expectedRevision: number; archived: boolean }
export type ProjectLink = { resourceId: string; projectId: string }
export type InboxToResource = { itemId: string; operationId: string; title?: string; projectId?: string }
export type InboxConversion = {
  itemId: string; operationId: string; resourceId: string | null; createdResource: boolean
  convertedAt: number; resource: Resource | null; created: boolean
}

/** Matches the Rust limits. */
export const resourceLimits = { titleChars: 300, notesChars: 20_000, urlChars: 2048, tags: 20 } as const

const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'
export const isContentType = (value: unknown): value is ContentType => contentTypes.some(type => type === value)
export const isReadingStatus = (value: unknown): value is ReadingStatus => readingStatuses.some(status => status === value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export function isResource(value: unknown): value is Resource {
  if (!object(value) || !keys(value, 20)) return false
  const link = value.kind === 'link'
  const file = value.kind === 'file'
  return isId(value.id) && (link || file)
    && isString(value.title) && value.title.trim().length > 0
    && nullable(isString)(value.url) && nullable(isString)(value.host)
    && nullable(isAttachment)(value.attachment)
    // A link has a URL and no file; a file has a file and no URL.
    && (link ? value.url !== null && value.attachment === null : value.url === null && value.attachment !== null)
    && isString(value.notes) && isContentType(value.contentType) && isBool(value.favorite)
    && isReadingStatus(value.readingStatus) && nullable(isInstant)(value.lastOpenedAt)
    && nullable(isInstant)(value.linkBrokenAt) && arrayOf(isTag)(value.tags) && arrayOf(isId)(value.projectIds)
    && nullable(isId)(value.sourceInboxItemId) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
}

export const isResources = arrayOf(isResource)

export function isProjectOption(value: unknown): value is ProjectOption {
  return object(value) && keys(value, 3) && isId(value.id) && isString(value.name) && isBool(value.archived)
}

export function isConvertedItem(value: unknown): value is ConvertedItem {
  return object(value) && keys(value, 3) && isId(value.itemId) && nullable(isId)(value.resourceId) && isInstant(value.convertedAt)
}

export function isLibrary(value: unknown): value is Library {
  return object(value) && keys(value, 4) && isResources(value.resources)
    && arrayOf(isProjectOption)(value.projects) && arrayOf(isTag)(value.tags)
    && arrayOf(isConvertedItem)(value.inboxConversions)
}

export function isCreateResult(value: unknown): value is CreateResult {
  return object(value) && keys(value, 4) && isResource(value.resource)
    && isBool(value.created) && isBool(value.duplicate) && isBool(value.linked)
}

export function isInboxConversion(value: unknown): value is InboxConversion {
  return object(value) && keys(value, 7) && isId(value.itemId) && isId(value.operationId)
    && nullable(isId)(value.resourceId) && isBool(value.createdResource) && isInstant(value.convertedAt)
    && nullable(isResource)(value.resource) && isBool(value.created)
    && (value.resource === null || value.resource.id === value.resourceId)
}

// Owner: Agent N (M4). Pure Library enrichment logic: routes, parsing of
// minutes and resume positions, ordering, lookups, cache merges and
// messages. No I/O, so it is unit-tested directly.
import { isId } from '../../lib/contracts'
import { errorMessage } from '../../components/ui'
import type { Resource } from '../resources/contracts'
import type { LibraryError } from './client'
import { libraryLimits, type Collection, type HintReason, type Overview, type ResourceDetails } from './contracts'

// ---- Routes ----

const collectionPrefix = 'collection/'

/** `#library/collection/<id>` arrives as the param `collection/<id>`. */
export function collectionIdFrom(param: string | null): string | null {
  if (!param?.startsWith(collectionPrefix)) return null
  const id = param.slice(collectionPrefix.length)
  return isId(id) ? id : null
}

/** True for any `collection/...` param, valid or not (not a resource id). */
export const isCollectionParam = (param: string | null) => param?.startsWith(collectionPrefix) ?? false

export const collectionHref = (id: string) => `#library/${collectionPrefix}${id}`
export const resourceHref = (id: string) => `#library/${id}`

// ---- Minutes and positions ----

export function formatMinutes(minutes: number): string {
  if (minutes < 60) return `${minutes} min`
  const hours = Math.floor(minutes / 60)
  const rest = minutes % 60
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`
}

/**
 * Reads an estimate typed as `45`, `45 min`, `1:30`, `1h 30m` or `2 h`.
 * Blank is `null` (no estimate); anything else unreadable is `undefined`.
 */
export function parseMinutes(input: string): number | null | undefined {
  const value = input.trim().toLowerCase()
  if (value === '') return null
  let minutes: number | undefined
  const clock = /^(\d{1,4}):([0-5]\d)$/.exec(value)
  const units = /^(?:(\d{1,4})\s*(?:h|hr|hrs|hour|hours))?\s*(?:(\d{1,6})\s*(?:m|min|mins|minute|minutes)?)?$/.exec(value)
  if (clock) minutes = Number(clock[1]) * 60 + Number(clock[2])
  else if (units && (units[1] !== undefined || units[2] !== undefined)) {
    minutes = Number(units[1] ?? 0) * 60 + Number(units[2] ?? 0)
  }
  return minutes !== undefined && minutes >= 1 && minutes <= libraryLimits.minutes ? minutes : undefined
}

/** Trimmed position (`12:30`, `page 42`); blank is `null`; too long or multi-line is `undefined`. */
export function parsePosition(input: string): string | null | undefined {
  const value = input.trim()
  if (value === '') return null
  // eslint-disable-next-line no-control-regex
  if ([...value].length > libraryLimits.positionChars || /[\u0000-\u001f\u007f]/.test(value)) return undefined
  return value
}

// ---- Ordering ----

/** Moves the item at `index` by `delta` places; out-of-range moves return the same list. */
export function moveItem<T>(items: readonly T[], index: number, delta: number): T[] {
  const target = index + delta
  if (index < 0 || index >= items.length || target < 0 || target >= items.length) return items.slice()
  const next = items.slice()
  const [item] = next.splice(index, 1)
  next.splice(target, 0, item)
  return next
}

export const activeCollections = (overview: Overview | undefined) =>
  overview?.collections.filter(collection => collection.archivedAt === null) ?? []
export const archivedCollections = (overview: Overview | undefined) =>
  overview?.collections.filter(collection => collection.archivedAt !== null) ?? []

/** Active collections whose title or description has every word, title matches first. */
export function collectionResults(collections: readonly Collection[], query: string, exclude: readonly string[] = []): Collection[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  const lowered = query.trim().toLowerCase()
  return collections
    .filter(collection => collection.archivedAt === null && !exclude.includes(collection.id)
      && words.every(word => `${collection.title}\n${collection.description}`.toLowerCase().includes(word)))
    .sort((a, b) => {
      const rank = (c: Collection) => (lowered && c.title.toLowerCase().startsWith(lowered) ? 0 : 1)
      return rank(a) - rank(b) || a.sortOrder - b.sortOrder
    })
}

// ---- Lookups ----

export const detailsFor = (overview: Overview | undefined, resourceId: string): ResourceDetails | undefined =>
  overview?.details.find(details => details.resourceId === resourceId)

/** Continue list in its stored order, limited to resources the Library has. */
export function continueResources(overview: Overview | undefined, resources: readonly Resource[] | undefined): Resource[] {
  if (!overview || !resources) return []
  const byId = new Map(resources.map(resource => [resource.id, resource]))
  return overview.continueIds.flatMap(id => {
    const resource = byId.get(id)
    return resource && resource.archivedAt === null ? [resource] : []
  })
}

export const topicIdsFor = (overview: Overview | undefined, resourceId: string) =>
  overview?.topicLinks.filter(link => link.resourceId === resourceId).map(link => link.topicId) ?? []
export const noteIdsFor = (overview: Overview | undefined, resourceId: string) =>
  overview?.noteLinks.filter(link => link.resourceId === resourceId).map(link => link.noteId) ?? []
export const resourceIdsForNote = (overview: Overview | undefined, noteId: string) =>
  overview?.noteLinks.filter(link => link.noteId === noteId).map(link => link.resourceId) ?? []
export const collectionIdsFor = (overview: Overview | undefined, resourceId: string) =>
  overview?.collections.filter(collection => collection.resourceIds.includes(resourceId)).map(collection => collection.id) ?? []

export const topicTitle = (overview: Overview | undefined, id: string) =>
  overview?.topics.find(topic => topic.id === id)?.title ?? 'Unknown topic'
export const noteTitle = (overview: Overview | undefined, id: string) =>
  overview?.notes.find(note => note.id === id)?.title ?? 'Note'
export const collectionTitle = (overview: Overview | undefined, id: string) =>
  overview?.collections.find(collection => collection.id === id)?.title ?? 'Unknown collection'

// ---- Cache merges ----

/** Merge a confirmed collection; an older revision never replaces a newer one. */
export function mergeCollection(overview: Overview | undefined, collection: Collection): Overview | undefined {
  if (!overview) return overview
  const index = overview.collections.findIndex(existing => existing.id === collection.id)
  if (index === -1) return { ...overview, collections: [...overview.collections, collection] }
  const current = overview.collections[index]
  if (current.revision > collection.revision) return overview
  const collections = overview.collections.slice()
  collections[index] = collection
  return { ...overview, collections }
}

export function mergeDetails(overview: Overview | undefined, details: ResourceDetails): Overview | undefined {
  if (!overview) return overview
  const index = overview.details.findIndex(existing => existing.resourceId === details.resourceId)
  if (index !== -1 && overview.details[index].revision > details.revision) return overview
  const next = overview.details.slice()
  if (index === -1) next.push(details)
  else next[index] = details
  return { ...overview, details: next }
}

// ---- Labels and messages ----

export const hintLabels: Record<HintReason, string> = {
  same_title_and_host: 'Same title on the same site',
  similar_address: 'Nearly the same address',
  same_file_name: 'Same file name',
}

export const topicStateLabels: Record<string, string> = {
  curious: 'Curious', queued: 'Queued', exploring: 'Exploring', in_progress: 'In progress',
  completed: 'Completed', revisit_later: 'Revisit later',
}

export function libraryMessage(error: LibraryError): string {
  if (error.code === 'conflict') return 'This changed elsewhere or is archived. The latest version is loading.'
  if (error.code === 'not_found') return 'This item no longer exists.'
  if (error.code === 'validation') {
    switch (error.field) {
      case 'title': return `Collection titles need 1 to ${libraryLimits.collectionTitleChars} characters.`
      case 'description': return `Descriptions can be up to ${libraryLimits.collectionDescriptionChars.toLocaleString('en-US')} characters.`
      case 'estimatedMinutes': return 'Enter minutes between 1 and 100,000, for example 45 or 1:30.'
      case 'resumePosition': case 'positionLabel':
        return `Use one line of up to ${libraryLimits.positionChars} characters, like 12:30 or page 42.`
      case 'body': return `Annotations need 1 to ${libraryLimits.annotationChars.toLocaleString('en-US')} characters.`
      case 'annotations': return 'This resource has the maximum number of annotations.'
      case 'topicId': return 'That learning topic is archived or no longer exists.'
      case 'noteId': return 'That note is archived or no longer exists.'
      case 'ids': case 'resourceIds': return 'The order changed elsewhere. The latest order is loading.'
    }
  }
  return errorMessage(error)
}

export function formatWhen(instant: number): string {
  return new Date(instant).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
}

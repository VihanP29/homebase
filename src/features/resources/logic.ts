// Owner: Agent J (M3). Pure Library logic: filters, sorting, search, labels,
// cache merges and messages. No I/O, so it is unit-tested directly.
import { errorMessage } from '../../components/ui'
import { formatBytes } from '../capture/logic'
import type { ResourceError } from './client'
import type { ContentType, Library, ReadingStatus, Resource } from './contracts'

export const typeLabels: Record<ContentType, string> = {
  article: 'Article', video: 'Video', website: 'Website', pdf: 'PDF', image: 'Image', file: 'File',
  documentation: 'Documentation', repository: 'Repository', podcast: 'Podcast', course: 'Course', book: 'Book',
  other: 'Other',
}

export const statusLabels: Record<ReadingStatus, string> = {
  unread: 'To read', in_progress: 'In progress', done: 'Done',
}

/** Library tabs (reference mock): each groups related content types. */
export const typeGroups = [
  { id: 'all', label: 'All', types: null },
  { id: 'articles', label: 'Articles', types: ['article', 'documentation'] },
  { id: 'videos', label: 'Videos', types: ['video', 'podcast', 'course'] },
  { id: 'websites', label: 'Websites', types: ['website', 'repository'] },
  { id: 'books', label: 'Books', types: ['book'] },
  { id: 'files', label: 'Files', types: ['pdf', 'image', 'file'] },
  { id: 'other', label: 'Other', types: ['other'] },
] as const satisfies readonly { id: string; label: string; types: readonly ContentType[] | null }[]
export type TypeGroup = typeof typeGroups[number]['id']

export type LibrarySort = 'recent' | 'title' | 'opened'
export type LibraryFilter = {
  group: TypeGroup
  /** A project id, or null for every project. */
  projectId: string | null
  favorites: boolean
  status: ReadingStatus | 'any'
  query: string
  archived: boolean
  sort: LibrarySort
}

export const defaultFilter: LibraryFilter = {
  group: 'all', projectId: null, favorites: false, status: 'any', query: '', archived: false, sort: 'recent',
}

export function inGroup(resource: Resource, group: TypeGroup): boolean {
  const types = typeGroups.find(candidate => candidate.id === group)?.types
  return !types || (types as readonly ContentType[]).includes(resource.contentType)
}

/** Every word must appear in the title, host, URL, notes, file name or a tag. */
export function matchesQuery(resource: Resource, query: string): boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length === 0) return true
  const haystack = [
    resource.title, resource.host ?? '', resource.url ?? '', resource.notes, resource.attachment?.name ?? '',
    typeLabels[resource.contentType], ...resource.tags.map(tag => tag.name),
  ].join('\n').toLowerCase()
  return words.every(word => haystack.includes(word))
}

export function sortResources(resources: Resource[], sort: LibrarySort): Resource[] {
  const sorted = resources.slice()
  if (sort === 'title') sorted.sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }) || a.id.localeCompare(b.id))
  else if (sort === 'opened') sorted.sort((a, b) => (b.lastOpenedAt ?? -1) - (a.lastOpenedAt ?? -1) || b.updatedAt - a.updatedAt)
  else sorted.sort((a, b) => b.updatedAt - a.updatedAt || a.id.localeCompare(b.id))
  return sorted
}

export function filterResources(resources: Resource[], filter: LibraryFilter): Resource[] {
  return sortResources(resources.filter(resource =>
    (resource.archivedAt !== null) === filter.archived
    && inGroup(resource, filter.group)
    && (filter.projectId === null || resource.projectIds.includes(filter.projectId))
    && (!filter.favorites || resource.favorite)
    && (filter.status === 'any' || resource.readingStatus === filter.status)
    && matchesQuery(resource, filter.query)), filter.sort)
}

/** Count per tab for the current non-type filters. */
export function groupCounts(resources: Resource[], filter: LibraryFilter): Record<TypeGroup, number> {
  const base = filterResources(resources, { ...filter, group: 'all' })
  return Object.fromEntries(typeGroups.map(group => [group.id, base.filter(r => inGroup(r, group.id)).length])) as Record<TypeGroup, number>
}

export const activeFilterCount = (filter: LibraryFilter) =>
  (filter.projectId ? 1 : 0) + (filter.favorites ? 1 : 0) + (filter.status !== 'any' ? 1 : 0)

/** Active resources for the picker, best title matches first. */
export function pickerResults(resources: Resource[], query: string, exclude: readonly string[] = [], limit = 20): Resource[] {
  const lowered = query.trim().toLowerCase()
  return resources
    .filter(resource => resource.archivedAt === null && !exclude.includes(resource.id) && matchesQuery(resource, query))
    .sort((a, b) => {
      const rank = (r: Resource) => (lowered && r.title.toLowerCase().startsWith(lowered) ? 0 : 1)
      return rank(a) - rank(b) || b.updatedAt - a.updatedAt
    })
    .slice(0, limit)
}

/** A quick client check before the native one; Rust is authoritative. */
export function looksLikeUrl(value: string): boolean {
  const trimmed = value.trim()
  return /^https?:\/\/[^\s/?#@]+(?:[/?#]\S*)?$/i.test(trimmed) && trimmed.length <= 2048
}

export function subtitle(resource: Resource): string {
  if (resource.kind === 'link') return resource.host ?? resource.url ?? ''
  const file = resource.attachment
  return file ? `${file.name} · ${formatBytes(file.byteSize)}` : 'File'
}

export const projectName = (library: Library | undefined, id: string) =>
  library?.projects.find(project => project.id === id)?.name ?? 'Unknown project'

/** Merge a confirmed resource. Opening keeps the revision, so ties win. */
export function mergeResource(library: Library | undefined, resource: Resource): Library | undefined {
  if (!library) return library
  const index = library.resources.findIndex(existing => existing.id === resource.id)
  if (index === -1) return { ...library, resources: [resource, ...library.resources] }
  if (library.resources[index].revision > resource.revision) return library
  const resources = library.resources.slice()
  resources[index] = resource
  return { ...library, resources }
}

export function resourceMessage(error: ResourceError): string {
  if (error.code === 'conflict' && error.field === 'url') return 'Another resource in your Library already uses this URL.'
  if (error.code === 'conflict') return 'This resource changed elsewhere or is archived. The latest version is loading.'
  if (error.code === 'validation') {
    switch (error.field) {
      case 'url': return 'Enter a full web address starting with http:// or https://.'
      case 'title': return `Titles need 1 to 300 characters.`
      case 'notes': return 'Notes can be up to 20,000 characters.'
      case 'tags': return 'Use up to 20 tags of at most 60 characters, without commas.'
      case 'file': return 'Choose a file between 1 byte and 25 MB.'
      case 'projectId': return 'That project is archived or no longer exists.'
      case 'itemId': return 'Only captures with a link or a file can become resources.'
      case 'attachmentId': return 'That file is no longer available. Choose it again.'
    }
  }
  return errorMessage(error)
}

export function parseTags(value: string): string[] {
  const seen = new Set<string>()
  const tags: string[] = []
  for (const part of value.split(',')) {
    const name = part.trim().replace(/\s+/g, ' ')
    if (name && !seen.has(name.toLowerCase())) { seen.add(name.toLowerCase()); tags.push(name) }
  }
  return tags
}

export function formatDay(instant: number): string {
  return new Date(instant).toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
}

/** A small glyph per content type (decorative; the type is also shown as text). */
export function iconFor(type: ContentType): string {
  switch (type) {
    case 'video': case 'course': return '▶'
    case 'podcast': return '♪'
    case 'pdf': case 'book': return '❏'
    case 'image': return '▣'
    case 'file': return '▤'
    case 'repository': return '⌥'
    case 'website': return '◍'
    default: return '≡'
  }
}

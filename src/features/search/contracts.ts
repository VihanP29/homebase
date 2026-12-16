// Search wire contract (owner: Agent D). Mirrors `homebase::search` in Rust.
import { command } from '../../lib/native'
import { isId, object } from '../../lib/contracts'

/** Matches `search::MAX_QUERY_CHARS` (Unicode scalar values). */
export const maxQueryChars = 200
export const defaultLimit = 20

export type Segment = { text: string; highlight: boolean }
export type SearchResult = {
  /** Registry value (`task`, later `note`, `inbox_item`). */
  entityType: string
  /** Route parameter for the entity's workspace. */
  entityId: string
  title: string
  titleSegments: Segment[]
  /** Body excerpt around a match; always null for private documents. */
  snippet: Segment[] | null
}
export type SearchRequest = { query: string; limit?: number }

const entityTypePattern = /^[a-z][a-z_]{0,31}$/

export function isSegment(value: unknown): value is Segment {
  return object(value) && Object.keys(value).length === 2
    && typeof value.text === 'string' && typeof value.highlight === 'boolean'
}

const isSegments = (value: unknown): value is Segment[] => Array.isArray(value) && value.every(isSegment)

export function isSearchResult(value: unknown): value is SearchResult {
  return object(value) && Object.keys(value).length === 5
    && typeof value.entityType === 'string' && entityTypePattern.test(value.entityType)
    && isId(value.entityId) && typeof value.title === 'string'
    && isSegments(value.titleSegments) && (value.snippet === null || isSegments(value.snippet))
}

export const isSearchResults = (value: unknown): value is SearchResult[] =>
  Array.isArray(value) && value.every(isSearchResult)

/** Prepares user text for the native command: bounded length, nothing else. Rust tokenizes. */
export function boundedQuery(text: string): string {
  const characters = Array.from(text.trim())
  return characters.length > maxQueryChars ? characters.slice(0, maxQueryChars).join('') : characters.join('')
}

/** True when the text has a letter or digit, i.e. Rust would produce a term. */
export const hasTerms = (text: string) => /[\p{Alphabetic}\p{N}]/u.test(text)

export const searchClient = {
  search: (request: SearchRequest) => command<SearchResult[]>('search', { request }, isSearchResults),
}

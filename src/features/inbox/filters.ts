// Owner: Agent B. Inbox view logic: filters by state, source, capture date and
// tag, plus display helpers. Pure functions shared by the workspace and tests.
import type { InboxItem, ItemState, Source } from '../capture/contracts'

export type InboxFilter = {
  state: ItemState
  source: Source | 'all'
  tagId: string | 'all'
  /** Local calendar dates (YYYY-MM-DD), inclusive. Empty means unbounded. */
  from: string
  to: string
}

export const defaultFilter: InboxFilter = { state: 'inbox', source: 'all', tagId: 'all', from: '', to: '' }

export const sourceLabels: Record<Source, string> = {
  quick_capture: 'Quick Capture', inbox: 'Inbox', widget: 'Home widget', paste: 'Paste', drop: 'Drop', file_import: 'File import',
}

export const stateLabels: Record<ItemState, string> = { inbox: 'Inbox', converted: 'Converted', archived: 'Archived' }

/** Local calendar date of an instant, in the user's time zone. */
export function localDay(instant: number): string {
  const date = new Date(instant)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function filterItems(items: InboxItem[], filter: InboxFilter): InboxItem[] {
  return items.filter(item => item.state === filter.state
    && (filter.source === 'all' || item.source === filter.source)
    && (filter.tagId === 'all' || item.tags.some(tag => tag.id === filter.tagId))
    && (!filter.from || localDay(item.capturedAt) >= filter.from)
    && (!filter.to || localDay(item.capturedAt) <= filter.to))
}

export function countByState(items: InboxItem[]): Record<ItemState, number> {
  const counts: Record<ItemState, number> = { inbox: 0, converted: 0, archived: 0 }
  for (const item of items) counts[item.state] += 1
  return counts
}

export const activeFilterCount = (filter: InboxFilter) =>
  [filter.source !== 'all', filter.tagId !== 'all', filter.from !== '', filter.to !== ''].filter(Boolean).length

export type ItemKind = 'link' | 'image' | 'file' | 'text'

export function itemKind(item: InboxItem): ItemKind {
  if (item.attachment) return item.attachment.mimeType.startsWith('image/') ? 'image' : 'file'
  if (item.url) return 'link'
  return 'text'
}

export const kindGlyph: Record<ItemKind, string> = { link: '↗', image: '▣', file: '▤', text: '✎' }
export const kindLabel: Record<ItemKind, string> = { link: 'Link', image: 'Image', file: 'File', text: 'Note text' }

/** The row title: first line of text, then the link's host and path, then the file name. */
export function itemTitle(item: InboxItem): string {
  const line = item.text?.split('\n').map(part => part.trim()).find(Boolean)
  if (line) return line
  if (item.url) {
    const match = /^https?:\/\/([^/?#]+)([^?#]*)/i.exec(item.url)
    return match ? `${match[1]}${match[2] === '/' ? '' : match[2]}` : item.url
  }
  return item.attachment?.name ?? 'Capture'
}

/** Host of a captured URL for metadata lines (no network lookup). */
export function urlHost(url: string | null): string | null {
  if (!url) return null
  return /^https?:\/\/([^/?#:]+)/i.exec(url)?.[1]?.toLowerCase() ?? null
}

export function relativeTime(instant: number, now: number): string {
  const minutes = Math.floor((now - instant) / 60_000)
  if (minutes < 1) return 'Just now'
  if (minutes < 60) return `${minutes} min ago`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} hr ago`
  const today = localDay(now)
  const yesterday = localDay(new Date(new Date(now).getFullYear(), new Date(now).getMonth(), new Date(now).getDate() - 1).getTime())
  const day = localDay(instant)
  if (day === yesterday) return 'Yesterday'
  if (day === today) return `${hours} hr ago`
  return new Date(instant).toLocaleDateString(undefined, { month: 'short', day: 'numeric',
    ...(day.slice(0, 4) !== today.slice(0, 4) ? { year: 'numeric' } : {}) })
}

/** Keeps only selected ids that are still visible, so bulk actions never touch hidden items. */
export function visibleSelection(selected: ReadonlySet<string>, visible: InboxItem[]): InboxItem[] {
  return visible.filter(item => selected.has(item.id))
}

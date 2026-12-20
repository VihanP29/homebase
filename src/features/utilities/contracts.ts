import { isAttachment, type Attachment } from '../capture/contracts'
import { isId, isInstant, isLocalDate, isRevision, object } from '../../lib/contracts'

export const countdownKinds = ['event', 'birthday', 'travel'] as const
export type CountdownKind = typeof countdownKinds[number]
export type CountdownFields = {
  title: string; kind: CountdownKind; date: string; time: string | null
  timezone: string; repeatsYearly: boolean; notes: string
}
export type Revisioned = { id: string; expectedRevision: number }
export type Order = { ids: string[]; expectedIds: string[] }
type Stored = { id: string; createdAt: number; updatedAt: number; revision: number }
export type Countdown = Stored & CountdownFields & {
  archivedAt: number | null
  next: { date: string; at: number; daysAway: number; passed: boolean; years: number | null }
}
export type Photo = Stored & { attachment: Attachment; caption: string; sortOrder: number }
export type QuickLink = Stored & { title: string; url: string; sortOrder: number }
export type NewLink = { id: string; title: string; url: string }
export type Overview = { countdowns: Countdown[]; photos: Photo[]; links: QuickLink[] }
export type BoardShortcut = { id: string; title: string; parentTitle: string | null }

function stored(row: Record<string, unknown>) {
  return isId(row.id) && isInstant(row.createdAt) && isInstant(row.updatedAt) && isRevision(row.revision)
}

export function isCountdown(value: unknown): value is Countdown {
  if (!object(value) || !stored(value) || !object(value.next)) return false
  const { next } = value
  return typeof value.title === 'string' && countdownKinds.some(kind => value.kind === kind)
    && isLocalDate(value.date) && (value.time === null || typeof value.time === 'string')
    && typeof value.timezone === 'string' && typeof value.repeatsYearly === 'boolean'
    && typeof value.notes === 'string' && (value.archivedAt === null || isInstant(value.archivedAt))
    && isLocalDate(next.date) && isInstant(next.at) && Number.isSafeInteger(next.daysAway)
    && typeof next.passed === 'boolean' && (next.years === null || Number.isSafeInteger(next.years))
}

export const isPhoto = (value: unknown): value is Photo =>
  object(value) && stored(value) && isAttachment(value.attachment)
  && typeof value.caption === 'string' && Number.isSafeInteger(value.sortOrder)

export const isQuickLink = (value: unknown): value is QuickLink =>
  object(value) && stored(value) && typeof value.title === 'string'
  && typeof value.url === 'string' && /^https?:\/\//.test(value.url)
  && Array.from(value.url).length <= 2048 && Number.isSafeInteger(value.sortOrder)

export const isQuickLinks = (value: unknown): value is QuickLink[] =>
  Array.isArray(value) && value.every(isQuickLink)

export const isOverview = (value: unknown): value is Overview =>
  object(value) && Array.isArray(value.countdowns) && value.countdowns.every(isCountdown)
  && Array.isArray(value.photos) && value.photos.every(isPhoto) && isQuickLinks(value.links)

export const isBoardShortcuts = (value: unknown): value is BoardShortcut[] =>
  Array.isArray(value) && value.every(board => object(board) && isId(board.id)
    && typeof board.title === 'string' && (board.parentTitle === null || typeof board.parentTitle === 'string'))

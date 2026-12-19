// Owner: Agent O (M5). Wire contracts for journal entries, templates, links,
// in-page search, the day activity summary and the widget status. Mirrors
// `src-tauri/src/journal`. Entries are private by default; the widget status
// carries counts and dates only, never entry text.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isLocalDate } from '../../lib/time'
import { isAttachment, isTag, type Attachment, type Tag } from '../capture/contracts'

export const entryTypes = ['daily', 'quick', 'reflection', 'weekly', 'memory', 'project', 'learning'] as const
export type EntryType = typeof entryTypes[number]
export const privacies = ['private', 'standard'] as const
export type JournalPrivacy = typeof privacies[number]
export const targetTypes = ['task', 'project', 'milestone', 'learning_topic', 'resource', 'calendar_event', 'goal'] as const
export type TargetType = typeof targetTypes[number]
export type Scale = 1 | 2 | 3 | 4 | 5
export type MatchField = 'title' | 'body' | 'tags'

export type EntryLink = {
  id: string; targetType: TargetType; targetId: string; title: string; archived: boolean
  /** A milestone's project id, or a calendar event's start date. */
  context: string | null
}
export type Entry = {
  id: string; localDate: string; entryType: EntryType; title: string | null; body: string
  mood: Scale | null; energy: Scale | null; privacy: JournalPrivacy; allowRediscovery: boolean
  tags: Tag[]; attachments: Attachment[]; links: EntryLink[]
  createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type EntrySummary = {
  id: string; localDate: string; entryType: EntryType; title: string | null; excerpt: string
  mood: Scale | null; energy: Scale | null; privacy: JournalPrivacy; allowRediscovery: boolean
  tags: Tag[]; attachmentCount: number; linkCount: number
  createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type DayCount = { date: string; count: number }
export type JournalMonth = { month: string; days: DayCount[]; entries: EntrySummary[]; tags: Tag[] }
export type SearchHit = { entry: EntrySummary; matched: MatchField[]; snippet: string }
/** The Home widget's only data. */
export type JournalStatus = { date: string; todayCount: number; lastEntryDate: string | null; totalCount: number }
export type Template = {
  id: string; name: string; entryType: EntryType; body: string; createdAt: number; updatedAt: number; revision: number
}
export type LinkTarget = { targetType: TargetType; targetId: string; title: string; context: string | null }
export type ActivityLine = { eventType: string; occurredAt: number; time: string; text: string }
export type DayActivity = { date: string; lines: ActivityLine[]; markdown: string }

export type LinkInput = { targetType: TargetType; targetId: string }
export type EntryFields = {
  localDate: string; entryType: EntryType; title: string | null; body: string
  mood: Scale | null; energy: Scale | null; privacy: JournalPrivacy; allowRediscovery: boolean
  tags: string[]; attachmentIds: string[]; links: LinkInput[]
}
export type NewEntry = Partial<EntryFields> & { id: string; localDate: string }
export type EntryEdit = EntryFields & { id: string; expectedRevision: number }
export type ArchiveChange = { id: string; expectedRevision: number; archived: boolean }
/** `confirmed` must be true: permanent delete is always explicit. */
export type DeleteRequest = { id: string; expectedRevision: number; confirmed: true }
export type CreateResult = { entry: Entry; created: boolean }
export type DeleteResult = { id: string; deleted: boolean }
export type MonthQuery = { month: string; includeArchived?: boolean }
export type SearchQuery = { query: string; includeArchived?: boolean }
export type DayActivityQuery = { date: string; timeZone: string }
export type LinkTargetQuery = { query?: string; targetType?: TargetType }
export type NewTemplate = { id: string; name: string; entryType?: EntryType; body?: string }
export type TemplateEdit = { id: string; expectedRevision: number; name: string; entryType: EntryType; body: string }
export type TemplateDelete = { id: string; expectedRevision: number; confirmed: true }

/** Matches the Rust limits. */
export const journalLimits = {
  titleChars: 200, bodyChars: 200_000, attachments: 20, links: 50, queryChars: 200,
  templateNameChars: 80, templateBodyChars: 20_000, tags: 20,
} as const

const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'
const isCount = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const oneOf = <T extends string>(values: readonly T[]) => (value: unknown): value is T =>
  values.some(entry => entry === value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)
const isTitle = (value: unknown): value is string => isString(value) && value.trim().length > 0

export const isEntryType = oneOf(entryTypes)
export const isPrivacy = oneOf(privacies)
export const isTargetType = oneOf(targetTypes)
const isMatchField = oneOf<MatchField>(['title', 'body', 'tags'])
export const isScale = (value: unknown): value is Scale =>
  typeof value === 'number' && Number.isInteger(value) && value >= 1 && value <= 5

export function isEntryLink(value: unknown): value is EntryLink {
  return object(value) && keys(value, 6) && isId(value.id) && isTargetType(value.targetType) && isId(value.targetId)
    && isString(value.title) && isBool(value.archived) && nullable(isString)(value.context)
}

export function isEntry(value: unknown): value is Entry {
  return object(value) && keys(value, 16) && isId(value.id) && isLocalDate(value.localDate)
    && isEntryType(value.entryType) && nullable(isTitle)(value.title) && isString(value.body)
    && nullable(isScale)(value.mood) && nullable(isScale)(value.energy) && isPrivacy(value.privacy)
    && isBool(value.allowRediscovery) && arrayOf(isTag)(value.tags) && arrayOf(isAttachment)(value.attachments)
    && arrayOf(isEntryLink)(value.links) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
}

export function isEntrySummary(value: unknown): value is EntrySummary {
  return object(value) && keys(value, 16) && isId(value.id) && isLocalDate(value.localDate)
    && isEntryType(value.entryType) && nullable(isTitle)(value.title) && isString(value.excerpt)
    && nullable(isScale)(value.mood) && nullable(isScale)(value.energy) && isPrivacy(value.privacy)
    && isBool(value.allowRediscovery) && arrayOf(isTag)(value.tags) && isCount(value.attachmentCount)
    && isCount(value.linkCount) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
}

export function isDayCount(value: unknown): value is DayCount {
  return object(value) && keys(value, 2) && isLocalDate(value.date) && isCount(value.count) && value.count > 0
}

export function isJournalMonth(value: unknown): value is JournalMonth {
  return object(value) && keys(value, 4) && isString(value.month) && /^\d{4}-\d{2}$/.test(value.month)
    && arrayOf(isDayCount)(value.days) && arrayOf(isEntrySummary)(value.entries) && arrayOf(isTag)(value.tags)
    // Every entry belongs to the requested month.
    && value.entries.every(entry => entry.localDate.startsWith(value.month as string))
}

export function isSearchHit(value: unknown): value is SearchHit {
  return object(value) && keys(value, 3) && isEntrySummary(value.entry)
    && arrayOf(isMatchField)(value.matched) && value.matched.length > 0 && isString(value.snippet)
}
export const isSearchHits = arrayOf(isSearchHit)

export function isJournalStatus(value: unknown): value is JournalStatus {
  return object(value) && keys(value, 4) && isLocalDate(value.date) && isCount(value.todayCount)
    && nullable(isLocalDate)(value.lastEntryDate) && isCount(value.totalCount)
}

export function isTemplate(value: unknown): value is Template {
  return object(value) && keys(value, 7) && isId(value.id) && isTitle(value.name) && isEntryType(value.entryType)
    && isString(value.body) && isInstant(value.createdAt) && isInstant(value.updatedAt) && isRevision(value.revision)
}
export const isTemplates = arrayOf(isTemplate)

export function isLinkTarget(value: unknown): value is LinkTarget {
  return object(value) && keys(value, 4) && isTargetType(value.targetType) && isId(value.targetId)
    && isString(value.title) && nullable(isString)(value.context)
}
export const isLinkTargets = arrayOf(isLinkTarget)

export function isActivityLine(value: unknown): value is ActivityLine {
  return object(value) && keys(value, 4) && isString(value.eventType) && isInstant(value.occurredAt)
    && isString(value.time) && /^\d{2}:\d{2}$/.test(value.time) && isString(value.text)
}

export function isDayActivity(value: unknown): value is DayActivity {
  return object(value) && keys(value, 3) && isLocalDate(value.date) && arrayOf(isActivityLine)(value.lines)
    && isString(value.markdown) && (value.lines.length === 0) === (value.markdown === '')
}

export function isCreateResult(value: unknown): value is CreateResult {
  return object(value) && keys(value, 2) && isEntry(value.entry) && isBool(value.created)
}

export function isDeleteResult(value: unknown): value is DeleteResult {
  return object(value) && keys(value, 2) && isId(value.id) && isBool(value.deleted)
}

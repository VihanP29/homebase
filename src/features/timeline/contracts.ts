// Owner: Agent P (M5). Wire contracts for the activity timeline, manual
// entries, the per-kind recording policy, the heatmap and exports. Mirrors
// `src-tauri/src/timeline`. Private entities only ever carry a generic title.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isLocalDate, isWallTime } from '../../lib/time'

export const groups = [
  'tasks', 'projects', 'learning', 'resources', 'explore', 'journal', 'planner', 'reviews', 'goals', 'inbox', 'manual', 'other',
] as const
export type Group = typeof groups[number]
export type Privacy = 'private' | 'standard'
export type Source = 'event' | 'manual'
export type TargetState = 'live' | 'archived' | 'deleted'
export type ExportFormat = 'json' | 'csv'

export type Ref = { id: string; name: string }
/** `type` is an entity type the UI maps to a route; `planner_day` carries a date. */
export type Target = { type: string; id: string }

export type Entry = {
  id: string; localDate: string; localTime: string | null; title: string; note: string
  areaId: string | null; privacy: Privacy; createdAt: number; updatedAt: number; revision: number
}

export type TimelineItem = {
  id: string; source: Source; eventType: string; group: Group; label: string; title: string
  occurredAt: number | null; localDate: string; localTime: string | null
  entityType: string | null; entityId: string | null; target: Target | null; state: TargetState
  private: boolean; hiddenAt: number | null
  project: Ref | null; topic: Ref | null; area: Ref | null
  /** The manual entry for editing; null when redacted or for events. */
  entry: Entry | null
}
export type Day = { date: string; items: TimelineItem[] }
export type GroupCount = { group: Group; count: number }
export type FilterOptions = { projects: Ref[]; topics: Ref[]; areas: Ref[] }
export type TimelineView = {
  from: string; to: string; days: Day[]; total: number; truncated: boolean
  counts: GroupCount[]; hiddenCount: number; options: FilterOptions
}

export type TimelineQuery = {
  from: string; to: string; timeZone: string; groups?: Group[]
  projectId?: string | null; topicId?: string | null; areaId?: string | null
  search?: string | null; includeHidden?: boolean
  /** Defaults to true on the native side; only the Timeline page sends false. */
  redact?: boolean
}

export type HeatmapQuery = { from: string; to: string; timeZone: string }
export type HeatmapDay = { date: string; count: number }
export type HeatmapView = { from: string; to: string; days: HeatmapDay[]; max: number }

export type KindPolicy = { eventType: string; group: Group; label: string; recording: boolean }
export type TimelineSettings = { recordActivity: boolean; kinds: KindPolicy[]; revision: number }
export type PolicyUpdate = { expectedRevision: number; kinds: { eventType: string; recording: boolean }[] }

export type NewEntry = {
  id: string; localDate: string; localTime?: string | null; title: string; note?: string
  areaId?: string | null; privacy?: Privacy
}
export type EntryEdit = {
  id: string; expectedRevision: number; localDate: string; localTime: string | null; title: string
  note: string; areaId: string | null; privacy: Privacy
}
export type EntryDelete = { id: string; expectedRevision: number; confirmed: true }
export type EntryResult = { entry: Entry; created: boolean }
export type EventHidden = { id: string; hidden: boolean }
export type EventDelete = { id: string; confirmed: true }

export type ExportRequest = {
  from: string; to: string; timeZone: string; format: ExportFormat
  groups?: Group[]; includeHidden?: boolean; confirmed: true
}
export type ExportResult = { text: string; format: ExportFormat; count: number; fileName: string }

/** Matches the Rust limits. */
export const timelineLimits = { titleChars: 200, noteChars: 5000, searchChars: 200, rangeDays: 3660, heatmapDays: 371 } as const

// ---- Guards ----

const exact = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isText = (value: unknown): value is string => typeof value === 'string'
const isCount = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export const isGroup = (value: unknown): value is Group => groups.some(group => group === value)
const isPrivacy = (value: unknown): value is Privacy => value === 'private' || value === 'standard'
const isState = (value: unknown): value is TargetState => value === 'live' || value === 'archived' || value === 'deleted'
const isFormat = (value: unknown): value is ExportFormat => value === 'json' || value === 'csv'
const isTitle = (value: unknown): value is string => isText(value) && value.trim().length > 0 && value.length <= 400

export const isRef = (value: unknown): value is Ref =>
  object(value) && exact(value, 2) && isId(value.id) && isText(value.name)
const isTarget = (value: unknown): value is Target =>
  object(value) && exact(value, 2) && isText(value.type) && value.type.length > 0 && isText(value.id) && value.id.length > 0

export function isEntry(value: unknown): value is Entry {
  return object(value) && exact(value, 10) && isId(value.id) && isLocalDate(value.localDate)
    && nullable(isWallTime)(value.localTime) && isTitle(value.title) && isText(value.note)
    && nullable(isId)(value.areaId) && isPrivacy(value.privacy) && isInstant(value.createdAt)
    && isInstant(value.updatedAt) && isRevision(value.revision)
}

export function isTimelineItem(value: unknown): value is TimelineItem {
  if (!(object(value) && exact(value, 19) && isId(value.id) && isGroup(value.group) && isText(value.eventType)
    && isText(value.label) && isTitle(value.title) && nullable(isInstant)(value.occurredAt)
    && isLocalDate(value.localDate) && nullable(isWallTime)(value.localTime)
    && nullable(isText)(value.entityType) && nullable(isId)(value.entityId) && nullable(isTarget)(value.target)
    && isState(value.state) && typeof value.private === 'boolean' && nullable(isInstant)(value.hiddenAt)
    && nullable(isRef)(value.project) && nullable(isRef)(value.topic) && nullable(isRef)(value.area)
    && nullable(isEntry)(value.entry))) return false
  if (value.source === 'event') return value.entry === null && value.entityId !== null && value.occurredAt !== null
  if (value.source === 'manual') return value.group === 'manual' && value.entityId === null && value.target === null
    && (value.entry === null || value.entry.id === value.id) && (value.entry !== null || value.private)
  return false
}

const isDay = (value: unknown): value is Day =>
  object(value) && exact(value, 2) && isLocalDate(value.date) && Array.isArray(value.items) && value.items.length > 0
  && value.items.every(item => isTimelineItem(item) && item.localDate === value.date)
const isGroupCount = (value: unknown): value is GroupCount =>
  object(value) && exact(value, 2) && isGroup(value.group) && isCount(value.count)

export function isTimelineView(value: unknown): value is TimelineView {
  return object(value) && exact(value, 8) && isLocalDate(value.from) && isLocalDate(value.to)
    && arrayOf(isDay)(value.days) && isCount(value.total) && typeof value.truncated === 'boolean'
    && arrayOf(isGroupCount)(value.counts) && isCount(value.hiddenCount)
    && object(value.options) && exact(value.options, 3) && arrayOf(isRef)(value.options.projects)
    && arrayOf(isRef)(value.options.topics) && arrayOf(isRef)(value.options.areas)
}

export function isHeatmapView(value: unknown): value is HeatmapView {
  return object(value) && exact(value, 4) && isLocalDate(value.from) && isLocalDate(value.to) && isCount(value.max)
    && arrayOf((day: unknown): day is HeatmapDay =>
      object(day) && exact(day, 2) && isLocalDate(day.date) && isCount(day.count) && day.count > 0)(value.days)
}

const isKindPolicy = (value: unknown): value is KindPolicy =>
  object(value) && exact(value, 4) && isText(value.eventType) && value.eventType.length > 0 && isGroup(value.group)
  && isText(value.label) && typeof value.recording === 'boolean'

export const isTimelineSettings = (value: unknown): value is TimelineSettings =>
  object(value) && exact(value, 3) && typeof value.recordActivity === 'boolean'
  && arrayOf(isKindPolicy)(value.kinds) && isRevision(value.revision)

export const isEntryResult = (value: unknown): value is EntryResult =>
  object(value) && exact(value, 2) && isEntry(value.entry) && typeof value.created === 'boolean'

export const isExportResult = (value: unknown): value is ExportResult =>
  object(value) && exact(value, 4) && isText(value.text) && isFormat(value.format) && isCount(value.count)
  && isText(value.fileName) && value.fileName.endsWith(`.${value.format}`)

export const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'

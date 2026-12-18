// Owner: Agent L (M4). Wire contracts for Explore items, intentional
// conversions and Inbox-to-Explore conversion. Mirrors `src-tauri/src/explore`.
// Explore has no due dates: no type here carries a deadline.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isAttachment, isTag, type Attachment, type Tag } from '../capture/contracts'

export const categories = [
  'movie_tv', 'book', 'podcast', 'video', 'article', 'restaurant', 'place', 'travel', 'hobby',
  'recipe', 'interest', 'startup_idea', 'question', 'inspiration', 'try',
] as const
export type Category = typeof categories[number]
export const settings = ['indoor', 'outdoor', 'either'] as const
export type Setting = typeof settings[number]
export const media = ['digital', 'physical', 'either'] as const
export type Medium = typeof media[number]
export const energies = ['low', 'medium', 'high'] as const
export type Energy = typeof energies[number]
export type ExploreState = 'saved' | 'experienced'
export type TargetType = 'task' | 'project'
/** 0 free, 1 low, 2 medium, 3 high. */
export type CostLevel = 0 | 1 | 2 | 3
export type InterestLevel = 1 | 2 | 3 | 4 | 5

export type Conversion = {
  id: string; targetType: TargetType; taskId: string | null; projectId: string | null; convertedAt: number
}

export type ExploreItem = {
  id: string; title: string; category: Category; description: string
  url: string | null; host: string | null; resourceId: string | null; image: Attachment | null
  estimatedMinutes: number | null; costLevel: CostLevel | null; location: string | null
  interestLevel: InterestLevel | null; setting: Setting | null; medium: Medium | null; energy: Energy | null
  state: ExploreState; experiencedAt: number | null; timesExperienced: number
  bookmarkedAt: number | null; lastViewedAt: number | null
  tags: Tag[]; conversions: Conversion[]; sourceInboxItemId: string | null
  createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type ConvertedCapture = { itemId: string; exploreItemId: string | null; convertedAt: number }
export type ExploreOverview = { items: ExploreItem[]; tags: Tag[]; inboxConversions: ConvertedCapture[] }

/** Optional properties shared by create and edit. */
export type ExploreProperties = {
  description?: string; url?: string | null; imageAttachmentId?: string | null
  estimatedMinutes?: number | null; costLevel?: CostLevel | null; location?: string | null
  interestLevel?: InterestLevel | null; setting?: Setting | null; medium?: Medium | null; energy?: Energy | null
  tags?: string[]
}
export type NewExploreItem = ExploreProperties & {
  id: string; title: string; category: Category
  /** Link an existing Library resource. */
  resourceId?: string
  /** Also keep the link in the Library under this client id (reuses an existing resource). */
  libraryResourceId?: string
}
export type ExploreEdit = Required<ExploreProperties> & {
  id: string; expectedRevision: number; title: string; category: Category; resourceId: string | null
}
export type BookmarkChange = { id: string; expectedRevision: number; bookmarked: boolean }
export type StateChange = { id: string; expectedRevision: number; state: ExploreState }
export type ArchiveChange = { id: string; expectedRevision: number; archived: boolean }
export type LibrarySave = { id: string; expectedRevision: number; resourceId: string }
export type ConvertTarget =
  | { type: 'task'; taskId: string; listId?: string }
  | { type: 'project'; projectId: string; boardId: string; status?: 'active' | 'planned' | 'someday' }
/** `confirmed` must be true: conversion is always an explicit choice. */
export type ConvertExplore = { id: string; operationId: string; confirmed: true; target: ConvertTarget }
export type InboxToExplore = { itemId: string; operationId: string; category: Category; title?: string }

export type CreateResult = { item: ExploreItem; created: boolean; libraryDuplicate: boolean }
export type SaveResult = { item: ExploreItem; resourceCreated: boolean; duplicate: boolean }
export type ConversionResult = { item: ExploreItem; conversion: Conversion; created: boolean }
export type ExploreInboxConversion = {
  itemId: string; operationId: string; exploreItemId: string | null; convertedAt: number
  exploreItem: ExploreItem | null; created: boolean
}

/** Matches the Rust limits. */
export const exploreLimits = {
  titleChars: 200, descriptionChars: 5000, locationChars: 300, urlChars: 2048, minutes: 100_000, tags: 20,
} as const

const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'
const isIntIn = (min: number, max: number) => (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max
const oneOf = <T extends string>(values: readonly T[]) => (value: unknown): value is T =>
  values.some(entry => entry === value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export const isCategory = oneOf(categories)
export const isSetting = oneOf(settings)
export const isMedium = oneOf(media)
export const isEnergy = oneOf(energies)
const isState = oneOf<ExploreState>(['saved', 'experienced'])
const isTargetType = oneOf<TargetType>(['task', 'project'])
const isCost = isIntIn(0, 3) as (value: unknown) => value is CostLevel
const isInterest = isIntIn(1, 5) as (value: unknown) => value is InterestLevel

export function isConversion(value: unknown): value is Conversion {
  return object(value) && keys(value, 5) && isId(value.id) && isTargetType(value.targetType)
    && nullable(isId)(value.taskId) && nullable(isId)(value.projectId) && isInstant(value.convertedAt)
    // A record links only to its own kind of target.
    && (value.targetType === 'task' ? value.projectId === null : value.taskId === null)
}

export function isExploreItem(value: unknown): value is ExploreItem {
  if (!object(value) || !keys(value, 27)) return false
  return isId(value.id) && isString(value.title) && value.title.trim().length > 0 && isCategory(value.category)
    && isString(value.description) && nullable(isString)(value.url) && nullable(isString)(value.host)
    && nullable(isId)(value.resourceId) && nullable(isAttachment)(value.image)
    && nullable(isIntIn(1, exploreLimits.minutes))(value.estimatedMinutes) && nullable(isCost)(value.costLevel)
    && nullable(isString)(value.location) && nullable(isInterest)(value.interestLevel)
    && nullable(isSetting)(value.setting) && nullable(isMedium)(value.medium) && nullable(isEnergy)(value.energy)
    && isState(value.state) && nullable(isInstant)(value.experiencedAt)
    && (value.state === 'experienced') === (value.experiencedAt !== null)
    && isIntIn(0, Number.MAX_SAFE_INTEGER)(value.timesExperienced)
    && nullable(isInstant)(value.bookmarkedAt) && nullable(isInstant)(value.lastViewedAt)
    && arrayOf(isTag)(value.tags) && arrayOf(isConversion)(value.conversions)
    && nullable(isId)(value.sourceInboxItemId) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
}

export const isExploreItems = arrayOf(isExploreItem)

export function isConvertedCapture(value: unknown): value is ConvertedCapture {
  return object(value) && keys(value, 3) && isId(value.itemId) && nullable(isId)(value.exploreItemId)
    && isInstant(value.convertedAt)
}

export function isExploreOverview(value: unknown): value is ExploreOverview {
  return object(value) && keys(value, 3) && isExploreItems(value.items) && arrayOf(isTag)(value.tags)
    && arrayOf(isConvertedCapture)(value.inboxConversions)
}

export function isCreateResult(value: unknown): value is CreateResult {
  return object(value) && keys(value, 3) && isExploreItem(value.item) && isBool(value.created)
    && isBool(value.libraryDuplicate)
}

export function isSaveResult(value: unknown): value is SaveResult {
  return object(value) && keys(value, 3) && isExploreItem(value.item) && isBool(value.resourceCreated)
    && isBool(value.duplicate)
}

export function isConversionResult(value: unknown): value is ConversionResult {
  return object(value) && keys(value, 3) && isExploreItem(value.item) && isConversion(value.conversion)
    && isBool(value.created) && value.item.conversions.some(entry => entry.id === (value.conversion as Conversion).id)
}

export function isExploreInboxConversion(value: unknown): value is ExploreInboxConversion {
  return object(value) && keys(value, 6) && isId(value.itemId) && isId(value.operationId)
    && nullable(isId)(value.exploreItemId) && isInstant(value.convertedAt)
    && nullable(isExploreItem)(value.exploreItem) && isBool(value.created)
    && (value.exploreItem === null || value.exploreItem.id === value.exploreItemId)
}

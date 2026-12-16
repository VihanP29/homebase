// Owner: Agent B. Wire contracts for capture, Inbox, notes, attachments and
// the Quick Capture shortcut. Mirrors `src-tauri/src/capture` and the shared
// fixture `contracts/fixtures/capture.json`.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'

export const sources = ['quick_capture', 'inbox', 'widget', 'paste', 'drop', 'file_import'] as const
export type Source = typeof sources[number]
export const itemStates = ['inbox', 'converted', 'archived'] as const
export type ItemState = typeof itemStates[number]
export type Privacy = 'standard' | 'private'
export type Target = 'task' | 'note'

export type Tag = { id: string; name: string }
export type Attachment = { id: string; name: string; mimeType: string; byteSize: number; createdAt: number }
export type Conversion = {
  itemId: string; operationId: string; targetType: Target
  taskId: string | null; noteId: string | null; convertedAt: number
}
export type InboxItem = {
  id: string; text: string | null; url: string | null; attachment: Attachment | null
  source: Source; capturedAt: number; state: ItemState; privacy: Privacy
  tags: Tag[]; conversion: Conversion | null; updatedAt: number; revision: number
}
export type InboxOverview = { items: InboxItem[]; tags: Tag[] }
export type NewCapture = {
  id: string; text?: string; url?: string; attachmentId?: string; source: Source
  privacy?: Privacy; tags?: string[]
  convert?: { target: Target; operationId: string; listId?: string }
}
export type CaptureResult = { item: InboxItem; duplicate: InboxItem | null; created: boolean }
export type Revisioned = { id: string; expectedRevision: number }
export type ArchiveRequest = { items: Revisioned[]; archived: boolean }
export type TagRequest = { items: Revisioned[]; add: string[]; remove: string[] }
export type PrivacyChange = { id: string; expectedRevision: number; privacy: Privacy }
export type ConvertRequest = {
  target: Target; listId?: string
  items: { itemId: string; operationId: string; title?: string }[]
}
export type ConvertResult = { conversions: Conversion[]; created: boolean }
export type ListDestination = { id: string; areaId: string; areaName: string; name: string }
export type Destinations = { lists: ListDestination[]; tags: Tag[] }

export type Note = {
  id: string; title: string | null; body: string; privacy: Privacy; attachments: Attachment[]
  sourceItemId: string | null; createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type NewNote = { id: string; title?: string; body?: string; privacy?: Privacy }
export type NoteEdit = { id: string; expectedRevision: number; title: string | null; body: string; privacy: Privacy }
export type NoteArchive = { id: string; expectedRevision: number; archived: boolean }
export type NoteAttach = { id: string; expectedRevision: number; attachmentId: string }

export type ShortcutStatus = { enabled: boolean; accelerator: string; revision: number; active: string | null }
export type ShortcutUpdate = { enabled: boolean; accelerator: string; expectedRevision: number }

/** Matches the Rust limits. */
export const limits = {
  attachmentBytes: 25 * 1024 * 1024,
  textChars: 20_000,
  noteTitleChars: 200,
  noteBodyChars: 100_000,
  tagChars: 60,
  tagsPerItem: 20,
  bulkItems: 500,
} as const

const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isPrivacy = (value: unknown): value is Privacy => value === 'standard' || value === 'private'
const isTarget = (value: unknown): value is Target => value === 'task' || value === 'note'
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

export function isTag(value: unknown): value is Tag {
  return object(value) && keys(value, 2) && isId(value.id) && isString(value.name) && value.name.trim().length > 0
}

export function isAttachment(value: unknown): value is Attachment {
  return object(value) && keys(value, 5) && isId(value.id) && isString(value.name) && isString(value.mimeType)
    && typeof value.byteSize === 'number' && Number.isSafeInteger(value.byteSize) && value.byteSize > 0
    && isInstant(value.createdAt)
}

export function isConversion(value: unknown): value is Conversion {
  return object(value) && keys(value, 6) && isId(value.itemId) && isId(value.operationId) && isTarget(value.targetType)
    && nullable(isId)(value.taskId) && nullable(isId)(value.noteId)
    && (value.targetType === 'task' ? value.noteId === null : value.taskId === null)
    && isInstant(value.convertedAt)
}

export function isInboxItem(value: unknown): value is InboxItem {
  return object(value) && keys(value, 12) && isId(value.id)
    && nullable(isString)(value.text) && nullable(isString)(value.url) && nullable(isAttachment)(value.attachment)
    && (value.text !== null || value.url !== null || value.attachment !== null)
    && sources.some(source => source === value.source) && isInstant(value.capturedAt)
    && itemStates.some(state => state === value.state) && isPrivacy(value.privacy)
    && arrayOf(isTag)(value.tags) && nullable(isConversion)(value.conversion)
    && isInstant(value.updatedAt) && isRevision(value.revision)
}

export const isInboxItems = arrayOf(isInboxItem)

export function isInboxOverview(value: unknown): value is InboxOverview {
  return object(value) && keys(value, 2) && isInboxItems(value.items) && arrayOf(isTag)(value.tags)
}

export function isCaptureResult(value: unknown): value is CaptureResult {
  return object(value) && keys(value, 3) && isInboxItem(value.item) && nullable(isInboxItem)(value.duplicate)
    && typeof value.created === 'boolean'
}

export function isConvertResult(value: unknown): value is ConvertResult {
  return object(value) && keys(value, 2) && arrayOf(isConversion)(value.conversions) && typeof value.created === 'boolean'
}

function isListDestination(value: unknown): value is ListDestination {
  return object(value) && keys(value, 4) && isId(value.id) && isId(value.areaId)
    && isString(value.areaName) && isString(value.name)
}

export function isDestinations(value: unknown): value is Destinations {
  return object(value) && keys(value, 2) && arrayOf(isListDestination)(value.lists) && arrayOf(isTag)(value.tags)
}

export function isNote(value: unknown): value is Note {
  return object(value) && keys(value, 10) && isId(value.id)
    && (value.title === null || (isString(value.title) && value.title.trim().length > 0))
    && isString(value.body) && isPrivacy(value.privacy) && arrayOf(isAttachment)(value.attachments)
    && nullable(isId)(value.sourceItemId) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
}

export const isNotes = arrayOf(isNote)

export function isShortcutStatus(value: unknown): value is ShortcutStatus {
  return object(value) && keys(value, 4) && typeof value.enabled === 'boolean' && isString(value.accelerator)
    && isRevision(value.revision) && nullable(isString)(value.active)
}

const modifierNames = ['CommandOrControl', 'Control', 'Alt', 'Shift'] as const
const modifierAliases: Record<string, number> = {
  commandorcontrol: 0, cmdorctrl: 0, commandorctrl: 0, cmdorcontrol: 0, command: 0, cmd: 0, super: 0, meta: 0,
  control: 1, ctrl: 1, alt: 2, option: 2, shift: 3,
}
const namedKeys = ['Space', 'Enter', 'Tab', 'Backquote', 'Minus', 'Equal', 'BracketLeft', 'BracketRight',
  'Backslash', 'Semicolon', 'Quote', 'Comma', 'Period', 'Slash', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']

function acceleratorKey(token: string): string | undefined {
  const upper = token.toUpperCase()
  if (/^[A-Z0-9]$/.test(upper)) return upper
  const fn = /^F([1-9]|1[0-9]|20)$/.exec(upper)
  if (fn) return `F${fn[1]}`
  return namedKeys.find(name => name.toLowerCase() === token.toLowerCase())
}

/**
 * Canonical accelerator (mirrors Rust `normalize_accelerator`), or undefined.
 * Requires Command, Control or Alt so ordinary typing is never captured.
 */
export function normalizeAccelerator(value: string): string | undefined {
  if (value.length > 100) return
  const tokens = value.split('+').map(token => token.trim())
  const key = acceleratorKey(tokens[tokens.length - 1] ?? '')
  if (!key) return
  const flags = [false, false, false, false]
  for (const token of tokens.slice(0, -1)) {
    const index = modifierAliases[token.toLowerCase()]
    if (index === undefined || flags[index]) return
    flags[index] = true
  }
  if (!flags[0] && !flags[1] && !flags[2]) return
  return [...modifierNames.filter((_, index) => flags[index]), key].join('+')
}

/** Builds an accelerator from a key press in the shortcut recorder. */
export function acceleratorFromKey(event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>): string | undefined {
  const code = event.code
  const key = code.startsWith('Key') ? code.slice(3) : code.startsWith('Digit') ? code.slice(5) : code
  const parts = [event.metaKey && 'CommandOrControl', event.ctrlKey && 'Control', event.altKey && 'Alt',
    event.shiftKey && 'Shift'].filter((part): part is string => typeof part === 'string')
  return normalizeAccelerator([...parts, key].join('+'))
}

/** Human-readable accelerator for macOS menus and hints. */
export function acceleratorLabel(accelerator: string): string {
  const symbols: Record<string, string> = { CommandOrControl: '⌘', Control: '⌃', Alt: '⌥', Shift: '⇧' }
  return accelerator.split('+').map(part => symbols[part] ?? part).join('')
}

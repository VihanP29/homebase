// Owner: Agent B. Typed native calls for capture, Inbox, notes, attachments
// and the Quick Capture window. Errors keep their `field` so the UI can tell
// a refused shortcut from a revision conflict.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { commandError, type CommandError } from '../../lib/contracts'
import { isNull } from '../../lib/native'
import {
  isAttachment, isCaptureResult, isConvertResult, isDestinations, isInboxItem, isInboxItems, isInboxOverview,
  isNote, isNotes, isShortcutStatus, limits,
  type ArchiveRequest, type Attachment, type CaptureResult, type ConvertRequest, type ConvertResult,
  type Destinations, type InboxItem, type InboxOverview, type NewCapture, type NewNote, type Note, type NoteArchive,
  type NoteAttach, type NoteEdit, type PrivacyChange, type ShortcutStatus, type ShortcutUpdate, type TagRequest,
} from './contracts'

export type CaptureError = CommandError & { field?: string }

export function captureError(error: unknown): CaptureError {
  const base = commandError(error)
  const field = error !== null && typeof error === 'object' && 'field' in error && typeof error.field === 'string'
    ? error.field : undefined
  return field ? { ...base, field } : base
}

async function call<T>(name: string, args: Parameters<typeof invoke>[1], valid: (value: unknown) => value is T,
  options?: Parameters<typeof invoke>[2]): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies CaptureError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args, options)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies CaptureError
  return result
}

const isBytes = (value: unknown): value is ArrayBuffer | Uint8Array | number[] =>
  value instanceof ArrayBuffer || value instanceof Uint8Array || Array.isArray(value)

export const captureClient = {
  inbox: () => call<InboxOverview>('get_inbox', undefined, isInboxOverview),
  destinations: () => call<Destinations>('get_capture_destinations', undefined, isDestinations),
  capture: (capture: NewCapture) => call<CaptureResult>('capture_item', { capture }, isCaptureResult),
  convert: (request: ConvertRequest) => call<ConvertResult>('convert_inbox_items', { request }, isConvertResult),
  archive: (request: ArchiveRequest) => call<InboxItem[]>('archive_inbox_items', { request }, isInboxItems),
  tag: (request: TagRequest) => call<InboxItem[]>('tag_inbox_items', { request }, isInboxItems),
  setPrivacy: (change: PrivacyChange) => call<InboxItem>('set_inbox_item_privacy', { change }, isInboxItem),

  /** Stores a file the user explicitly pasted, dropped or picked. */
  async upload(file: Blob, name: string, id: string): Promise<Attachment> {
    if (file.size === 0 || file.size > limits.attachmentBytes) throw { code: 'validation', field: 'file', retryable: false } satisfies CaptureError
    const bytes = new Uint8Array(await file.arrayBuffer())
    return call<Attachment>('upload_attachment', bytes, isAttachment, {
      headers: { 'x-homebase-id': id, 'x-homebase-name': encodeURIComponent(name || 'Attachment') },
    })
  },
  async readAttachment(id: string): Promise<ArrayBuffer> {
    const bytes = await call('read_attachment', { request: { id } }, isBytes)
    if (bytes instanceof ArrayBuffer) return bytes
    const copy = bytes instanceof Uint8Array ? bytes : Uint8Array.from(bytes)
    return copy.slice().buffer
  },

  shortcut: () => call<ShortcutStatus>('get_capture_shortcut', undefined, isShortcutStatus),
  updateShortcut: (update: ShortcutUpdate) => call<ShortcutStatus>('update_capture_shortcut', { update }, isShortcutStatus),
  showWindow: (text?: string) => call<null>('show_capture_window', { request: text ? { text } : {} }, isNull),
  hideWindow: () => call<null>('hide_capture_window', undefined, isNull),
}

export const notesClient = {
  list: () => call<Note[]>('get_notes', undefined, isNotes),
  create: (note: NewNote) => call<Note>('create_note', { note }, isNote),
  edit: (edit: NoteEdit) => call<Note>('edit_note', { edit }, isNote),
  archive: (change: NoteArchive) => call<Note>('archive_note', { change }, isNote),
  attach: (attach: NoteAttach) => call<Note>('attach_note_file', { attach }, isNote),
}

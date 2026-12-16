// Owner: Agent B. Pure capture helpers shared by Quick Capture, the Inbox
// capture bar and the capture widget (unit tested without a webview).
import type { ArchiveRequest, Attachment, CaptureResult, InboxItem, NewCapture, Source, Target } from './contracts'
import { limits } from './contracts'

export type CaptureType = 'inbox' | Target

export type CaptureDraft = {
  text: string
  attachment: Attachment | null
  type: CaptureType
  listId: string
  tags: string
  source: Source
}

/** Splits a comma-separated tag field into trimmed, de-duplicated names. */
export function parseTags(value: string): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const raw of value.split(',')) {
    const name = raw.split(/\s+/).filter(Boolean).join(' ')
    const key = name.toLowerCase()
    if (name && !seen.has(key)) { seen.add(key); out.push(name) }
  }
  return out
}

export type DraftProblem = 'empty' | 'text' | 'tags'

export function draftProblem(draft: CaptureDraft): DraftProblem | undefined {
  if (!draft.text.trim() && !draft.attachment) return 'empty'
  if (draft.text.length > limits.textChars) return 'text'
  const tags = parseTags(draft.tags)
  if (tags.length > limits.tagsPerItem || tags.some(tag => tag.length > limits.tagChars)) return 'tags'
}

/**
 * Builds the capture request. `id` and `operationId` stay fixed until the save
 * succeeds so a retry after a lost reply cannot create a duplicate.
 */
export function buildCapture(draft: CaptureDraft, id: string, operationId: string): NewCapture {
  const text = draft.text.trim()
  const tags = parseTags(draft.tags)
  return {
    id,
    source: draft.source,
    ...(text ? { text } : {}),
    ...(draft.attachment ? { attachmentId: draft.attachment.id } : {}),
    ...(tags.length ? { tags } : {}),
    ...(draft.type === 'inbox' ? {} : {
      convert: { target: draft.type, operationId, ...(draft.type === 'task' && draft.listId ? { listId: draft.listId } : {}) },
    }),
  }
}

export type DuplicatePrompt = { saved: InboxItem; existing: InboxItem }

/** A saved capture that resembles an open Inbox item asks the user to choose. */
export function duplicatePrompt(result: CaptureResult): DuplicatePrompt | null {
  return result.created && result.duplicate && result.item.state === 'inbox'
    ? { saved: result.item, existing: result.duplicate } : null
}

/** Keep both (no request) or archive the copy just saved. The original stays. */
export function resolveDuplicate(prompt: DuplicatePrompt, choice: 'keep' | 'archive'): ArchiveRequest | null {
  return choice === 'keep' ? null
    : { items: [{ id: prompt.saved.id, expectedRevision: prompt.saved.revision }], archived: true }
}

export function successMessage(result: CaptureResult, listName?: string): string {
  const conversion = result.item.conversion
  if (!conversion) return result.created ? 'Saved to Inbox.' : 'Already saved to Inbox.'
  return conversion.targetType === 'task'
    ? `Task created${listName ? ` in ${listName}` : ''}. The original stays in Inbox history.`
    : 'Note created. The original stays in Inbox history.'
}

/** Files from an explicit paste or drop. Never reads the clipboard otherwise. */
export function filesFrom(data: DataTransfer | null): File[] {
  if (!data) return []
  return Array.from(data.files ?? [])
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export const previewable = (mimeType: string) =>
  mimeType === 'image/png' || mimeType === 'image/jpeg' || mimeType === 'image/gif' || mimeType === 'image/webp'

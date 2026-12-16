import { QueryClient, QueryObserver, onlineManager } from '@tanstack/react-query'
import { afterEach, describe, expect, it, vi } from 'vitest'
import fixtures from '../../contracts/fixtures/capture.json'
import {
  acceleratorFromKey, acceleratorLabel, isCaptureResult, isConversion, isInboxItem, isInboxOverview, isNote,
  isShortcutStatus, normalizeAccelerator, type InboxItem, type InboxOverview, type NewCapture,
} from '../features/capture/contracts'
import { captureError } from '../features/capture/client'
import {
  buildCapture, draftProblem, duplicatePrompt, parseTags, resolveDuplicate, successMessage, type CaptureDraft,
} from '../features/capture/logic'
import { captureOptions, inboxKey, mergeItems, mergeNote } from '../features/capture/query'
import { localReadOptions } from '../features/settings/query'
import { openCaptureText } from '../features/capture/useOpenCapture'
import {
  activeFilterCount, countByState, defaultFilter, filterItems, itemKind, itemTitle, localDay, relativeTime,
  urlHost, visibleSelection,
} from '../features/inbox/filters'
import { decodeCaptureWidget } from '../widgets/CaptureWidget'
import { decodeNoteWidget } from '../widgets/NoteWidget'

afterEach(() => onlineManager.setOnline(true))

const base = fixtures.inboxItem as InboxItem
let counter = 0
function item(patch: Partial<InboxItem>): InboxItem {
  counter += 1
  return { ...base, id: `00000000-0000-4000-8000-${String(counter).padStart(12, '0')}`, conversion: null,
    state: 'inbox', tags: [], ...patch }
}

describe('capture wire contract', () => {
  it('accepts the shared fixtures and rejects invalid shapes', () => {
    expect(isInboxItem(fixtures.inboxItem)).toBe(true)
    for (const patch of fixtures.invalidInboxItems) expect(isInboxItem({ ...fixtures.inboxItem, ...patch })).toBe(false)
    expect(isInboxItem({ ...fixtures.inboxItem, attachment: fixtures.attachment, text: null, url: null })).toBe(true)
    expect(isNote(fixtures.note)).toBe(true)
    for (const patch of fixtures.invalidNotes) expect(isNote({ ...fixtures.note, ...patch })).toBe(false)
    expect(isNote({ ...fixtures.note, attachments: [fixtures.attachment] })).toBe(true)
    expect(isShortcutStatus(fixtures.shortcutStatus)).toBe(true)
    expect(isShortcutStatus({ ...fixtures.shortcutStatus, active: 3 })).toBe(false)
    expect(isInboxOverview({ items: [fixtures.inboxItem], tags: fixtures.inboxItem.tags })).toBe(true)
    expect(isCaptureResult({ item: fixtures.inboxItem, duplicate: null, created: true })).toBe(true)
    expect(isCaptureResult({ item: fixtures.inboxItem, duplicate: null })).toBe(false)
  })

  it('allows a conversion whose target was later deleted', () => {
    expect(isConversion({ ...fixtures.inboxItem.conversion, taskId: null })).toBe(true)
  })

  it('normalizes accelerators exactly like Rust', () => {
    for (const [input, expected] of fixtures.accelerators) expect(normalizeAccelerator(input)).toBe(expected)
    for (const bad of fixtures.invalidAccelerators) expect(normalizeAccelerator(bad)).toBeUndefined()
    expect(acceleratorFromKey({ code: 'Space', metaKey: true, ctrlKey: false, altKey: false, shiftKey: true }))
      .toBe('CommandOrControl+Shift+Space')
    expect(acceleratorFromKey({ code: 'KeyK', metaKey: false, ctrlKey: false, altKey: false, shiftKey: true })).toBeUndefined()
    expect(acceleratorLabel('CommandOrControl+Shift+Space')).toBe('⌘⇧Space')
  })

  it('keeps the error field so a refused shortcut is distinguishable', () => {
    expect(captureError({ code: 'conflict', field: 'accelerator', retryable: false }))
      .toEqual({ code: 'conflict', field: 'accelerator', retryable: false })
    expect(captureError('boom')).toEqual({ code: 'unexpected', retryable: false })
  })
})

describe('capture drafts', () => {
  const draft = (patch: Partial<CaptureDraft>): CaptureDraft =>
    ({ text: '', attachment: null, type: 'inbox', listId: '', tags: '', source: 'quick_capture', ...patch })

  it('builds requests with stable ids and optional classification', () => {
    expect(draftProblem(draft({}))).toBe('empty')
    expect(draftProblem(draft({ text: 'x', tags: 'a'.repeat(61) }))).toBe('tags')
    expect(parseTags(' Reading, reading ,Deep   work,, ')).toEqual(['Reading', 'Deep work'])
    expect(buildCapture(draft({ text: '  Buy shoes ', tags: 'Errands' }), 'id-1', 'op-1'))
      .toEqual({ id: 'id-1', source: 'quick_capture', text: 'Buy shoes', tags: ['Errands'] })
    expect(buildCapture(draft({ text: 'Pay rent', type: 'task', listId: 'list-1' }), 'id-2', 'op-2').convert)
      .toEqual({ target: 'task', operationId: 'op-2', listId: 'list-1' })
    expect(buildCapture(draft({ text: 'Idea', type: 'note', listId: 'list-1' }), 'id-3', 'op-3').convert)
      .toEqual({ target: 'note', operationId: 'op-3' })
    const attachment = fixtures.attachment
    expect(buildCapture(draft({ attachment, source: 'drop' }), 'id-4', 'op-4'))
      .toEqual({ id: 'id-4', source: 'drop', attachmentId: attachment.id })
  })

  it('asks keep-or-archive for a duplicate and archives only the new copy', () => {
    const existing = item({ text: 'Buy new running shoes' })
    const saved = item({ text: 'buy new running shoes', revision: 0 })
    const prompt = duplicatePrompt({ item: saved, duplicate: existing, created: true })
    expect(prompt).toEqual({ saved, existing })
    expect(resolveDuplicate(prompt!, 'keep')).toBeNull()
    expect(resolveDuplicate(prompt!, 'archive')).toEqual({ items: [{ id: saved.id, expectedRevision: 0 }], archived: true })
    // A retry that returned the existing capture, or an immediate conversion, never prompts.
    expect(duplicatePrompt({ item: saved, duplicate: existing, created: false })).toBeNull()
    expect(duplicatePrompt({ item: { ...saved, state: 'converted' }, duplicate: existing, created: true })).toBeNull()
    expect(duplicatePrompt({ item: saved, duplicate: null, created: true })).toBeNull()
    expect(successMessage({ item: saved, duplicate: null, created: true })).toBe('Saved to Inbox.')
    expect(successMessage({ item: base, duplicate: null, created: true }, 'Personal · Tasks')).toMatch(/^Task created in Personal · Tasks/)
  })

  it('reads optional text from the open-capture event', () => {
    expect(openCaptureText(new CustomEvent('x', { detail: { text: 'hello' } }))).toBe('hello')
    expect(openCaptureText(new CustomEvent('x', { detail: { text: 3 } }))).toBeUndefined()
    expect(openCaptureText(new Event('x'))).toBeUndefined()
  })
})

describe('inbox filters', () => {
  const day = (date: string, hour = 12) => new Date(`${date}T${String(hour).padStart(2, '0')}:00:00`).getTime()
  const reading = { id: '2d3e4f5a-6b7c-4d8e-9f0a-1b2c3d4e5f60', name: 'Reading' }
  const quick = item({ source: 'quick_capture', capturedAt: day('2026-12-10'), tags: [reading] })
  const dropped = item({ source: 'drop', capturedAt: day('2026-12-14', 23), text: null, url: null, attachment: fixtures.attachment })
  const pasted = item({ source: 'paste', capturedAt: day('2026-12-15', 0), url: 'https://www.Example.com/a?b=1', text: null })
  const archived = item({ state: 'archived', capturedAt: day('2026-12-12') })
  const all = [quick, dropped, pasted, archived]

  it('filters by state, source, tag and inclusive local capture dates', () => {
    expect(filterItems(all, defaultFilter)).toEqual([quick, dropped, pasted])
    expect(filterItems(all, { ...defaultFilter, state: 'archived' })).toEqual([archived])
    expect(filterItems(all, { ...defaultFilter, source: 'drop' })).toEqual([dropped])
    expect(filterItems(all, { ...defaultFilter, tagId: reading.id })).toEqual([quick])
    expect(filterItems(all, { ...defaultFilter, from: '2026-12-14', to: '2026-12-14' })).toEqual([dropped])
    expect(filterItems(all, { ...defaultFilter, from: '2026-12-11' })).toEqual([dropped, pasted])
    expect(localDay(day('2026-12-15', 0))).toBe('2026-12-15')
    expect(activeFilterCount({ ...defaultFilter, source: 'drop', to: '2026-12-01' })).toBe(2)
    expect(countByState(all)).toEqual({ inbox: 3, converted: 0, archived: 1 })
  })

  it('describes captures without network lookups', () => {
    expect([itemKind(quick), itemKind(dropped), itemKind(pasted)]).toEqual(['link', 'image', 'link'])
    expect(itemKind(item({ url: null }))).toBe('text')
    expect(itemTitle(item({ text: '\n  First line \nsecond' }))).toBe('First line')
    expect(itemTitle(pasted)).toBe('www.Example.com/a')
    expect(itemTitle(dropped)).toBe('whiteboard.png')
    expect(urlHost(pasted.url)).toBe('www.example.com')
    const now = day('2026-12-15', 12)
    expect(relativeTime(now - 30_000, now)).toBe('Just now')
    expect(relativeTime(now - 14 * 60_000, now)).toBe('14 min ago')
    expect(relativeTime(day('2026-12-14', 9), now)).toBe('Yesterday')
  })

  it('applies bulk actions only to visible selected items', () => {
    const visible = filterItems(all, { ...defaultFilter, source: 'drop' })
    expect(visibleSelection(new Set([quick.id, dropped.id]), visible)).toEqual([dropped])
  })
})

describe('capture synchronization', () => {
  it('never regresses an item or note to an older revision', () => {
    const newer = item({ revision: 3, text: 'new' })
    const overview: InboxOverview = { items: [newer], tags: [] }
    expect(mergeItems(overview, [{ ...newer, revision: 2, text: 'old' }])?.items[0].text).toBe('new')
    expect(mergeItems(overview, [{ ...newer, revision: 4, text: 'newest' }])?.items[0].text).toBe('newest')
    const fresh = item({})
    expect(mergeItems(overview, [fresh])?.items[0]).toBe(fresh)
    const note = fixtures.note as Parameters<typeof mergeNote>[1]
    expect(mergeNote([{ ...note, revision: 5 }], note)?.[0].revision).toBe(5)
  })

  it('shows a new capture in two observers of the shared Inbox query, offline', async () => {
    onlineManager.setOnline(false)
    const client = new QueryClient()
    const saved = item({ text: 'Offline capture' })
    let stored: InboxOverview = { items: [], tags: [] }
    const options = { ...localReadOptions, queryKey: inboxKey, queryFn: async () => stored }
    const workspace = new QueryObserver(client, options)
    const widget = new QueryObserver(client, options)
    const offWorkspace = workspace.subscribe(() => {})
    const offWidget = widget.subscribe(() => {})
    await vi.waitFor(() => expect(widget.getCurrentResult().data).toEqual(stored))
    const capture = vi.fn(async (request: NewCapture) => {
      stored = { items: [saved], tags: [] }
      return { item: { ...saved, id: request.id }, duplicate: null, created: true }
    })
    const mutation = client.getMutationCache().build(client, { ...captureOptions(client), mutationFn: capture })
    await mutation.execute({ id: saved.id, source: 'widget', text: 'Offline capture' })
    await vi.waitFor(() => expect(workspace.getCurrentResult().data?.items).toEqual([saved]))
    expect(widget.getCurrentResult().data?.items).toEqual([saved])
    expect(capture).toHaveBeenCalledOnce()
    offWorkspace(); offWidget(); client.clear()
  })
})

describe('widget configs', () => {
  it('decodes note and capture widget configs strictly', () => {
    expect(decodeNoteWidget(1, { title: 'Scratch', noteId: null })).toEqual({ title: 'Scratch', noteId: null })
    expect(decodeNoteWidget(1, { title: 'Scratch', noteId: fixtures.note.id })?.noteId).toBe(fixtures.note.id)
    expect(decodeNoteWidget(1, { title: 'Scratch', noteId: 'nope' })).toBeUndefined()
    expect(decodeNoteWidget(2, { title: 'Scratch', noteId: null })).toBeUndefined()
    expect(decodeNoteWidget(1, { title: ' ', noteId: null })).toBeUndefined()
    expect(decodeCaptureWidget(1, { title: 'Capture' })).toEqual({ title: 'Capture' })
    expect(decodeCaptureWidget(1, { title: 'Capture', extra: 1 })).toBeUndefined()
  })
})

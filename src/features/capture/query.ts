// Owner: Agent B. Shared queries and mutations for captures and notes. Every
// surface (Inbox, Notes, Quick Capture, widgets) reads the same cache entries.
import { useEffect, useState } from 'react'
import { mutationOptions, useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { listenForChange } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { tasksKey } from '../tasks/query'
import { captureClient, notesClient, type CaptureError } from './client'
import type {
  ArchiveRequest, Attachment, CaptureResult, ConvertRequest, ConvertResult, InboxItem, InboxOverview, NewCapture,
  NewNote, Note, NoteArchive, NoteAttach, NoteEdit, PrivacyChange, ShortcutStatus, ShortcutUpdate, TagRequest,
} from './contracts'
import { previewable } from './logic'

export const captureKey = ['capture'] as const
export const inboxKey = ['capture', 'inbox'] as const
export const notesKey = ['capture', 'notes'] as const
export const destinationsKey = ['capture', 'destinations'] as const
export const shortcutKey = ['capture', 'shortcut'] as const
const attachmentKey = (id: string) => ['attachment', id] as const

/** Merge confirmed items, never regressing to an older revision. */
export function mergeItems(overview: InboxOverview | undefined, items: InboxItem[]): InboxOverview | undefined {
  if (!overview) return overview
  const next = overview.items.slice()
  for (const item of items) {
    const index = next.findIndex(existing => existing.id === item.id)
    if (index === -1) next.unshift(item)
    else if (next[index].revision <= item.revision) next[index] = item
  }
  return { ...overview, items: next }
}

export function mergeNote(notes: Note[] | undefined, note: Note): Note[] | undefined {
  if (!notes) return notes
  const index = notes.findIndex(existing => existing.id === note.id)
  if (index === -1) return [note, ...notes]
  if (notes[index].revision > note.revision) return notes
  const next = notes.slice()
  next[index] = note
  return next
}

const invalidateCapture = (client: QueryClient) => client.invalidateQueries({ queryKey: captureKey })

export const useInbox = () => useQuery<InboxOverview, CaptureError>({
  ...localReadOptions, queryKey: inboxKey, queryFn: captureClient.inbox,
})
export const useDestinations = () => useQuery({
  ...localReadOptions, queryKey: destinationsKey, queryFn: captureClient.destinations,
})
export const useNotes = () => useQuery<Note[], CaptureError>({
  ...localReadOptions, queryKey: notesKey, queryFn: notesClient.list,
})
export const useShortcut = () => useQuery<ShortcutStatus, CaptureError>({
  ...localReadOptions, queryKey: shortcutKey, queryFn: captureClient.shortcut,
})

function itemsMutation<V>(client: QueryClient, fn: (value: V) => Promise<InboxItem[]>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (items: InboxItem[]) => { client.setQueryData<InboxOverview>(inboxKey, current => mergeItems(current, items)) },
    // A failure can follow a commit whose reply was lost; always reconcile.
    onSettled: () => invalidateCapture(client),
  }
}

/** Capture mutation: the confirmed item joins the shared Inbox cache at once. */
export function captureOptions(client: QueryClient) {
  return mutationOptions<CaptureResult, CaptureError, NewCapture>({
    ...localWriteOptions,
    mutationFn: captureClient.capture,
    onSuccess: result => { client.setQueryData<InboxOverview>(inboxKey, current => mergeItems(current, [result.item])) },
    onSettled: (result, _error, request) => {
      void invalidateCapture(client)
      if (request.convert?.target === 'task' || result?.item.conversion?.targetType === 'task') {
        void client.invalidateQueries({ queryKey: tasksKey })
      }
    },
  })
}

export const useCapture = () => useMutation(captureOptions(useQueryClient()))

export function useArchiveItems() {
  const client = useQueryClient()
  return useMutation<InboxItem[], CaptureError, ArchiveRequest>(itemsMutation(client, captureClient.archive))
}

export function useTagItems() {
  const client = useQueryClient()
  return useMutation<InboxItem[], CaptureError, TagRequest>(itemsMutation(client, captureClient.tag))
}

export function useItemPrivacy() {
  const client = useQueryClient()
  return useMutation<InboxItem[], CaptureError, PrivacyChange>(
    itemsMutation(client, async (change: PrivacyChange) => [await captureClient.setPrivacy(change)]))
}

export function useConvert() {
  const client = useQueryClient()
  return useMutation<ConvertResult, CaptureError, ConvertRequest>({
    ...localWriteOptions,
    mutationFn: captureClient.convert,
    onSettled: (_result, _error, request) => {
      void invalidateCapture(client)
      if (request.target === 'task') void client.invalidateQueries({ queryKey: tasksKey })
    },
  })
}

export function useUpload() {
  return useMutation<Attachment, CaptureError, { file: Blob; name: string; id: string }>({
    ...localWriteOptions,
    mutationFn: ({ file, name, id }) => captureClient.upload(file, name, id),
  })
}

function noteMutation<V>(client: QueryClient, fn: (value: V) => Promise<Note>) {
  return {
    ...localWriteOptions,
    mutationFn: fn,
    onSuccess: (note: Note) => { client.setQueryData<Note[]>(notesKey, current => mergeNote(current, note)) },
    onSettled: () => client.invalidateQueries({ queryKey: notesKey }),
  }
}

export const useCreateNote = () => useMutation<Note, CaptureError, NewNote>(noteMutation(useQueryClient(), notesClient.create))
export const useEditNote = () => useMutation<Note, CaptureError, NoteEdit>(noteMutation(useQueryClient(), notesClient.edit))
export const useArchiveNote = () => useMutation<Note, CaptureError, NoteArchive>(noteMutation(useQueryClient(), notesClient.archive))
export const useAttachNote = () => useMutation<Note, CaptureError, NoteAttach>(noteMutation(useQueryClient(), notesClient.attach))

export function useUpdateShortcut() {
  const client = useQueryClient()
  return useMutation<ShortcutStatus, CaptureError, ShortcutUpdate>({
    ...localWriteOptions,
    mutationFn: captureClient.updateShortcut,
    onSuccess: status => { client.setQueryData(shortcutKey, status) },
    onSettled: () => client.invalidateQueries({ queryKey: shortcutKey }),
  })
}

/** Refetch on capture/tasks change events, focus and reconnection. */
export function useCaptureEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void invalidateCapture(client) }
    const lists = () => { void client.invalidateQueries({ queryKey: destinationsKey }) }
    window.addEventListener('online', refresh)
    window.addEventListener('focus', refresh)
    for (const [scope, callback] of [['capture', refresh], ['tasks', lists]] as const) {
      listenForChange(scope, callback).then(unlisten => {
        if (disposed) unlisten()
        else removers.push(unlisten)
      }).catch(() => { /* Focus and explicit retry still reconcile. */ })
    }
    return () => {
      disposed = true
      removers.forEach(remove => remove())
      window.removeEventListener('online', refresh)
      window.removeEventListener('focus', refresh)
    }
  }, [client])
}

/**
 * A blob URL for an image attachment preview. Bytes come from the managed
 * store over IPC; the URL is revoked when the component unmounts.
 */
export function useAttachmentUrl(attachment: Attachment | null, enabled = true) {
  const show = enabled && attachment !== null && previewable(attachment.mimeType)
  const query = useQuery<ArrayBuffer, CaptureError>({
    ...localReadOptions,
    refetchOnWindowFocus: false,
    refetchOnMount: false,
    staleTime: Infinity,
    gcTime: 60_000,
    queryKey: attachmentKey(attachment?.id ?? 'none'),
    queryFn: () => captureClient.readAttachment(attachment!.id),
    enabled: show,
  })
  const [url, setUrl] = useState<string>()
  const mimeType = attachment?.mimeType
  useEffect(() => {
    if (!show || !query.data || !mimeType) { setUrl(undefined); return }
    const next = URL.createObjectURL(new Blob([query.data], { type: mimeType }))
    setUrl(next)
    return () => URL.revokeObjectURL(next)
  }, [show, query.data, mimeType])
  return { url, error: query.error, loading: show && query.isPending }
}

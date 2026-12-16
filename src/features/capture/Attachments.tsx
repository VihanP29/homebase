// Owner: Agent B. Attachment previews and explicit file input (picker, paste,
// drop). Files are only read when the user initiates one of these actions.
import { useRef, useState, type ReactNode } from 'react'
import { Button } from '../../components/ui'
import type { Attachment } from './contracts'
import { limits } from './contracts'
import type { CaptureError } from './client'
import { formatBytes, previewable } from './logic'
import { useAttachmentUrl, useUpload } from './query'
import './capture.css'

const kindGlyph = (mimeType: string) => previewable(mimeType) ? '▣' : mimeType === 'application/pdf' ? '▤' : '▢'

export function AttachmentChip({ attachment, onRemove }: { attachment: Attachment; onRemove?: () => void }) {
  return <span className="attachment-chip">
    <span aria-hidden="true">{kindGlyph(attachment.mimeType)}</span>
    <span className="attachment-name">{attachment.name}</span>
    <span className="muted small">{formatBytes(attachment.byteSize)}</span>
    {onRemove && <button type="button" className="chip-remove" aria-label={`Remove ${attachment.name}`} onClick={onRemove}>×</button>}
  </span>
}

/** Image preview from managed storage, or a file chip for other types. */
export function AttachmentPreview({ attachment }: { attachment: Attachment }) {
  const { url, error, loading } = useAttachmentUrl(attachment)
  if (!previewable(attachment.mimeType)) return <AttachmentChip attachment={attachment} />
  return <figure className="attachment-preview">
    {url ? <img src={url} alt={attachment.name} />
      : <div className="preview-placeholder" role={error ? 'alert' : 'status'}>
        {error ? (error.code === 'not_found' ? 'The stored file is missing.' : 'Preview unavailable.') : loading ? 'Loading preview…' : ''}
      </div>}
    <figcaption><AttachmentChip attachment={attachment} /></figcaption>
  </figure>
}

export function uploadMessage(error: CaptureError): string {
  if (error.field === 'file') return `Files must be between 1 byte and ${formatBytes(limits.attachmentBytes)}.`
  if (error.code === 'unavailable') return 'Homebase couldn’t store the file. Check free disk space and try again.'
  return 'The file couldn’t be attached. Try again.'
}

/**
 * Upload state for one pending file. The id is reused until success so a
 * retried upload does not store a second copy.
 */
export function useFileAttach(onAttached: (attachment: Attachment) => void) {
  const upload = useUpload()
  const [pending, setPending] = useState<{ file: File; id: string }>()
  const attach = (file: File) => {
    const next = pending?.file === file ? pending : { file, id: crypto.randomUUID() }
    setPending(next)
    upload.mutate({ file, name: file.name, id: next.id }, {
      onSuccess: attachment => { setPending(undefined); onAttached(attachment) },
    })
  }
  return {
    attach,
    retry: () => { if (pending) attach(pending.file) },
    pending: upload.isPending,
    error: upload.error,
    reset: () => { upload.reset(); setPending(undefined) },
  }
}

export function FilePickerButton({ onFile, disabled, children = 'Attach file' }: {
  onFile: (file: File) => void; disabled?: boolean; children?: ReactNode
}) {
  const input = useRef<HTMLInputElement>(null)
  return <>
    <input ref={input} type="file" hidden tabIndex={-1} aria-hidden="true"
      onChange={event => {
        const file = event.currentTarget.files?.[0]
        event.currentTarget.value = ''
        if (file) onFile(file)
      }} />
    <Button disabled={disabled} onClick={() => input.current?.click()}>{children}</Button>
  </>
}

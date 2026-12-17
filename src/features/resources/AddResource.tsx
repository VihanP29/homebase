// Owner: Agent J (M3). Add a resource from a URL or a file. Used by the
// Library page and the ResourcePicker. Client ids are kept until success, so
// a retry after a lost reply never creates a second resource or file.
import { useRef, useState, type FormEvent } from 'react'
import { Button } from '../../components/ui'
import { useUpload } from '../capture/query'
import { limits } from '../capture/contracts'
import type { ResourceError } from './client'
import type { CreateResult } from './contracts'
import { looksLikeUrl, resourceMessage } from './logic'
import { useCreateResource } from './query'

export function createdMessage(result: CreateResult): string {
  if (!result.duplicate) return `Added “${result.resource.title}” to your Library.`
  if (result.resource.archivedAt !== null) return `“${result.resource.title}” is already in your archived resources. Restore it to use it again.`
  return `“${result.resource.title}” is already in your Library, so that resource is used.`
}

export function AddResource({ projectId, onCreated, autoFocus = false, compact = false }: {
  /** Link the new (or existing duplicate) resource to this project. */
  projectId?: string
  onCreated?: (result: CreateResult) => void
  autoFocus?: boolean
  compact?: boolean
}) {
  const create = useCreateResource()
  const upload = useUpload()
  const fileInput = useRef<HTMLInputElement>(null)
  const [url, setUrl] = useState('')
  const [title, setTitle] = useState('')
  const [problem, setProblem] = useState<string>()
  const [result, setResult] = useState<CreateResult>()
  // One resource id (and attachment id) per attempted source: a retry of the
  // same link or file reuses them, a different source gets new ones.
  const attempt = useRef<{ source: string | File; resource: string; attachment: string } | null>(null)
  const idsFor = (source: string | File) => {
    if (attempt.current?.source !== source) {
      attempt.current = { source, resource: crypto.randomUUID(), attachment: crypto.randomUUID() }
    }
    return attempt.current
  }
  const [formId] = useState(() => crypto.randomUUID())
  const busy = create.isPending || upload.isPending
  const error = (create.error ?? upload.error) as ResourceError | null

  const done = (created: CreateResult) => {
    attempt.current = null
    setResult(created)
    setUrl('')
    setTitle('')
    onCreated?.(created)
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (busy) return
    setResult(undefined)
    if (!looksLikeUrl(url)) { setProblem('Enter a full web address starting with http:// or https://.'); return }
    setProblem(undefined)
    const ids = idsFor(url.trim())
    create.mutate({ id: ids.resource, url: url.trim(), title: title.trim() || undefined, projectId }, { onSuccess: done })
  }

  const addFile = async (file: File | undefined) => {
    if (!file || busy) return
    setResult(undefined)
    if (file.size === 0 || file.size > limits.attachmentBytes) { setProblem('Choose a file between 1 byte and 25 MB.'); return }
    setProblem(undefined)
    const ids = idsFor(file)
    try {
      const attachment = await upload.mutateAsync({ file, name: file.name, id: ids.attachment })
      create.mutate({ id: ids.resource, attachmentId: attachment.id, projectId }, { onSuccess: done })
    } catch { /* Shown through upload.error. */ }
    if (fileInput.current) fileInput.current.value = ''
  }

  return <form className={`resource-add${compact ? ' compact' : ''}`} onSubmit={submit} aria-label="Add a resource">
    <div className="resource-add-row">
      <label className="resource-hidden-label" htmlFor={`${formId}-url`}>Link</label>
      <input id={`${formId}-url`} type="url" inputMode="url" placeholder="Paste a link (https://…)"
        value={url} onChange={event => setUrl(event.target.value)} autoFocus={autoFocus}
        maxLength={2048} aria-invalid={problem ? true : undefined} />
      {!compact && <>
        <label className="resource-hidden-label" htmlFor={`${formId}-title`}>Title (optional)</label>
        <input id={`${formId}-title`} placeholder="Title (optional)" value={title} maxLength={300}
          onChange={event => setTitle(event.target.value)} />
      </>}
      <Button type="submit" className="primary" disabled={busy || url.trim() === ''}>Add link</Button>
      <span className="muted small" aria-hidden="true">or</span>
      <Button disabled={busy} onClick={() => fileInput.current?.click()}>Choose file…</Button>
      <input ref={fileInput} type="file" hidden tabIndex={-1} aria-hidden="true"
        onChange={event => void addFile(event.target.files?.[0])} />
    </div>
    {busy && <p className="muted small" role="status">{upload.isPending ? 'Storing file…' : 'Adding…'}</p>}
    {problem && <p className="field-error" role="alert">{problem}</p>}
    {!problem && error && <p className="field-error" role="alert">{resourceMessage(error)}</p>}
    {result && !busy && <p className="muted small" role="status">{createdMessage(result)}</p>}
    <p className="muted small resource-offline-note">Homebase saves links as entered and never fetches them.</p>
  </form>
}

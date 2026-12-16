// Owner: Agent B. One capture form for Quick Capture, the Inbox capture bar
// and the capture widget. Saves locally (no network) and keeps the draft on
// failure.
import { useEffect, useState, type ClipboardEvent, type DragEvent, type FormEvent, type KeyboardEvent, type RefObject } from 'react'
import { Button } from '../../components/ui'
import { AttachmentChip, FilePickerButton, uploadMessage, useFileAttach } from './Attachments'
import type { CaptureError } from './client'
import type { Attachment, CaptureResult, ListDestination, Source } from './contracts'
import { buildCapture, draftProblem, duplicatePrompt, filesFrom, resolveDuplicate, successMessage, type CaptureType, type DuplicatePrompt } from './logic'
import { useArchiveItems, useCapture, useDestinations } from './query'
import './capture.css'

const types: { id: CaptureType; label: string; glyph: string }[] = [
  { id: 'inbox', label: 'Inbox', glyph: '⇣' },
  { id: 'task', label: 'Task', glyph: '☑' },
  { id: 'note', label: 'Note', glyph: '✎' },
]

export function captureMessage(error: CaptureError): string {
  switch (error.field) {
    case 'text': return 'Add text, a link or a file to capture.'
    case 'url': return 'That link isn’t a web address Homebase can save. Remove it or capture it as text.'
    case 'tags': return 'Tags must be 1–60 characters without commas, at most 20.'
    case 'listId': return 'That list is no longer available. Choose another list.'
    case 'attachmentId': return 'The attached file is no longer available. Attach it again.'
  }
  if (error.code === 'conflict') return 'This capture was already saved with different content. Your draft is still here.'
  if (error.code === 'unavailable') return 'Homebase couldn’t reach its local database. Your draft is still here; try again.'
  return 'The capture couldn’t be saved. Your draft is still here; try again.'
}

function listLabel(lists: ListDestination[], id: string) {
  const list = lists.find(item => item.id === id)
  return list && `${list.areaName} · ${list.name}`
}

export function CaptureForm({ source, classify = false, showTags = false, compact = false, inputRef, onSaved, onEscape, label = 'Capture', prefill }: {
  source: Source
  classify?: boolean
  showTags?: boolean
  compact?: boolean
  inputRef?: RefObject<HTMLTextAreaElement | null>
  onSaved?: (result: CaptureResult, prompt: DuplicatePrompt | null) => void
  onEscape?: () => void
  label?: string
  /** Text handed over when the window opens (e.g. from the command palette). */
  prefill?: { text: string; key: number }
}) {
  const [text, setText] = useState('')
  const [type, setType] = useState<CaptureType>('inbox')
  const [listId, setListId] = useState('')
  const [tags, setTags] = useState('')
  const [attachment, setAttachment] = useState<Attachment | null>(null)
  const [fileSource, setFileSource] = useState<Source | null>(null)
  const [ids, setIds] = useState(() => ({ id: crypto.randomUUID(), operation: crypto.randomUUID() }))
  const [status, setStatus] = useState('')
  const [prompt, setPrompt] = useState<DuplicatePrompt | null>(null)
  const capture = useCapture()
  const archive = useArchiveItems()
  const destinations = useDestinations()
  const lists = destinations.data?.lists ?? []
  const files = useFileAttach(next => { setAttachment(next); setStatus('') })
  useEffect(() => {
    if (!prefill) return
    setStatus('')
    if (prefill.text) setText(prefill.text)
  }, [prefill])

  const effectiveList = listId || lists[0]?.id || ''
  const draft = { text, attachment, type, listId: effectiveList, tags, source: attachment && !text.trim() && fileSource ? fileSource : source }
  const problem = draftProblem(draft)
  const busy = capture.isPending || files.pending

  const edited = () => {
    setStatus('')
    if (capture.isError) capture.reset()
  }

  function attachFrom(file: File, from: Source) {
    setFileSource(from)
    edited()
    files.attach(file)
  }

  function submit(event?: FormEvent) {
    event?.preventDefault()
    if (problem || busy) return
    const listName = type === 'task' ? listLabel(lists, effectiveList) : undefined
    capture.mutate(buildCapture(draft, ids.id, ids.operation), {
      onSuccess: result => {
        const duplicate = duplicatePrompt(result)
        setText(''); setTags(''); setAttachment(null); setFileSource(null)
        setIds({ id: crypto.randomUUID(), operation: crypto.randomUUID() })
        setPrompt(duplicate)
        setStatus(successMessage(result, listName))
        onSaved?.(result, duplicate)
      },
    })
  }

  function choose(choice: 'keep' | 'archive') {
    if (!prompt) return
    const request = resolveDuplicate(prompt, choice)
    if (!request) { setPrompt(null); setStatus('Kept both captures.'); return }
    archive.mutate(request, {
      onSuccess: () => { setPrompt(null); setStatus('Archived the new copy. The earlier capture stays in Inbox.') },
    })
  }

  function keyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      submit()
    } else if (event.key === 'Escape' && onEscape) {
      event.preventDefault()
      onEscape()
    }
  }

  function paste(event: ClipboardEvent<HTMLTextAreaElement>) {
    // Only an explicit paste gesture reaches here; text pastes behave normally.
    const [file] = filesFrom(event.clipboardData)
    if (file) { event.preventDefault(); attachFrom(file, 'paste') }
  }

  function drop(event: DragEvent<HTMLFormElement>) {
    const [file] = filesFrom(event.dataTransfer)
    if (file) { event.preventDefault(); attachFrom(file, 'drop') }
  }

  return <form className={`capture-form${compact ? ' compact' : ''}`} onSubmit={submit} onDrop={drop}
    onDragOver={event => { if (event.dataTransfer.types.includes('Files')) event.preventDefault() }}>
    <div className="capture-input">
      <span aria-hidden="true" className="capture-pen">✎</span>
      <textarea ref={inputRef} rows={compact ? 1 : 2} value={text} aria-label={`${label}: type, paste a link or drop a file`}
        placeholder="Capture a thought, link or file…" maxLength={20_000}
        onChange={event => { setText(event.target.value); edited() }} onKeyDown={keyDown} onPaste={paste} />
    </div>
    {attachment && <div className="capture-attachment"><AttachmentChip attachment={attachment}
      onRemove={() => { setAttachment(null); setFileSource(null) }} /></div>}
    {classify && <div className="segmented" role="radiogroup" aria-label="Capture as">
      {types.map(option => <label key={option.id} className={type === option.id ? 'selected' : ''}>
        <input type="radio" name="capture-type" value={option.id} checked={type === option.id}
          onChange={() => { setType(option.id); edited() }} />
        <span aria-hidden="true">{option.glyph}</span>{option.label}
      </label>)}
    </div>}
    <div className="capture-row">
      {classify && type === 'task' && <label className="inline-field">List
        <select value={effectiveList} onChange={event => setListId(event.target.value)} disabled={!destinations.data}>
          {lists.length === 0 && <option value="">{destinations.isError ? 'Lists unavailable' : 'Loading lists…'}</option>}
          {lists.map(list => <option key={list.id} value={list.id}>{list.areaName} · {list.name}</option>)}
        </select>
      </label>}
      {showTags && <label className="inline-field grow">Tags
        <input value={tags} placeholder="Comma separated" list="capture-tags" maxLength={1300}
          onChange={event => { setTags(event.target.value); edited() }} />
        <datalist id="capture-tags">{destinations.data?.tags.map(tag => <option key={tag.id} value={tag.name} />)}</datalist>
      </label>}
      <FilePickerButton disabled={busy} onFile={file => attachFrom(file, 'file_import')}>
        {files.pending ? 'Attaching…' : 'Attach'}
      </FilePickerButton>
      <Button type="submit" className="primary" disabled={!!problem || busy}>
        {capture.isPending ? 'Saving…' : <><span aria-hidden="true">↵</span> {label}</>}
      </Button>
    </div>
    {problem === 'tags' && <p className="field-error" role="alert">Tags must be 1–60 characters, at most 20.</p>}
    {files.error && <div className="notice" role="alert"><p>{uploadMessage(files.error)}</p>
      <Button onClick={files.retry}>Retry</Button> <Button onClick={files.reset}>Dismiss</Button></div>}
    {capture.error && <div className="notice"><p role="alert">{captureMessage(capture.error)}</p>
      {capture.error.retryable || capture.error.code === 'unavailable' ? <Button onClick={() => submit()}>Retry</Button> : null}</div>}
    {prompt && <div className="duplicate-prompt" role="alert">
      <p>A similar capture is already in Inbox: <strong>{prompt.existing.text ?? prompt.existing.url ?? prompt.existing.attachment?.name}</strong></p>
      <div className="form-actions">
        <Button onClick={() => choose('keep')} disabled={archive.isPending}>Keep both</Button>
        <Button onClick={() => choose('archive')} disabled={archive.isPending}>{archive.isPending ? 'Archiving…' : 'Archive new copy'}</Button>
      </div>
      {archive.error && <p className="field-error">Couldn’t archive the copy. Try again.</p>}
    </div>}
    <p className="muted small capture-status" role="status">{status}</p>
  </form>
}

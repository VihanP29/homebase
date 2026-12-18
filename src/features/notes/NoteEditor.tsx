// Owner: Agent B. Edits one shared note (title, plain Markdown body, privacy)
// with a revision check. Markdown is edited and shown as text; HTML in a note
// is never rendered or executed.
import { NoteResources } from '../library/NoteResources'
import { useEffect, useState, type DragEvent, type FormEvent } from 'react'
import { Button } from '../../components/ui'
import { href } from '../../app/routes'
import { AttachmentPreview, FilePickerButton, uploadMessage, useFileAttach } from '../capture/Attachments'
import type { CaptureError } from '../capture/client'
import { limits, type Note, type Privacy } from '../capture/contracts'
import { filesFrom } from '../capture/logic'
import { useArchiveNote, useAttachNote, useEditNote } from '../capture/query'

export function noteTitle(note: Note): string {
  if (note.title) return note.title
  if (note.privacy === 'private') return 'Private note'
  return note.body.split('\n').map(line => line.replace(/^#+\s*/, '').trim()).find(Boolean)?.slice(0, 80) ?? 'Untitled note'
}

export function noteMessage(error: CaptureError): string {
  if (error.code === 'conflict') return 'This note changed elsewhere. Your edits are still here.'
  if (error.field === 'title') return `Titles can be up to ${limits.noteTitleChars} characters.`
  if (error.field === 'body') return `Notes can be up to ${limits.noteBodyChars.toLocaleString()} characters.`
  if (error.code === 'not_found') return 'This note no longer exists.'
  if (error.code === 'unavailable') return 'Homebase couldn’t reach its local database. Your edits are still here; try again.'
  return 'The note couldn’t be saved. Your edits are still here; try again.'
}

type Fields = { title: string; body: string; privacy: Privacy }
const fields = (note: Note): Fields => ({ title: note.title ?? '', body: note.body, privacy: note.privacy })
const same = (a: Fields, b: Fields) => a.title === b.title && a.body === b.body && a.privacy === b.privacy

/** Draft state with a revision base: a save against a stale base is a conflict, never a silent overwrite. */
export function useNoteDraft(note: Note) {
  const [draft, setDraft] = useState(() => fields(note))
  const [base, setBase] = useState(() => ({ revision: note.revision, fields: fields(note) }))
  const edit = useEditNote()
  useEffect(() => {
    // Attachments or archive elsewhere bump the revision without touching these fields.
    if (note.revision !== base.revision && same(fields(note), base.fields)) setBase(current => ({ ...current, revision: note.revision }))
  }, [note, base])
  const dirty = !same(draft, base.fields)
  const tooLong = draft.title.trim().length > limits.noteTitleChars || draft.body.length > limits.noteBodyChars
  const set = (patch: Partial<Fields>) => { setDraft(current => ({ ...current, ...patch })); edit.reset() }
  const reload = () => { setDraft(fields(note)); setBase({ revision: note.revision, fields: fields(note) }); edit.reset() }
  const save = () => {
    if (!dirty || tooLong || edit.isPending) return
    edit.mutate({ id: note.id, expectedRevision: base.revision, title: draft.title.trim() || null, body: draft.body, privacy: draft.privacy },
      { onSuccess: saved => setBase({ revision: saved.revision, fields: fields(saved) }) })
  }
  return { draft, set, dirty, tooLong, save, reload, edit, revision: base.revision }
}

export function NoteEditor({ note, onClose }: { note: Note; onClose?: () => void }) {
  const { draft, set, dirty, tooLong, save, reload, edit, revision } = useNoteDraft(note)
  const archive = useArchiveNote()
  const attach = useAttachNote()
  const [revealed, setRevealed] = useState(note.privacy === 'standard')
  const files = useFileAttach(attachment => attach.mutate({ id: note.id, expectedRevision: note.revision, attachmentId: attachment.id }))
  const archived = note.archivedAt !== null
  const hidden = note.privacy === 'private' && !revealed && !dirty

  const submit = (event: FormEvent) => { event.preventDefault(); save() }
  const drop = (event: DragEvent) => {
    const [file] = filesFrom(event.dataTransfer)
    if (file && !archived) { event.preventDefault(); files.attach(file) }
  }

  return <aside className="inspector card note-editor" aria-label="Note" onDrop={drop}
    onDragOver={event => { if (event.dataTransfer.types.includes('Files')) event.preventDefault() }}>
    <div className="widget-header">
      <h2>{archived ? 'Archived note' : 'Note'}</h2>
      {onClose && <Button aria-label="Close note" onClick={onClose}>Close</Button>}
    </div>
    {hidden ? <div className="private-gate">
      <p className="muted">This private note’s content is hidden.</p>
      <Button onClick={() => setRevealed(true)}>Show note</Button>
    </div> : <form className="inspector-form" onSubmit={submit}>
      <fieldset disabled={archived} className="note-fields">
        <label>Title<input value={draft.title} maxLength={limits.noteTitleChars} placeholder="Untitled"
          onChange={event => set({ title: event.target.value })} /></label>
        <label>Note <span className="muted small">Plain Markdown text</span>
          <textarea className="note-body" rows={14} value={draft.body} maxLength={limits.noteBodyChars}
            onChange={event => set({ body: event.target.value })}
            onKeyDown={event => { if (event.key === 's' && (event.metaKey || event.ctrlKey)) { event.preventDefault(); save() } }} />
        </label>
        <label className="check-row"><span>Private note</span>
          <input type="checkbox" checked={draft.privacy === 'private'}
            onChange={event => set({ privacy: event.currentTarget.checked ? 'private' : 'standard' })} /></label>
      </fieldset>
      <div className="form-actions">
        {!archived && <Button type="submit" className="primary" disabled={!dirty || tooLong || edit.isPending}>
          {edit.isPending ? 'Saving…' : 'Save'}</Button>}
        <span className="muted small" role="status">{dirty ? 'Unsaved changes' : edit.isSuccess ? 'Saved' : ''}</span>
        <Button disabled={archive.isPending || (dirty && !archived)}
          title={dirty && !archived ? 'Save or discard your edits first' : undefined}
          onClick={() => archive.mutate({ id: note.id, expectedRevision: revision, archived: !archived })}>
          {archived ? 'Restore' : 'Archive'}</Button>
        {dirty && <Button onClick={reload}>Discard</Button>}
      </div>
      {(edit.error ?? archive.error) && <div className="notice"><p role="alert">{noteMessage((edit.error ?? archive.error)!)}</p>
        {(edit.error ?? archive.error)!.code === 'conflict' && <Button onClick={() => { reload(); archive.reset() }}>Discard my edits and load latest</Button>}</div>}
    </form>}
    {!hidden && <section className="inspector-section" aria-label="Attachments">
      <h3 className="section-label">Attachments</h3>
      {note.attachments.length === 0 && <p className="muted small">No files. Drop a file here or attach one.</p>}
      {note.attachments.map(attachment => <AttachmentPreview key={attachment.id} attachment={attachment} />)}
      {!archived && <FilePickerButton disabled={files.pending || attach.isPending} onFile={files.attach}>
        {files.pending || attach.isPending ? 'Attaching…' : 'Attach file'}</FilePickerButton>}
      {files.error && <p className="field-error" role="alert">{uploadMessage(files.error)}</p>}
      {attach.error && <p className="field-error" role="alert">{noteMessage(attach.error)}</p>}
    </section>}
    {note.sourceItemId && <p className="muted small">Created from an <a href={href('inbox', note.sourceItemId)}>Inbox capture</a>.</p>}
    {!hidden && <NoteResources noteId={note.id} readOnly={archived} />}
  </aside>
}

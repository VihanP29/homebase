// Owner: Agent B. Note widget: shows and inline-edits one shared note. It
// stores only the note id; the note itself lives in SQLite and is shared with
// the Notes workspace. Registration is done by the lead in WidgetHost.
import { useState } from 'react'
import { Button, ErrorNotice } from '../components/ui'
import { href } from '../app/routes'
import { useCaptureEvents, useCreateNote, useNotes } from '../features/capture/query'
import { isId } from '../lib/contracts'
import type { Note } from '../features/capture/contracts'
import { noteMessage, noteTitle, useNoteDraft } from '../features/notes/NoteEditor'
import type { WidgetDefinition } from './registry'
import '../features/notes/notes.css'

export type NoteWidgetConfig = { title: string; noteId: string | null }

const validTitle = (value: unknown): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= 60

export function decodeNoteWidget(version: number, input: unknown): NoteWidgetConfig | undefined {
  if (version !== 1 || input === null || typeof input !== 'object' || Array.isArray(input)) return
  const data = input as Record<string, unknown>
  if (Object.keys(data).length !== 2 || !validTitle(data.title) || !(data.noteId === null || isId(data.noteId))) return
  return { title: data.title, noteId: data.noteId }
}

function NotePicker({ notes, config, onConfigChange }: {
  notes: Note[]; config: NoteWidgetConfig; onConfigChange?: (config: NoteWidgetConfig) => void
}) {
  const create = useCreateNote()
  const [pendingId, setPendingId] = useState(() => crypto.randomUUID())
  const open = notes.filter(note => note.archivedAt === null)
  if (!onConfigChange) return <p className="muted">Choose a note for this widget in Customize, or <a href="#notes">open Notes</a>.</p>
  return <div className="note-widget">
    {open.length > 0 && <label className="stacked-field">Show note
      <select defaultValue="" onChange={event => { if (event.target.value) onConfigChange({ ...config, noteId: event.target.value }) }}>
        <option value="" disabled>Choose a note…</option>
        {open.map(note => <option key={note.id} value={note.id}>{noteTitle(note)}</option>)}
      </select>
    </label>}
    <Button disabled={create.isPending} onClick={() => create.mutate({ id: pendingId, title: config.title }, {
      onSuccess: note => { setPendingId(crypto.randomUUID()); onConfigChange({ ...config, noteId: note.id }) },
    })}>{create.isPending ? 'Creating…' : 'Create a new note'}</Button>
    {create.error && <p className="field-error" role="alert">{noteMessage(create.error)}</p>}
  </div>
}

function NoteBody({ note }: { note: Note }) {
  const { draft, set, dirty, tooLong, save, reload, edit } = useNoteDraft(note)
  const [editing, setEditing] = useState(false)
  const [revealed, setRevealed] = useState(false)
  if (note.privacy === 'private' && !revealed && !editing) return <div className="private-gate">
    <p className="muted">{noteTitle(note)} · content hidden</p>
    <Button onClick={() => setRevealed(true)}>Show</Button>
  </div>
  if (note.archivedAt !== null) return <p className="muted">This note is archived. <a href={href('notes', note.id)}>Restore it in Notes</a>.</p>
  if (!editing) return <div className="note-widget">
    {note.title && <strong>{note.title}</strong>}
    {note.body ? <p className="note-text">{note.body}</p> : <p className="muted">Empty note.</p>}
    {note.attachments.length > 0 && <span className="muted small">{note.attachments.length} attached file{note.attachments.length === 1 ? '' : 's'}</span>}
    <div className="form-actions">
      <Button onClick={() => setEditing(true)}>Edit</Button>
      <a className="muted small" href={href('notes', note.id)}>Open in Notes</a>
    </div>
  </div>
  return <form className="note-widget" onSubmit={event => { event.preventDefault(); save() }}>
    <textarea aria-label={`Edit ${noteTitle(note)}`} rows={6} value={draft.body} onChange={event => set({ body: event.target.value })}
      onKeyDown={event => { if (event.key === 'Escape' && !dirty) setEditing(false) }} />
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={!dirty || tooLong || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
      <Button onClick={() => { reload(); setEditing(false) }} disabled={edit.isPending}>{dirty ? 'Discard' : 'Done'}</Button>
      <span className="muted small" role="status">{edit.isSuccess && !dirty ? 'Saved' : ''}</span>
    </div>
    {edit.error && <div className="notice"><p role="alert">{noteMessage(edit.error)}</p>
      {edit.error.code === 'conflict' && <Button onClick={reload}>Load latest</Button>}</div>}
  </form>
}

export function NoteWidget({ config, onConfigChange }: {
  config: NoteWidgetConfig
  /** Provided by the widget host when it can persist a picked note id. */
  onConfigChange?: (config: NoteWidgetConfig) => void
}) {
  useCaptureEvents()
  const query = useNotes()
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading note…</p>
  if (config.noteId === null) return <NotePicker notes={query.data} config={config} onConfigChange={onConfigChange} />
  const note = query.data.find(item => item.id === config.noteId)
  if (!note) return <div className="note-widget">
    <p className="muted">The note shown here no longer exists. The widget’s settings are kept.</p>
    {onConfigChange && <NotePicker notes={query.data} config={config} onConfigChange={onConfigChange} />}
  </div>
  return <NoteBody key={note.id} note={note} />
}

export const noteWidget: WidgetDefinition<NoteWidgetConfig> = {
  id: 'note', title: 'Note', description: 'Show and edit one of your notes',
  category: 'customization', glyph: '✎', workspace: 'notes', version: 1, privacy: 'local',
  size: { minColumns: 2, defaultColumns: 3, maxColumns: 8, minRows: 3, defaultRows: 6, maxRows: 16 },
  decode: decodeNoteWidget, defaultConfig: () => ({ title: 'Note', noteId: null }), View: NoteWidget,
}

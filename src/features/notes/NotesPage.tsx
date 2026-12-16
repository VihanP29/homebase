// Owner: Agent B. Notes workspace: standalone notes list, create, edit,
// privacy and archive. `#notes/<id>` opens a note.
import { useMemo, useState } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { navigate, useLocation } from '../../app/routes'
import { useCaptureEvents, useCreateNote, useNotes } from '../capture/query'
import { NoteEditor, noteMessage, noteTitle } from './NoteEditor'
import './notes.css'

export default function NotesPage() {
  useCaptureEvents()
  const query = useNotes()
  const create = useCreateNote()
  const { param } = useLocation()
  const [showArchived, setShowArchived] = useState(false)
  const [pendingId, setPendingId] = useState(() => crypto.randomUUID())
  const notes = query.data
  const active = notes?.find(note => note.id === param)
  const visible = useMemo(() => notes?.filter(note => (note.archivedAt !== null) === showArchived) ?? [], [notes, showArchived])
  const archivedCount = notes?.filter(note => note.archivedAt !== null).length ?? 0

  const newNote = () => {
    if (create.isPending) return
    // The id is kept until success so a retry cannot create two notes.
    create.mutate({ id: pendingId }, {
      onSuccess: note => { setPendingId(crypto.randomUUID()); setShowArchived(false); navigate('notes', note.id) },
    })
  }

  return <div className={`tasks-layout notes-layout${active ? ' with-inspector' : ''}`}>
    <div className="page-column wide">
      <header className="page-header notes-header">
        <h1 tabIndex={-1}>Notes</h1>
        <Button className="primary" onClick={newNote} disabled={create.isPending}>{create.isPending ? 'Creating…' : 'New note'}</Button>
      </header>
      {create.error && <div className="notice"><p role="alert">{noteMessage(create.error)}</p><Button onClick={newNote}>Retry</Button></div>}
      <nav className="filter-bar" aria-label="Note views">
        <Button aria-pressed={!showArchived} onClick={() => setShowArchived(false)}>Notes</Button>
        <Button aria-pressed={showArchived} onClick={() => setShowArchived(true)}>Archived <span className="muted">{archivedCount}</span></Button>
      </nav>
      {!notes ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading notes…</p>
        : visible.length === 0
          ? <Card className="empty-state"><p className="muted">{showArchived ? 'No archived notes.'
            : 'No notes yet. Create one, or convert an Inbox capture into a note.'}</p></Card>
          : <ul className="task-list note-list">
            {visible.map(note => <li key={note.id} className={`note-row${note.id === param ? ' selected' : ''}`}>
              <button type="button" className="note-open" aria-current={note.id === param ? 'true' : undefined}
                onClick={() => navigate('notes', note.id)}>
                <span className="note-row-title">{noteTitle(note)}</span>
                <span className="muted small note-snippet">
                  {note.privacy === 'private' ? 'Private · content hidden' : note.body.replace(/\s+/g, ' ').slice(0, 140) || 'Empty note'}
                </span>
              </button>
              <span className="task-meta">
                {note.attachments.length > 0 && <span className="chip">{note.attachments.length} file{note.attachments.length === 1 ? '' : 's'}</span>}
                <span className="chip">{new Date(note.updatedAt).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}</span>
              </span>
            </li>)}
          </ul>}
      {param && notes && !active && <p className="notice" role="alert">That note no longer exists.</p>}
    </div>
    {active && <NoteEditor key={active.id} note={active} onClose={() => navigate('notes')} />}
  </div>
}

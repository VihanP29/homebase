import { useState, type ReactNode } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { MoreLink, NumberField, TaskRows, TitleField, WithTasks } from '../../widgets/common'
import type { WidgetSettingsProps, WidgetViewProps } from '../../widgets/registry'
import { decodeNoteWidget, type NoteWidgetConfig } from '../../widgets/NoteWidget'
import type { Note } from '../capture/contracts'
import { useCaptureEvents, useCreateNote, useNotes } from '../capture/query'
import { noteMessage, noteTitle, useNoteDraft } from '../notes/NoteEditor'
import { useTasks } from '../tasks/query'
import { type BoardConfig, type TaskConfig, dueWindows } from './config'
import { customTaskSelection, dueWindowLabels } from './logic'
import { useShortcutBoards } from './query'

export function ReadState({ label, error, retry }: { label: string; error: CommandError | null; retry: () => void }) {
  return error ? <ErrorNotice error={error}><Button onClick={retry}>Retry</Button></ErrorNotice>
    : <p className="muted" role="status">Loading {label}…</p>
}

function Choice({ label, value, options, empty, onChange }: {
  label: string; value: string | null; options: { id: string; name: string }[]
  empty: string; onChange: (value: string | null) => void
}) {
  return <label className="w-field">{label}
    <select value={value ?? ''} onChange={event => onChange(event.target.value || null)}>
      <option value="">{empty}</option>
      {value && !options.some(option => option.id === value) && <option value={value}>Unavailable selection</option>}
      {options.map(option => <option key={option.id} value={option.id}>{option.name}</option>)}
    </select>
  </label>
}

export function BoardShortcuts({ config }: WidgetViewProps<BoardConfig>) {
  const boards = useShortcutBoards()
  if (!boards.data) return <ReadState label="boards" error={boards.error} retry={() => void boards.refetch()} />
  const selected = config.boardIds.map(id => boards.data.find(board => board.id === id))
  if (selected.length === 0) return <p className="muted">Choose boards in this widget’s settings. <a href={href('boards')}>Open Boards</a></p>
  return <ul className="utility-list">{selected.map((board, index) => <li key={config.boardIds[index]}>
    {board ? <a href={href('boards', board.id)}>{board.title}</a> : <span className="muted">Board unavailable</span>}
    {board?.parentTitle && <small className="muted">{board.parentTitle}</small>}
  </li>)}</ul>
}

export function BoardSettings({ config, onChange }: WidgetSettingsProps<BoardConfig>) {
  const boards = useShortcutBoards()
  const [add, setAdd] = useState<string | null>(null)
  const available = boards.data?.filter(board => !config.boardIds.includes(board.id)) ?? []
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    {!boards.data ? <ReadState label="boards" error={boards.error} retry={() => void boards.refetch()} /> : <>
      {config.boardIds.length > 0 && <ul className="utility-list">{config.boardIds.map(id => {
        const title = boards.data.find(board => board.id === id)?.title ?? 'Unavailable board'
        return <li key={id}><span>{title}</span>
          <Button onClick={() => onChange({ ...config, boardIds: config.boardIds.filter(boardId => boardId !== id) })}
            aria-label={`Remove ${title}`}>Remove</Button>
        </li>
      })}</ul>}
      {available.length > 0 && config.boardIds.length < 20 && <>
        <Choice label="Board" value={add} empty="Choose a board" onChange={setAdd}
          options={available.map(board => ({ id: board.id, name: board.parentTitle ? `${board.parentTitle} / ${board.title}` : board.title }))} />
        <Button disabled={!available.some(board => board.id === add)} onClick={() => {
          if (add) onChange({ ...config, boardIds: [...config.boardIds, add] })
          setAdd(null)
        }}>Add shortcut</Button>
      </>}
      {boards.data.length === 0 && <p className="muted">Create a board in <a href={href('boards')}>Boards</a> to add a shortcut.</p>}
    </>}
  </>
}

export function CustomTaskList({ config }: WidgetViewProps<TaskConfig>) {
  return <WithTasks>{({ overview, lists, today }) => {
    const matches = customTaskSelection(overview, config, today)
    const tasks = matches.slice(0, config.limit)
    return tasks.length === 0
      ? <p className="muted">No open tasks match these filters. <a href={href('tasks')}>Open Tasks</a></p>
      : <><TaskRows tasks={tasks} lists={lists} today={today} label={config.title} />
        <MoreLink hidden={matches.length - tasks.length} /></>
  }}</WithTasks>
}

export function CustomTaskSettings({ config, onChange }: WidgetSettingsProps<TaskConfig>) {
  const tasks = useTasks()
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    {!tasks.data ? <ReadState label="task filters" error={tasks.error} retry={() => void tasks.refetch()} /> : <>
      <Choice label="Area" value={config.areaId} options={tasks.data.areas} empty="Any area"
        onChange={areaId => onChange({ ...config, areaId, listId: null })} />
      <Choice label="List" value={config.listId} options={tasks.data.lists.filter(list => !config.areaId || list.areaId === config.areaId)}
        empty="Any list" onChange={listId => onChange({ ...config, listId })} />
      <Choice label="Tag" value={config.tagId} options={tasks.data.tags} empty="Any tag"
        onChange={tagId => onChange({ ...config, tagId })} />
    </>}
    <label className="w-field">Due window
      <select value={config.window} onChange={event => {
        const window = dueWindows.find(window => window === event.target.value)
        if (window) onChange({ ...config, window })
      }}>
        {dueWindows.map(window => <option key={window} value={window}>{dueWindowLabels[window]}</option>)}
      </select>
    </label>
    <label className="w-field">Priority
      <select value={config.priority} onChange={event => {
        const priority = (['any', 'none', 1, 2, 3] as const).find(priority => String(priority) === event.target.value)
        if (priority !== undefined) onChange({ ...config, priority })
      }}>
        <option value="any">Any priority</option><option value="none">No priority</option>
        <option value={1}>High</option><option value={2}>Medium</option><option value={3}>Low</option>
      </select>
    </label>
    <NumberField label="Tasks shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
  </>
}

export { decodeNoteWidget, type NoteWidgetConfig }
export const noteOptionTitle = (note: Note) => note.privacy === 'private' ? 'Private note' : noteTitle(note)
const noteOptions = (notes: Note[]) => notes.filter(note => note.archivedAt === null)
  .map(note => ({ id: note.id, name: noteOptionTitle(note) }))

export function NoteSettings({ config, onChange }: WidgetSettingsProps<NoteWidgetConfig>) {
  useCaptureEvents()
  const notes = useNotes()
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    {!notes.data ? <ReadState label="notes" error={notes.error} retry={() => void notes.refetch()} />
      : <Choice label="Note" value={config.noteId} options={noteOptions(notes.data)} empty="Choose a note"
          onChange={noteId => onChange({ ...config, noteId })} />}
    <a href={href('notes')}>Open Notes</a>
  </>
}

function ChooseNote({ config, onConfigChange, notes }: WidgetViewProps<NoteWidgetConfig> & { notes: Note[] }) {
  const create = useCreateNote()
  const [id, setId] = useState<string>()
  if (!onConfigChange) return <p className="muted">Choose a note in this widget’s settings.</p>
  return <div className="note-widget">
    {config.noteId && <p className="muted">The selected note is unavailable.</p>}
    <Choice label="Show note" value={null} options={noteOptions(notes)} empty="Choose a note"
      onChange={noteId => onConfigChange({ ...config, noteId })} />
    <Button disabled={create.isPending} onClick={() => {
      const noteId = id ?? crypto.randomUUID()
      setId(noteId)
      create.mutate({ id: noteId, title: config.title }, {
        onSuccess: note => { setId(undefined); onConfigChange({ ...config, noteId: note.id }) },
      })
    }}>{create.isPending ? 'Creating…' : 'Create note'}</Button>
    {create.error && <p role="alert" className="w-field-error">{noteMessage(create.error)}</p>}
  </div>
}

function NoteFields({ note, hide }: { note: Note; hide?: () => void }) {
  const form = useNoteDraft(note)
  const [editing, setEditing] = useState(false)
  let content: ReactNode
  if (editing) {
    content = <form className="note-widget" onSubmit={event => { event.preventDefault(); form.save() }}>
      <textarea aria-label="Note text" rows={6} value={form.draft.body} onChange={event => form.set({ body: event.target.value })} />
      <div className="form-actions">
        <Button type="submit" className="primary" disabled={!form.dirty || form.tooLong || form.edit.isPending}>
          {form.edit.isPending ? 'Saving…' : 'Save'}
        </Button>
        <Button disabled={form.edit.isPending} onClick={() => { form.reload(); setEditing(false) }}>{form.dirty ? 'Discard' : 'Done'}</Button>
        {form.edit.isSuccess && !form.dirty && <span className="muted" role="status">Saved</span>}
      </div>
      {form.tooLong && <p role="alert" className="w-field-error">This note is too long.</p>}
      {form.edit.error && <div className="notice">
        <p role="alert">{noteMessage(form.edit.error)}</p>
        {form.edit.error.code === 'conflict' && <Button onClick={form.reload}>Load latest</Button>}
      </div>}
    </form>
  } else {
    content = <>
      {note.title && <strong>{note.title}</strong>}
      {note.body ? <p className="note-text">{note.body}</p> : <p className="muted">Empty note.</p>}
      {note.attachments.length > 0 && <span className="muted small">{note.attachments.length} attached files</span>}
      <div className="form-actions">
        <Button onClick={() => { form.reload(); setEditing(true) }}>Edit</Button>
        <a href={href('notes', note.id)}>Open in Notes</a>
        {hide && <Button onClick={hide}>Hide</Button>}
      </div>
    </>
  }
  return <div className="note-widget">{content}</div>
}

function PrivateNote({ note }: { note: Note }) {
  const [visible, setVisible] = useState(false)
  return visible ? <NoteFields note={note} hide={() => setVisible(false)} />
    : <div className="private-gate"><p className="muted">Private note</p><Button onClick={() => setVisible(true)}>Show private note</Button></div>
}

export function SharedNote(props: WidgetViewProps<NoteWidgetConfig>) {
  useCaptureEvents()
  const notes = useNotes()
  if (!notes.data) return <ReadState label="note" error={notes.error} retry={() => void notes.refetch()} />
  const note = notes.data.find(note => note.id === props.config.noteId)
  if (!note) return <ChooseNote {...props} notes={notes.data} />
  if (note.archivedAt !== null) return <p className="muted">This note is archived. <a href={href('notes', note.id)}>Open Notes</a></p>
  return note.privacy === 'private' ? <PrivateNote key={note.id} note={note} /> : <NoteFields key={note.id} note={note} />
}

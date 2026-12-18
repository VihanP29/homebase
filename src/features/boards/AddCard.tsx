// "+ Add card": create a card of any kind, create a canonical task, note or
// sub-board on the board, or place an existing entity (owner: Agent I).
import { ResourcePicker } from '../resources/ResourcePicker'
import { useDeferredValue, useId, useState, type FormEvent } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { FilePickerButton, uploadMessage, useFileAttach } from '../capture/Attachments'
import { localReadOptions } from '../settings/query'
import { Dialog } from '../home/Dialog'
import { boardClient } from './client'
import { limits, type ItemKind, type NewItem, type Placeable, type PlaceableQuery } from './contracts'
import { defaultSize } from './geometry'
import { kindGlyphs, kindLabels } from './labels'
import { useBoardWrite } from './query'

type Pickable = PlaceableQuery['entityType']

const liveKinds: ItemKind[] = ['task', 'note', 'board', 'resource', 'attachment', 'milestone', 'project', 'inbox_item',
  'learning_topic', 'explore_item', 'collection']
const contentKinds: ItemKind[] = ['label', 'column', 'group', 'code', 'table', 'shape', 'decision_log']
const creatable = new Set<ItemKind>(['task', 'note', 'board'])

/** Searchable list of existing entities of one type (radio group). */
export function Picker({ entityType, boardId, value, onChange, label }: {
  entityType: Pickable; boardId?: string; value: string | null; onChange: (id: string) => void; label: string
}) {
  const [query, setQuery] = useState('')
  const deferred = useDeferredValue(query.trim())
  const name = useId()
  const results = useQuery<Placeable[], CommandError>({
    ...localReadOptions, refetchOnWindowFocus: false,
    queryKey: ['boards', 'placeable', entityType, deferred, boardId ?? ''],
    queryFn: () => boardClient.placeable({ entityType, query: deferred, boardId }),
  })
  return <div className="board-picker">
    <input type="search" value={query} placeholder={`Search ${label.toLowerCase()}…`} aria-label={`Search ${label.toLowerCase()}`}
      maxLength={200} onChange={event => setQuery(event.target.value)} />
    {results.error ? <ErrorNotice error={results.error}><Button onClick={() => void results.refetch()}>Retry</Button></ErrorNotice>
      : !results.data ? <p role="status" className="muted small">Searching…</p>
      : results.data.length === 0 ? <p role="status" className="muted small">{deferred ? 'Nothing matches.' : `No ${label.toLowerCase()} yet.`}</p>
      : <fieldset className="board-picker-list">
        <legend className="board-sr-only">{label}</legend>
        {results.data.map(option => <label key={option.id} className={option.id === value ? 'selected' : undefined}>
          <input type="radio" name={name} checked={option.id === value} onChange={() => onChange(option.id)} />
          <span>{option.title}</span><span className="muted small">{option.subtitle}</span>
        </label>)}
      </fieldset>}
  </div>
}

function initialContent(kind: ItemKind, text: string): unknown {
  const title = text.trim()
  switch (kind) {
    case 'label': return { text: title, style: 'text' }
    case 'column': case 'group': return { title }
    case 'code': return { title, language: '', code: '' }
    case 'table': return { title, columns: ['Column 1', 'Column 2'], rows: [['', '']] }
    case 'shape': return { text: title, shape: 'rounded', tone: 'neutral' }
    case 'decision_log': return { title, entries: [] }
    default: return undefined
  }
}

const needsText = new Set<ItemKind>(['label', 'column', 'group', 'decision_log'])
const textLabel: Partial<Record<ItemKind, string>> = {
  label: 'Text', column: 'Column title', group: 'Group title', decision_log: 'Log title', code: 'Snippet title (optional)',
  table: 'Table title (optional)', shape: 'Shape text',
}

export function AddCardDialog({ boardId, spot, onClose, onAdded, initialKind }: {
  boardId: string
  /** A free top-left position for a card of this size. */
  spot: (size: { width: number; height: number }) => { x: number; y: number }
  onClose: () => void
  onAdded?: (itemId: string) => void
  initialKind?: ItemKind
}) {
  const [kind, setKind] = useState<ItemKind | null>(initialKind ?? null)
  const [mode, setMode] = useState<'new' | 'existing'>('new')
  const [text, setText] = useState('')
  const [body, setBody] = useState('')
  const [due, setDue] = useState('')
  const [target, setTarget] = useState<string | null>(null)
  // Client ids are fixed per dialog so a retried create returns the same records.
  const [ids] = useState(() => ({ item: crypto.randomUUID(), entity: crypto.randomUUID() }))
  const createItem = useBoardWrite(boardClient.createItem, { tasks: true, capture: true })
  const createBoard = useBoardWrite(boardClient.create)
  const error: CommandError | null = createItem.error ?? createBoard.error
  const pending = createItem.isPending || createBoard.isPending
  const file = useFileAttach(attachment => place({ targetId: attachment.id }))

  function place(extra: Partial<NewItem>) {
    if (!kind) return
    const size = defaultSize(kind)
    const item: NewItem = { id: ids.item, boardId, kind, ...size, ...spot(size), ...extra }
    createItem.mutate(item, { onSuccess: created => { onAdded?.(created.id); onClose() } })
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    if (!kind || pending) return
    const existing = mode === 'existing' || !creatable.has(kind)
    if (kind === 'board' && !existing) {
      const size = defaultSize('board')
      const position = spot(size)
      createBoard.mutate({ id: ids.entity, title: text.trim(), parentBoardId: boardId, card: { itemId: ids.item, ...position } },
        { onSuccess: () => { onAdded?.(ids.item); onClose() } })
    } else if (kind === 'task' && !existing) {
      place({ newTask: { id: ids.entity, title: text.trim(), ...(due ? { dueDate: due } : {}) } })
    } else if (kind === 'note' && !existing) {
      place({ newNote: { id: ids.entity, ...(text.trim() ? { title: text.trim() } : {}), body } })
    } else if (liveKinds.includes(kind)) {
      if (target) place({ targetId: target })
    } else {
      place({ content: initialContent(kind, text) })
    }
  }

  const titleId = useId()
  if (!kind) return <Dialog title="Add card" onClose={onClose} className="board-dialog"
    actions={<Button onClick={onClose}>Cancel</Button>}>
    <p className="muted small">Cards for tasks, notes and other records show the real record: changes appear everywhere it lives.</p>
    {([['Live records', liveKinds], ['Board content', contentKinds]] as const).map(([heading, kinds]) => <section key={heading}>
      <h3 className="board-dialog-heading">{heading}</h3>
      <div className="board-kind-grid">
        {kinds.map(option => <button key={option} type="button" className="button board-kind" onClick={() => setKind(option)}>
          <span aria-hidden="true">{kindGlyphs[option]}</span> {kindLabels[option]}
        </button>)}
      </div>
    </section>)}
  </Dialog>

  const existing = mode === 'existing' || !creatable.has(kind)
  const pickable = kind !== 'attachment' && liveKinds.includes(kind)
  const valid = kind === 'attachment' ? false
    : existing && pickable ? target !== null
    : kind === 'task' || kind === 'board' ? text.trim() !== ''
    : needsText.has(kind) ? text.trim() !== '' : true
  return <Dialog title={`Add ${kindLabels[kind].toLowerCase()}`} onClose={onClose} className="board-dialog"
    actions={<>
      <Button onClick={() => { setKind(null); setTarget(null); createItem.reset(); createBoard.reset() }}>Back</Button>
      <Button onClick={onClose}>Cancel</Button>
      {kind !== 'attachment' && <Button className="primary" type="submit" form={titleId} disabled={!valid || pending}>
        {pending ? 'Adding…' : 'Add card'}</Button>}
    </>}>
    <form id={titleId} className="board-form" onSubmit={submit}>
      {creatable.has(kind) && <div className="board-segmented" role="group" aria-label="Card source">
        <Button aria-pressed={mode === 'new'} onClick={() => setMode('new')}>New {kindLabels[kind].toLowerCase()}</Button>
        <Button aria-pressed={mode === 'existing'} onClick={() => setMode('existing')}>Place existing</Button>
      </div>}
      {kind === 'attachment' ? <div className="board-upload">
        <p className="muted small">The file is copied into Homebase’s managed storage and backed up with your data.</p>
        <FilePickerButton onFile={file.attach} disabled={file.pending || createItem.isPending}>
          {file.pending ? 'Storing file…' : 'Choose image or file'}</FilePickerButton>
        {file.error && <p role="alert" className="board-field-error">{uploadMessage(file.error)} <Button onClick={file.retry}>Retry</Button></p>}
      </div>
      : existing && pickable ? <>
        {kind === 'inbox_item' && <p className="muted small">Place a capture to sort it on the board, then make it a task or note from its card.</p>}
        {kind === 'resource'
          // The shared Library picker (Agent J): find a resource, or add a link or file.
          ? <>
            <ResourcePicker label={kindLabels[kind]} onPick={resourceId => setTarget(resourceId)} />
            {target && <p className="muted small" role="status">Resource selected. Choose Add card to place it.</p>}
          </>
          : <Picker entityType={kind as Pickable} boardId={boardId} value={target} onChange={setTarget} label={kindLabels[kind]} />}
      </>
      : <>
        {(kind === 'task' || kind === 'note' || kind === 'board' || textLabel[kind]) && <label className="board-field">
          <span>{kind === 'task' ? 'Task title' : kind === 'note' ? 'Note title (optional)' : kind === 'board' ? 'Board title' : textLabel[kind]}</span>
          {kind === 'label'
            ? <textarea value={text} rows={3} maxLength={limits.label} autoFocus onChange={event => setText(event.target.value)} />
            : <input value={text} maxLength={kind === 'task' ? 500 : limits.title} autoFocus onChange={event => setText(event.target.value)} />}
        </label>}
        {kind === 'task' && <>
          <label className="board-field"><span>Due date (optional)</span>
            <input type="date" value={due} onChange={event => setDue(event.target.value)} /></label>
          <p className="muted small">A normal task: it appears in Tasks, Today and widgets, and belongs to this board’s project.</p>
        </>}
        {kind === 'note' && <label className="board-field"><span>Note</span>
          <textarea value={body} rows={5} maxLength={100_000} onChange={event => setBody(event.target.value)} /></label>}
        {kind === 'board' && <p className="muted small">A nested board inside this one. Its card shows how many cards it holds.</p>}
      </>}
      {error && <ErrorNotice error={error} />}
    </form>
  </Dialog>
}

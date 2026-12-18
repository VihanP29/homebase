// One board: breadcrumbs, toolbar, canvas or list, add card, expanded view,
// selection actions and board management (owner: Agent I).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { openExternal } from '../../lib/native'
import { href, navigate } from '../../app/routes'
import { ConfirmDialog, Dialog } from '../home/Dialog'
import { AddCardDialog, Picker } from './AddCard'
import { BoardCanvas } from './BoardCanvas'
import type { CardActions } from './cards'
import { boardClient } from './client'
import {
  connectorStyles, isContainerKind, type BoardView, type ConnectorStyle, type Item, type ItemChange, type Template, type Viewport,
} from './contracts'
import { ExpandedCard, type PlacementActions } from './ExpandedCard'
import { frameAround, freeSpot, stackZ, viewCenter } from './geometry'
import { ItemList, type ConnectorActions } from './ItemList'
import { cardCount, itemTitle } from './labels'
import { boardKey, useBoard, useBoardTaskStatus, useBoardWrite, useUpdateItems } from './query'

const viewModeKey = 'homebase.boards.view'
const readMode = (): 'canvas' | 'list' => {
  try { return localStorage.getItem(viewModeKey) === 'list' ? 'list' : 'canvas' } catch { return 'canvas' }
}

const templateLabels: Record<Template, [string, string]> = {
  software_project: ['Software project', 'Overview, Kanban columns, a decision log and nested boards for architecture, testing, research and future features.'],
  architecture: ['Architecture sketch', 'Connected shapes for client, API, worker and database inside a group.'],
  blank: ['Blank board', 'Start empty and add cards yourself.'],
}

/** Serializes batched geometry writes: one in flight, later changes merged and re-based on confirmed revisions. */
function useCommitQueue(boardId: string) {
  const client = useQueryClient()
  const update = useUpdateItems(boardId)
  const queue = useRef({ changes: new Map<string, ItemChange>(), waiters: [] as (() => void)[] })
  const flying = useRef(false)
  const flush = useRef<() => void>(() => {})
  flush.current = () => {
    if (flying.current || queue.current.changes.size === 0) return
    const revisions = new Map(client.getQueryData<BoardView>(boardKey(boardId))?.items.map(item => [item.id, item.revision]))
    const { changes, waiters } = queue.current
    queue.current = { changes: new Map(), waiters: [] }
    const batch = [...changes.values()].filter(change => revisions.has(change.id))
      .map(change => ({ ...change, expectedRevision: revisions.get(change.id)! }))
    if (batch.length === 0) { waiters.forEach(done => done()); return }
    flying.current = true
    update.mutate({ boardId, changes: batch }, {
      onSettled: () => { flying.current = false; waiters.forEach(done => done()); flush.current() },
    })
  }
  const commit = useCallback((changes: ItemChange[]) => new Promise<void>(resolve => {
    for (const change of changes) queue.current.changes.set(change.id, { ...queue.current.changes.get(change.id), ...change })
    queue.current.waiters.push(resolve)
    flush.current()
  }), [])
  return { commit, error: update.error, reset: update.reset }
}

function Breadcrumbs({ view }: { view: BoardView }) {
  return <nav aria-label="Board path" className="board-crumbs">
    <ol>
      <li><a href={href('boards')}>Boards</a></li>
      {view.board.projectId && <li><a href={href('projects', view.board.projectId)}>{view.board.projectName ?? 'Project'}</a></li>}
      {view.crumbs.map((crumb, index) => index === view.crumbs.length - 1
        ? <li key={crumb.id} aria-current="page">{crumb.title}</li>
        : <li key={crumb.id}><a href={href('boards', crumb.id)}>{crumb.title}</a></li>)}
    </ol>
  </nav>
}

function MoveDialog({ view, onClose }: { view: BoardView; onClose: () => void }) {
  const [parent, setParent] = useState<string | null>(null)
  const [root, setRoot] = useState(false)
  const [cardId] = useState(() => crypto.randomUUID())
  const move = useBoardWrite(boardClient.move)
  const message = move.error?.code === 'validation' && move.error.field === 'parentBoardId'
    ? 'A board can’t move inside itself or one of its sub-boards, or nest deeper than 32 levels.' : null
  return <Dialog title={`Move “${view.board.title}”`} onClose={onClose} className="board-dialog" actions={<>
    <Button onClick={onClose}>Cancel</Button>
    <Button className="primary" disabled={(!parent && !root) || move.isPending} onClick={() => move.mutate({
      id: view.board.id, expectedRevision: view.board.revision, parentBoardId: root ? null : parent,
      ...(root ? {} : { card: { itemId: cardId, x: 0, y: 0 } }),
    }, { onSuccess: onClose })}>{move.isPending ? 'Moving…' : 'Move board'}</Button>
  </>}>
    <p className="muted small">Its cards and sub-boards move with it. Its card on the current parent moves to the new one.</p>
    {view.board.parentBoardId && <label className="board-check"><input type="checkbox" checked={root} onChange={event => setRoot(event.target.checked)} />
      Make it a custom space (top level)</label>}
    {!root && <Picker entityType="board" boardId={view.board.id} value={parent} onChange={setParent} label="Boards" />}
    {message ? <p role="alert" className="board-field-error">{message}</p> : move.error && <ErrorNotice error={move.error} />}
  </Dialog>
}

function Rename({ view, onDone }: { view: BoardView; onDone: () => void }) {
  const [title, setTitle] = useState(view.board.title)
  const rename = useBoardWrite(boardClient.rename)
  return <form className="board-rename" onSubmit={event => {
    event.preventDefault()
    if (title.trim()) rename.mutate({ id: view.board.id, expectedRevision: view.board.revision, title }, { onSuccess: onDone })
  }}>
    <input aria-label="Board title" value={title} maxLength={200} autoFocus onChange={event => setTitle(event.target.value)}
      onKeyDown={event => { if (event.key === 'Escape') onDone() }} />
    <Button type="submit" className="primary" disabled={!title.trim() || rename.isPending}>Save</Button>
    <Button onClick={onDone}>Cancel</Button>
    {rename.error && <ErrorNotice error={rename.error} />}
  </form>
}

function Templates({ boardId }: { boardId: string }) {
  const [operations] = useState(() => new Map<Template, string>())
  const apply = useBoardWrite(boardClient.applyTemplate)
  const run = (template: Template) => {
    if (!operations.has(template)) operations.set(template, crypto.randomUUID())
    apply.mutate({ boardId, template, operationId: operations.get(template)! })
  }
  return <div className="board-templates">
    <h2>This board is empty</h2>
    <p className="muted">Start from a template. Templates add cards, columns and sub-boards only; no sample tasks.</p>
    <div className="board-template-grid">
      {(['software_project', 'architecture'] as const).map(template => <button key={template} type="button" className="board-template"
        disabled={apply.isPending} onClick={() => run(template)}>
        <strong>{templateLabels[template][0]}</strong><span className="muted small">{templateLabels[template][1]}</span>
      </button>)}
    </div>
    {apply.error && <ErrorNotice error={apply.error}><Button onClick={() => apply.reset()}>Dismiss</Button></ErrorNotice>}
  </div>
}

function ConnectorBar({ view, id, actions }: { view: BoardView; id: string; actions: ConnectorActions }) {
  const connector = view.connectors.find(item => item.id === id)
  const [label, setLabel] = useState(connector?.label ?? '')
  if (!connector) return null
  return <div className="board-selection" role="toolbar" aria-label="Selected connector">
    <span>Connector</span>
    <input aria-label="Connector label" value={label} maxLength={200} placeholder="Label" onChange={event => setLabel(event.target.value)} />
    <select aria-label="Connector style" value={connector.style} onChange={event => actions.edit(connector.id, label, event.target.value as ConnectorStyle)}>
      {connectorStyles.map(style => <option key={style} value={style}>{style}</option>)}
    </select>
    <Button disabled={label.trim() === connector.label} onClick={() => actions.edit(connector.id, label, connector.style)}>Save label</Button>
    <Button className="danger" onClick={() => actions.remove(connector.id)}>Delete connector</Button>
  </div>
}

export function BoardScreen({ boardId }: { boardId: string }) {
  const board = useBoard(boardId)
  const [mode, setMode] = useState(readMode)
  const [snapping, setSnapping] = useState(true)
  const [connecting, setConnecting] = useState(false)
  const [selection, setSelection] = useState<ReadonlySet<string>>(new Set())
  const [connector, setConnector] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [expanded, setExpanded] = useState<string | null>(null)
  const [renaming, setRenaming] = useState(false)
  const [moving, setMoving] = useState(false)
  const [archiving, setArchiving] = useState(false)
  const [removing, setRemoving] = useState<Item[] | null>(null)
  const [status, setStatus] = useState('')
  const center = useRef<{ x: number; y: number } | null>(null)
  const viewportTimer = useRef<number | undefined>(undefined)
  const conversions = useRef(new Map<string, string>())

  const { commit, error: moveError, reset: resetMove } = useCommitQueue(boardId)
  const taskStatus = useBoardTaskStatus()
  const remove = useBoardWrite(boardClient.removeItems)
  const convert = useBoardWrite(boardClient.convertInbox, { tasks: true, capture: true })
  const createItem = useBoardWrite(boardClient.createItem)
  const pin = useBoardWrite(boardClient.setPinned)
  const archive = useBoardWrite(boardClient.setArchived)
  const createConnector = useBoardWrite(boardClient.createConnector)
  const editConnector = useBoardWrite(boardClient.editConnector)
  const deleteConnector = useBoardWrite(boardClient.deleteConnector)
  const writeError: CommandError | null = moveError ?? taskStatus.error ?? remove.error ?? convert.error ?? createItem.error
    ?? pin.error ?? archive.error ?? createConnector.error ?? editConnector.error ?? deleteConnector.error

  useEffect(() => { try { localStorage.setItem(viewModeKey, mode) } catch { /* Preference only. */ } }, [mode])
  useEffect(() => () => window.clearTimeout(viewportTimer.current), [])

  const view = board.data
  const readOnly = !view || view.board.archivedAt !== null

  const removeItems = useCallback((items: Item[]) => {
    if (!view || items.length === 0) return
    remove.mutate({ boardId, items: items.map(item => ({ id: item.id, expectedRevision: item.revision })) }, {
      onSuccess: () => {
        setSelection(new Set())
        setExpanded(current => items.some(item => item.id === current) ? null : current)
        const kept = items.filter(item => item.state !== 'content').length
        setStatus(items.length === 1
          ? kept ? `Removed “${itemTitle(items[0])}” from this board. The original is unchanged.` : 'Card removed.'
          : `Removed ${items.length} cards from this board.${kept ? ' Linked records are unchanged.' : ''}`)
      },
    })
  }, [boardId, remove, view])

  const placement = useMemo<PlacementActions>(() => ({
    remove: item => removeItems([item]),
    stack: (item, front) => { if (view) void commit([{ id: item.id, expectedRevision: item.revision, z: stackZ(view.items, front) }]) },
    leaveContainer: item => void commit([{ id: item.id, expectedRevision: item.revision, parentItemId: null }]),
  }), [commit, removeItems, view])

  const cardActions = useMemo<Pick<CardActions, 'open' | 'toggleTask' | 'convertInbox' | 'openLink'>>(() => ({
    open: item => setExpanded(item.id),
    toggleTask: item => {
      if (item.entity?.type !== 'task') return
      taskStatus.mutate({ taskId: item.entity.id, status: item.entity.status === 'completed' ? 'open' : 'completed', operationId: crypto.randomUUID() })
    },
    convertInbox: (item, target) => {
      if (item.entity?.type !== 'inbox_item') return
      const key = `${item.id}:${target}`
      if (!conversions.current.has(key)) conversions.current.set(key, crypto.randomUUID())
      convert.mutate({
        boardId, itemId: item.id, inboxItemId: item.entity.id, target, operationId: conversions.current.get(key)!,
        x: item.x, y: item.y, width: item.width, height: target === 'task' ? Math.max(64, item.height) : Math.max(160, item.height),
      }, { onSuccess: () => setStatus(`Converted into a ${target}. The original capture is kept in the Inbox history.`) })
    },
    openLink: url => { void openExternal(url).catch(() => setStatus('Couldn’t open the link. Check that it is a web address.')) },
  }), [boardId, convert, taskStatus])

  const connectorActions = useMemo<ConnectorActions>(() => ({
    create: (from, to, style) => createConnector.mutate({ id: crypto.randomUUID(), boardId, fromItemId: from, toItemId: to, style }),
    edit: (id, label, style) => {
      const current = view?.connectors.find(item => item.id === id)
      if (current) editConnector.mutate({ id, expectedRevision: current.revision, label, style })
    },
    remove: id => {
      const current = view?.connectors.find(item => item.id === id)
      if (current) deleteConnector.mutate({ id, expectedRevision: current.revision }, { onSuccess: () => setConnector(null) })
    },
  }), [boardId, createConnector, deleteConnector, editConnector, view])

  const saveViewport = useCallback((viewport: Viewport) => {
    window.clearTimeout(viewportTimer.current)
    viewportTimer.current = window.setTimeout(() => {
      // View state only: a failed save keeps the previous position and is not worth an alert.
      void boardClient.saveViewport(boardId, viewport).catch(() => {})
    }, 600)
  }, [boardId])

  if (board.isPending) return <section aria-labelledby="board-title" className="board-page">
    <h1 id="board-title" tabIndex={-1} className="board-sr-only">Board</h1>
    <p role="status" className="muted">Opening board…</p>
  </section>
  if (!view) return <section aria-labelledby="board-title" className="board-page">
    <h1 id="board-title" tabIndex={-1}>Board</h1>
    {board.error?.code === 'not_found' || board.error?.code === 'validation'
      ? <div className="notice"><p role="alert">This board doesn’t exist.</p><a href={href('boards')}>Back to Boards</a></div>
      : board.error && <ErrorNotice error={board.error}><Button onClick={() => void board.refetch()}>Retry</Button></ErrorNotice>}
  </section>

  const spot = (size: { width: number; height: number }) => {
    const origin = center.current ?? viewCenter(view.viewport, 900, 560)
    return freeSpot(view.items, size, { x: origin.x - size.width / 2, y: origin.y - size.height / 2 })
  }
  const selected = view.items.filter(item => selection.has(item.id))
  const expandedItem = view.items.find(item => item.id === expanded)

  function groupSelected() {
    const members = selected.filter(item => !isContainerKind(item.kind))
    const frame = frameAround(members)
    if (!frame || !view) return
    const id = crypto.randomUUID()
    createItem.mutate({ id, boardId, kind: 'group', ...frame, content: { title: 'Group' } }, {
      onSuccess: group => {
        void commit(members.map(item => ({ id: item.id, expectedRevision: item.revision, parentItemId: group.id })))
        setSelection(new Set([group.id]))
        setStatus(`Grouped ${members.length} cards. Moving the group moves them together.`)
      },
    })
  }

  function askRemove(items: Item[]) {
    if (items.some(item => item.state === 'content')) setRemoving(items)
    else removeItems(items)
  }

  const meta = [view.isProjectRoot ? 'Project board' : view.board.kind === 'project' ? 'Project sub-board' : view.board.parentBoardId ? 'Sub-board' : 'Custom space',
    cardCount(view.board.cardCount), view.board.childCount > 0 && `${view.board.childCount} nested ${view.board.childCount === 1 ? 'board' : 'boards'}`]
    .filter(Boolean).join(' · ')

  return <section aria-labelledby="board-title" className="board-page">
    <Breadcrumbs view={view} />
    <header className="board-header">
      <div>
        {renaming ? <Rename view={view} onDone={() => setRenaming(false)} />
          : <h1 id="board-title" tabIndex={-1}>{view.board.title}</h1>}
        <p className="muted small">{meta}</p>
      </div>
      {!readOnly && <div className="form-actions">
        <Button aria-pressed={view.board.pinned} onClick={() => pin.mutate({ id: boardId, expectedRevision: view.board.revision, pinned: !view.board.pinned })}>
          {view.board.pinned ? 'Pinned' : 'Pin'}</Button>
        {!renaming && <Button onClick={() => setRenaming(true)}>Rename</Button>}
        {!view.isProjectRoot && <Button onClick={() => setMoving(true)}>Move</Button>}
        {!view.isProjectRoot && <Button onClick={() => setArchiving(true)}>Archive</Button>}
        <Button className="primary" onClick={() => setAdding(true)}>+ Add card</Button>
      </div>}
    </header>
    {view.board.archivedAt !== null && <div className="notice board-archived">
      <p role="status">This board is archived and read-only.</p>
      <Button onClick={() => archive.mutate({ id: boardId, expectedRevision: view.board.revision, archived: false })}>Restore board</Button>
    </div>}
    <div className="board-toolbar" role="toolbar" aria-label="Board view">
      <div className="board-segmented" role="group" aria-label="View">
        <Button aria-pressed={mode === 'canvas'} onClick={() => setMode('canvas')}>Canvas</Button>
        <Button aria-pressed={mode === 'list'} onClick={() => setMode('list')}>List</Button>
      </div>
      {mode === 'canvas' && !readOnly && <>
        <Button aria-pressed={snapping} onClick={() => setSnapping(value => !value)}>Snap to grid</Button>
        <Button aria-pressed={connecting} onClick={() => setConnecting(value => !value)}>
          {connecting ? 'Connecting: drag from a card edge' : 'Connect cards'}</Button>
      </>}
      <p role="status" className="muted small board-status">{status}</p>
    </div>
    {writeError && <ErrorNotice error={writeError}>
      <Button onClick={() => {
        resetMove(); taskStatus.reset(); remove.reset(); convert.reset(); createItem.reset(); pin.reset(); archive.reset()
        createConnector.reset(); editConnector.reset(); deleteConnector.reset(); void board.refetch()
      }}>Reload board</Button>
    </ErrorNotice>}
    {mode === 'canvas' && selection.size > 0 && !readOnly && <div className="board-selection" role="toolbar" aria-label="Selected cards">
      <span>{selection.size} selected</span>
      {selected.filter(item => !isContainerKind(item.kind)).length >= 1 && <Button onClick={groupSelected}>Group</Button>}
      <Button onClick={() => void commit(selected.map((item, index) => ({ id: item.id, expectedRevision: item.revision, z: stackZ(view.items, true) + index })))}>Bring to front</Button>
      <Button onClick={() => void commit(selected.map((item, index) => ({ id: item.id, expectedRevision: item.revision, z: stackZ(view.items, false) - index })))}>Send to back</Button>
      {selected.length === 1 && <Button onClick={() => setExpanded(selected[0].id)}>Open</Button>}
      <Button className="danger" onClick={() => askRemove(selected)}>Remove from board</Button>
    </div>}
    {mode === 'canvas' && connector && !readOnly && <ConnectorBar key={connector} view={view} id={connector} actions={connectorActions} />}
    {mode === 'canvas'
      ? <BoardCanvas key={boardId} view={view} readOnly={readOnly} snapping={snapping} connecting={connecting}
        selection={selection} selectedConnector={connector}
        onSelect={(items, edge) => { setSelection(items); setConnector(edge) }}
        onCommit={commit} onViewport={saveViewport} onCenter={point => { center.current = point }}
        onConnect={(from, to) => connectorActions.create(from, to, 'arrow')}
        actions={cardActions} empty={readOnly ? undefined : <Templates boardId={boardId} />} />
      : <ItemList view={view} onOpen={item => setExpanded(item.id)} commit={changes => void commit(changes)}
        placement={{ ...placement, remove: item => askRemove([item]) }} connectors={connectorActions} readOnly={readOnly} />}
    {adding && <AddCardDialog boardId={boardId} spot={spot} onClose={() => setAdding(false)}
      onAdded={id => { setSelection(new Set([id])); setStatus('Card added.') }} />}
    {expandedItem && <ExpandedCard item={expandedItem} readOnly={readOnly} onClose={() => setExpanded(null)}
      placement={{ ...placement, remove: item => removeItems([item]) }}
      actions={{ ...cardActions, readOnly, members: id => view.items.filter(item => item.parentItemId === id).length, resize: () => {}, resizeStart: () => {} }} />}
    {moving && <MoveDialog view={view} onClose={() => setMoving(false)} />}
    {archiving && <ConfirmDialog title={`Archive “${view.board.title}”?`} confirm="Archive board" cancel="Keep board"
      message="The board and its sub-boards are hidden and become read-only. Tasks, notes and other records on it are not affected. You can restore it from Boards."
      onClose={() => setArchiving(false)} onConfirm={() => {
        setArchiving(false)
        archive.mutate({ id: boardId, expectedRevision: view.board.revision, archived: true }, {
          onSuccess: () => navigate('boards', view.board.parentBoardId),
        })
      }} />}
    {removing && <ConfirmDialog title={`Remove ${removing.length === 1 ? 'this card' : `${removing.length} cards`}?`} danger
      confirm="Remove" cancel="Keep" onClose={() => setRemoving(null)}
      message={`${removing.filter(item => item.state === 'content').length} of them keep their content only on this board, so removing deletes that content. Linked tasks, notes and files are kept.`}
      onConfirm={() => { removeItems(removing); setRemoving(null) }} />}
  </section>
}

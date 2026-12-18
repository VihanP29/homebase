// Boards workspace without a board open: pinned boards, custom spaces,
// project boards and archived boards (owner: Agent I).
import { useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { href, navigate } from '../../app/routes'
import { boardClient } from './client'
import type { BoardSummary, Template } from './contracts'
import { cardCount } from './labels'
import { useBoards, useBoardWrite } from './query'

function BoardTile({ board, actions }: { board: BoardSummary; actions?: React.ReactNode }) {
  return <li className="board-tile">
    <a href={href('boards', board.id)} className="board-tile-link">
      <span className="board-glyph" aria-hidden="true">▱</span>
      <span><strong>{board.title}</strong>
        <span className="muted small">{[board.projectName && board.kind === 'project' ? board.projectName : null, cardCount(board.cardCount),
          board.childCount > 0 ? `${board.childCount} nested` : null].filter(Boolean).join(' · ')}</span></span>
    </a>
    {actions && <div className="board-tile-actions">{actions}</div>}
  </li>
}

function CreateSpace() {
  const [title, setTitle] = useState('')
  const [template, setTemplate] = useState<Template>('blank')
  const [ids, setIds] = useState(() => ({ id: crypto.randomUUID(), operation: crypto.randomUUID() }))
  const create = useBoardWrite(boardClient.create)
  return <form className="board-create" onSubmit={event => {
    event.preventDefault()
    if (!title.trim()) return
    create.mutate({ id: ids.id, title, ...(template === 'blank' ? {} : { template, operationId: ids.operation }) }, {
      onSuccess: board => {
        setIds({ id: crypto.randomUUID(), operation: crypto.randomUUID() })
        setTitle('')
        navigate('boards', board.id)
      },
    })
  }}>
    <label className="board-field"><span>New space</span>
      <input value={title} maxLength={200} placeholder="e.g. Reading, Trip ideas, Thesis" onChange={event => setTitle(event.target.value)} /></label>
    <label className="board-field"><span>Start with</span>
      <select value={template} onChange={event => setTemplate(event.target.value as Template)}>
        <option value="blank">Blank board</option>
        <option value="software_project">Software project template</option>
        <option value="architecture">Architecture sketch</option>
      </select></label>
    <Button type="submit" className="primary" disabled={!title.trim() || create.isPending}>{create.isPending ? 'Creating…' : 'Create space'}</Button>
    {create.error && <ErrorNotice error={create.error} />}
  </form>
}

function move<T>(list: T[], index: number, delta: number): T[] {
  const next = list.slice()
  const [entry] = next.splice(index, 1)
  next.splice(index + delta, 0, entry)
  return next
}

export function BoardsList() {
  const boards = useBoards()
  const reorder = useBoardWrite(boardClient.reorder)
  const pin = useBoardWrite(boardClient.setPinned)
  const restore = useBoardWrite(boardClient.setArchived)
  const error = reorder.error ?? pin.error ?? restore.error
  const data = boards.data
  const orderButtons = (list: BoardSummary[], kind: 'spaces' | 'pinned', index: number) => <>
    <Button aria-label={`Move ${list[index].title} up`} disabled={index === 0 || reorder.isPending}
      onClick={() => reorder.mutate({ list: kind, ids: move(list, index, -1).map(board => board.id) })}>↑</Button>
    <Button aria-label={`Move ${list[index].title} down`} disabled={index === list.length - 1 || reorder.isPending}
      onClick={() => reorder.mutate({ list: kind, ids: move(list, index, 1).map(board => board.id) })}>↓</Button>
  </>
  return <section aria-labelledby="boards-title" className="board-page">
    <header className="board-header">
      <div><h1 id="boards-title" tabIndex={-1}>Boards</h1>
        <p className="muted small">Spatial boards for projects and your own spaces. Cards show real tasks, notes and resources.</p></div>
    </header>
    <CreateSpace />
    {error && <ErrorNotice error={error}><Button onClick={() => { reorder.reset(); pin.reset(); restore.reset(); void boards.refetch() }}>Reload</Button></ErrorNotice>}
    {!data ? boards.error
      ? <ErrorNotice error={boards.error}><Button onClick={() => void boards.refetch()}>Retry</Button></ErrorNotice>
      : <p role="status" className="muted">Loading boards…</p>
      : <>
        <section aria-labelledby="boards-pinned" className="board-section">
          <h2 id="boards-pinned" className="board-section-title">Pinned</h2>
          {data.pinned.length === 0 ? <p className="muted small">Pin a board from its toolbar to keep it here and on the Home widget.</p>
            : <ul className="board-tiles">{data.pinned.map((board, index) => <BoardTile key={board.id} board={board} actions={<>
              {orderButtons(data.pinned, 'pinned', index)}
              <Button onClick={() => pin.mutate({ id: board.id, expectedRevision: board.revision, pinned: false })}>Unpin</Button>
            </>} />)}</ul>}
        </section>
        <section aria-labelledby="boards-spaces" className="board-section">
          <h2 id="boards-spaces" className="board-section-title">Custom spaces</h2>
          {data.spaces.length === 0 ? <p className="muted small">No spaces yet. Create one above for anything that isn’t a project.</p>
            : <ul className="board-tiles">{data.spaces.map((board, index) => <BoardTile key={board.id} board={board} actions={<>
              {orderButtons(data.spaces, 'spaces', index)}
              <Button aria-pressed={board.pinned} onClick={() => pin.mutate({ id: board.id, expectedRevision: board.revision, pinned: !board.pinned })}>
                {board.pinned ? 'Pinned' : 'Pin'}</Button>
            </>} />)}</ul>}
        </section>
        <section aria-labelledby="boards-projects" className="board-section">
          <h2 id="boards-projects" className="board-section-title">Project boards</h2>
          {data.projects.length === 0 ? <p className="muted small">Each project gets its own board. <a href={href('projects')}>Open Projects</a></p>
            : <ul className="board-tiles">{data.projects.map(board => <BoardTile key={board.id} board={board} />)}</ul>}
        </section>
        {data.archived.length > 0 && <section aria-labelledby="boards-archived" className="board-section">
          <h2 id="boards-archived" className="board-section-title">Archived</h2>
          <ul className="board-tiles">{data.archived.map(board => <BoardTile key={board.id} board={board} actions={
            <Button onClick={() => restore.mutate({ id: board.id, expectedRevision: board.revision, archived: false })}>Restore</Button>} />)}</ul>
        </section>}
      </>}
  </section>
}

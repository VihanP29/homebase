// Home widget `pinned-boards` (owner: Agent I): shortcuts to pinned boards
// with their card counts, from the same board records as the Boards page.
import { Button, ErrorNotice } from '../../components/ui'
import { href } from '../../app/routes'
import { decodeLimitWidget, type LimitConfig, type WidgetDefinition } from '../../widgets/registry'
import { LimitSettings } from '../../widgets/TodayFocusWidget'
import { cardCount } from './labels'
import { useBoards } from './query'
import './boards.css'

export function PinnedBoardsWidget({ config }: { config: LimitConfig }) {
  const boards = useBoards()
  if (!boards.data) return boards.error
    ? <ErrorNotice error={boards.error}><Button onClick={() => void boards.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading pinned boards…</p>
  const pinned = boards.data.pinned.slice(0, config.limit)
  if (pinned.length === 0) return <div className="board-widget-empty">
    <p className="muted small">No pinned boards. Pin a board from its toolbar to open it from here.</p>
    <a className="small" href={href('boards')}>Open Boards</a>
  </div>
  return <div className="board-widget">
    <ul>{pinned.map(board => <li key={board.id}>
      <a href={href('boards', board.id)}><span aria-hidden="true">▱</span> {board.title}</a>
      <span className="muted small board-tabular">{cardCount(board.cardCount)}</span>
    </li>)}</ul>
    {boards.data.pinned.length > pinned.length && <a className="small" href={href('boards')}>All {boards.data.pinned.length} pinned boards</a>}
  </div>
}

export const pinnedBoardsWidget: WidgetDefinition<LimitConfig> = {
  id: 'pinned-boards', title: 'Pinned boards', description: 'Shortcuts to the boards you pinned, with card counts',
  category: 'projects', glyph: '▱', workspace: 'boards', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Pinned boards', limit: 6 }),
  View: PinnedBoardsWidget, Settings: LimitSettings,
}

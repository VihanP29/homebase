// Boards workspace (owner: Agent I). `#boards/<boardId>` opens any board
// (project board, sub-board or custom space); `#boards` lists spaces and
// pinned boards. `#boards/perf` is a development-only 500-card check.
import { lazy, Suspense } from 'react'
import { useLocation } from '../../app/routes'
import { BoardScreen } from './BoardScreen'
import { BoardsList } from './BoardsList'
import './boards.css'

const PerfCheck = import.meta.env.DEV ? lazy(() => import('./PerfCheck')) : null

export default function BoardsPage() {
  const { param } = useLocation()
  if (param === 'perf' && PerfCheck) return <Suspense fallback={<p role="status">Preparing check…</p>}><PerfCheck /></Suspense>
  return param ? <BoardScreen key={param} boardId={param} /> : <BoardsList />
}

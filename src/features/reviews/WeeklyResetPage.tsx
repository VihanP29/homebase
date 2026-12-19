// Owner: Agent Q (M5). Weekly Reset workspace (PROJECT_BRIEF §17, weekly
// reset mock). Routes: `#weekly-reset` (this week: start or resume),
// `#weekly-reset/<reviewId>` (any review), `#weekly-reset/history` and
// `#weekly-reset/compare/<id>/<otherId>`.
import { useState } from 'react'
import { navigate, useLocation } from '../../app/routes'
import { Button, Card } from '../../components/ui'
import { addDays, systemZone } from '../../lib/time'
import type { Overview } from './contracts'
import { CompareView, HistoryView } from './History'
import { reviewMessage, sectionLabels, weekLabel } from './logic'
import { useReviewOverview, useReviewView, useStartReview } from './query'
import { ReviewScreen } from './ReviewScreen'
import './reviews.css'

export type ResetRoute =
  | { kind: 'current' } | { kind: 'history' } | { kind: 'review'; id: string }
  | { kind: 'compare'; id: string; otherId: string }

export function parseResetParam(param: string | null): ResetRoute {
  if (!param) return { kind: 'current' }
  if (param === 'history') return { kind: 'history' }
  const parts = param.split('/')
  if (parts[0] === 'compare' && parts.length === 3 && parts[1] && parts[2]) return { kind: 'compare', id: parts[1], otherId: parts[2] }
  return { kind: 'review', id: param }
}

function Loading({ label, error, retry }: { label: string; error: Parameters<typeof reviewMessage>[0] | null; retry: () => void }) {
  return error
    ? <div className="notice"><p role="alert">{reviewMessage(error)}</p><Button onClick={retry}>Retry</Button></div>
    : <p role="status">{label}</p>
}

function OpenReview({ id, thisYear }: { id: string; thisYear: number }) {
  const query = useReviewView(id)
  if (!query.data) {
    if (query.error?.code === 'not_found') return <Card className="empty-state">
      <p className="muted">That review no longer exists.</p>
      <Button onClick={() => navigate('weekly-reset')}>Open this week</Button>
    </Card>
    return <Loading label="Loading review…" error={query.error} retry={() => void query.refetch()} />
  }
  return <ReviewScreen view={query.data} thisYear={thisYear} />
}

export function StartCard({ overview, thisYear }: { overview: Overview; thisYear: number }) {
  const start = useStartReview()
  const [id] = useState(() => crypto.randomUUID())
  const lastWeek = addDays(overview.thisWeekStart, -7)
  const lastReviewed = overview.history.some(review => review.weekStart === lastWeek)
  const skipped = overview.settings.defaultSkippedSections
  const begin = (weekStart?: string) => start.mutate({ id, timeZone: systemZone(), weekStart },
    { onSuccess: result => navigate('weekly-reset', result.review.id) })
  return <>
    <header className="page-header reset-header">
      <div>
        <h1 tabIndex={-1}><span className="reset-glyph" aria-hidden="true">↻</span> Weekly Reset</h1>
        <p className="muted reset-week">{weekLabel(overview.thisWeekStart, addDays(overview.thisWeekStart, 6), thisYear)}</p>
      </div>
      <div className="reset-actions"><Button onClick={() => navigate('weekly-reset', 'history')}>History</Button></div>
    </header>
    <Card className="empty-state">
      <p>Look back across tasks, projects, learning, personal life and the Inbox, then choose next week’s priorities.</p>
      {skipped.length > 0 && <p className="muted small">Skipped by default: {skipped.map(section => sectionLabels[section]).join(', ')}.</p>}
      <div className="reset-actions center">
        <Button className="primary" disabled={start.isPending} onClick={() => begin()}>
          {start.isPending ? 'Starting…' : 'Start this week’s reset'}</Button>
        {!lastReviewed && <Button disabled={start.isPending} onClick={() => begin(lastWeek)}>Review last week instead</Button>}
      </div>
      {start.error && <p className="notice" role="alert">{reviewMessage(start.error)}</p>}
    </Card>
  </>
}

function Current({ thisYear }: { thisYear: number }) {
  const query = useReviewOverview()
  if (!query.data) return <Loading label="Loading Weekly Reset…" error={query.error} retry={() => void query.refetch()} />
  if (query.data.current) return <OpenReview id={query.data.current.id} thisYear={thisYear} />
  return <StartCard overview={query.data} thisYear={thisYear} />
}

function History({ thisYear }: { thisYear: number }) {
  const query = useReviewOverview()
  if (!query.data) return <Loading label="Loading history…" error={query.error} retry={() => void query.refetch()} />
  return <HistoryView overview={query.data} thisYear={thisYear} />
}

export default function WeeklyResetPage() {
  const { param } = useLocation()
  const [thisYear] = useState(() => new Date().getFullYear())
  const route = parseResetParam(param)
  return <div className="page-column wide">
    {route.kind === 'current' && <Current thisYear={thisYear} />}
    {route.kind === 'history' && <History thisYear={thisYear} />}
    {route.kind === 'review' && <OpenReview key={route.id} id={route.id} thisYear={thisYear} />}
    {route.kind === 'compare' && <CompareView id={route.id} otherId={route.otherId} thisYear={thisYear} />}
  </div>
}

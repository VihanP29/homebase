// Owner: Agent Q (M5). End-of-day review extension for the Planner (the
// lead mounts it in planner/ReviewView.tsx as `<DailyReviewExtras date={day.date} />`):
// tasks completed today, focus time planned versus actual, and a link to
// write in or open the day's journal. Journal text is never read here.
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { reviewMessage } from './logic'
import { useDailyExtras } from './query'
import './reviews.css'

export function focusLine(planned: number, actual: number): string {
  if (planned === 0 && actual === 0) return 'No focus sessions finished today.'
  const difference = actual - planned
  const verdict = difference === 0 ? 'right on plan' : difference > 0 ? `${difference} min over plan` : `${-difference} min under plan`
  return `${actual} min focused of ${planned} min planned · ${verdict}`
}

export function DailyReviewExtras({ date, timeZone }: { date: string; timeZone?: string }) {
  const query = useDailyExtras(date, timeZone)
  if (!query.data) return query.error
    ? <div className="notice"><p role="alert">{reviewMessage(query.error)}</p>
      <Button onClick={() => void query.refetch()}>Retry</Button></div>
    : <p role="status" className="muted small">Loading today’s summary…</p>
  const { completed, focus, journalEntries } = query.data
  return <section className="daily-extras" aria-labelledby="daily-extras-title">
    <h2 id="daily-extras-title" className="reset-hidden">Today at a glance</h2>
    <div className="daily-extras-grid">
      <div>
        <h3>Completed today{completed.length > 0 && <span className="muted"> · {completed.length}</span>}</h3>
        {completed.length === 0
          ? <p className="muted small">Nothing completed yet today.</p>
          : <ul className="reset-list">{completed.map(task => <li key={task.id} className="small">
            <a href={href('tasks', task.id)}>{task.title}</a>{task.projectName && <span className="muted"> · {task.projectName}</span>}
          </li>)}</ul>}
      </div>
      <div>
        <h3>Focus</h3>
        <p className="small">{focusLine(focus.plannedMinutes, focus.actualMinutes)}</p>
        {focus.sessions > 0 && <p className="muted small">{focus.sessions} {focus.sessions === 1 ? 'session' : 'sessions'}</p>}
        {focus.inProgress && <p className="muted small">A focus session is still running.</p>}
      </div>
      <div>
        <h3>Journal</h3>
        <p className="small">{journalEntries === 0 ? 'No entry for today yet.' : `${journalEntries} ${journalEntries === 1 ? 'entry' : 'entries'} today.`}</p>
        <a className="small" href={href('journal', `day/${date}`)}>{journalEntries === 0 ? 'Write about today' : 'Open today’s journal'}</a>
      </div>
    </div>
  </section>
}

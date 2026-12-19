// Owner: Agent Q (M5). Review history (newest week first), default skipped
// sections, and a comparison of two completed reviews from their frozen
// snapshots (`#weekly-reset/compare/<id>/<otherId>`).
import { useState } from 'react'
import { href, navigate } from '../../app/routes'
import { Button, Card } from '../../components/ui'
import type { Overview, Section } from './contracts'
import { sections } from './contracts'
import { compareRows, hoursLabel, reviewMessage, sectionLabels, toggleSection, weekLabel } from './logic'
import { useComparison, useUpdateReviewSettings } from './query'

function DefaultSections({ overview }: { overview: Overview }) {
  const update = useUpdateReviewSettings()
  const skipped = overview.settings.defaultSkippedSections
  const toggle = (section: Section) => update.mutate({
    expectedRevision: overview.settings.revision, defaultSkippedSections: toggleSection(skipped, section),
  })
  return <Card className="reset-card">
    <h2>Sections in new reviews</h2>
    <p className="muted small">Unchecked sections are skipped by default. You can still include them in any review.</p>
    <ul className="reset-list">
      {sections.map(section => <li key={section} className="reset-row">
        <label>
          <input type="checkbox" checked={!skipped.includes(section)} disabled={update.isPending}
            onChange={() => toggle(section)} />
          <span>{sectionLabels[section]}</span>
        </label>
      </li>)}
    </ul>
    {update.error && <p className="notice" role="alert">{reviewMessage(update.error)}</p>}
  </Card>
}

export function HistoryView({ overview, thisYear }: { overview: Overview; thisYear: number }) {
  const [picked, setPicked] = useState<string[]>([])
  const completed = overview.history.filter(review => review.state === 'completed')
  const pick = (id: string) => setPicked(current =>
    current.includes(id) ? current.filter(entry => entry !== id) : [...current, id].slice(-2))
  return <>
    <header className="page-header reset-header">
      <div>
        <h1 tabIndex={-1}><span className="reset-glyph" aria-hidden="true">↻</span> Review history</h1>
        <p className="muted reset-week">Each completed Weekly Reset keeps its dated summary and priorities.</p>
      </div>
      <div className="reset-actions">
        <Button onClick={() => navigate('weekly-reset')}>This week</Button>
        <Button className="primary" disabled={picked.length !== 2}
          onClick={() => navigate('weekly-reset', `compare/${picked[0]}/${picked[1]}`)}>Compare selected</Button>
      </div>
    </header>
    <div className="reset-columns">
      <Card className="reset-card">
        <h2>Past reviews</h2>
        {overview.history.length === 0
          ? <p className="muted small">No reviews yet. Your first Weekly Reset will appear here.</p>
          : <ul className="reset-history" aria-label="Past reviews">
            {overview.history.map(review => <li key={review.id}>
              {review.state === 'completed' && <input type="checkbox" aria-label={`Compare week of ${review.weekStart}`}
                checked={picked.includes(review.id)} onChange={() => pick(review.id)} />}
              <a href={href('weekly-reset', review.id)}>{weekLabel(review.weekStart, review.weekEnd, thisYear)}</a>
              <span className={`chip${review.state === 'completed' ? ' reset-state' : ''}`}>
                {review.state === 'completed' ? 'Saved' : 'Draft'}</span>
              {review.stats && <span className="muted small">
                {review.stats.tasksCompleted} tasks · {hoursLabel(review.stats.learningMinutes)} learning · {review.priorityCount} priorities
              </span>}
            </li>)}
          </ul>}
        {completed.length === 1 && <p className="muted small">Complete another week to compare reviews.</p>}
      </Card>
      <DefaultSections overview={overview} />
    </div>
  </>
}

export function CompareView({ id, otherId, thisYear }: { id: string; otherId: string; thisYear: number }) {
  const query = useComparison(id, otherId)
  const header = <header className="page-header reset-header">
    <h1 tabIndex={-1}><span className="reset-glyph" aria-hidden="true">↻</span> Compare reviews</h1>
    <div className="reset-actions"><Button onClick={() => navigate('weekly-reset', 'history')}>Back to history</Button></div>
  </header>
  if (!query.data) return <>{header}{query.error
    ? <div className="notice"><p role="alert">{reviewMessage(query.error)}</p>
      <Button onClick={() => void query.refetch()}>Retry</Button></div>
    : <p role="status">Loading comparison…</p>}</>
  const comparison = query.data
  const earlier = weekLabel(comparison.earlier.weekStart, comparison.earlier.weekEnd, thisYear)
  const later = weekLabel(comparison.later.weekStart, comparison.later.weekEnd, thisYear)
  return <>
    {header}
    <Card className="reset-card">
      <table className="reset-compare">
        <thead><tr><th scope="col">Measure</th><th scope="col">{earlier}</th><th scope="col">{later}</th><th scope="col">Change</th></tr></thead>
        <tbody>{compareRows(comparison).map(row => <tr key={row.key}>
          <th scope="row">{row.label}</th><td>{row.earlier}</td><td>{row.later}</td>
          <td className={row.trend}>{row.change}</td>
        </tr>)}</tbody>
      </table>
    </Card>
    <div className="reset-columns">
      {[{ label: earlier, snapshot: comparison.earlierSnapshot }, { label: later, snapshot: comparison.laterSnapshot }]
        .map(({ label, snapshot }) => <Card key={label} className="reset-card">
          <h2>Priorities · {label}</h2>
          {snapshot.priorities.length === 0 ? <p className="muted small">None chosen.</p>
            : <ol className="reset-list">{snapshot.priorities.map(priority => <li key={priority.rank}>{priority.title}</li>)}</ol>}
          {snapshot.highlights.length > 0 && <>
            <h2>Highlights</h2>
            <ul className="reset-list">{snapshot.highlights.map(text => <li key={text}>{text}</li>)}</ul>
          </>}
        </Card>)}
    </div>
    {comparison.repeatedPriorities.length > 0 && <Card className="reset-card">
      <h2>Priorities carried over</h2>
      <p className="muted small">Chosen in both weeks: {comparison.repeatedPriorities.join(', ')}.</p>
    </Card>}
  </>
}

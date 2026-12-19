// Owner: Agent Q (M5). One review, per the Weekly Reset mock: stat cards,
// Highlights, Next Week Priorities, the sections, a private reflection and
// "Save Review" (complete: freezes the snapshot). A completed review shows
// exactly what was saved.
import { useState } from 'react'
import { href, navigate } from '../../app/routes'
import { Button, Card } from '../../components/ui'
import type { Review, ReviewView, WeekData } from './contracts'
import { reviewLimits } from './contracts'
import { headerStats, reviewMessage, statLabels, statValue, weekLabel } from './logic'
import { HighlightsPanel, PrioritiesPanel } from './Panels'
import { useCompleteReview, useEditReview, useSaveToJournal } from './query'
import { ReviewSections } from './Sections'

export function StatCards({ week }: { week: WeekData }) {
  return <ul className="reset-stats" aria-label="Week at a glance">
    {headerStats.map(key => <li key={key} className="reset-stat">
      <span className="reset-stat-label">{key === 'learningMinutes' ? 'Learning sessions' : statLabels[key]}</span>
      <span className="reset-stat-value">{statValue(key, week.stats)}</span>
      {key === 'learningMinutes' && <span className="reset-stat-label">{week.stats.learningSessions} sessions</span>}
    </li>)}
  </ul>
}

function Reflection({ review }: { review: Review }) {
  const edit = useEditReview()
  const journal = useSaveToJournal()
  const [text, setText] = useState(review.reflection)
  const [entryId] = useState(() => crypto.randomUUID())
  const [shown, setShown] = useState(false)
  const draft = review.state === 'draft'
  const dirty = text !== review.reflection
  const save = () => edit.mutate({ id: review.id, expectedRevision: review.revision, reflection: text })
  const error = edit.error ?? journal.error
  return <Card className="reset-card reset-reflection">
    <div className="reset-card-head">
      <h2>Reflection</h2>
      <span className="chip" title="Never shown in search, widgets, the timeline or the saved summary unless you include it">Private</span>
    </div>
    {draft
      ? <>
        <label className="reset-hidden" htmlFor="reset-reflection">Weekly reflection</label>
        <textarea id="reset-reflection" maxLength={reviewLimits.reflectionChars} value={text}
          placeholder="What went well, what was hard, what to change next week…"
          onChange={event => setText(event.target.value)} onBlur={() => { if (dirty) save() }} />
      </>
      : review.reflection
        ? <>
          <p className="muted small">Your reflection is kept privately with this review{review.reflectionIncluded ? ' and was included in its summary' : ''}.</p>
          <Button aria-expanded={shown} onClick={() => setShown(value => !value)}>{shown ? 'Hide reflection' : 'Show reflection'}</Button>
          {shown && <p>{review.reflection}</p>}
        </>
        : <p className="muted small">No reflection was written.</p>}
    <div className="reset-actions">
      {draft && <Button disabled={!dirty || edit.isPending} onClick={save}>{edit.isPending ? 'Saving…' : dirty ? 'Save reflection' : 'Saved'}</Button>}
      {review.reflection.trim() !== '' && !dirty && <Button disabled={journal.isPending}
        onClick={() => journal.mutate({
          id: review.id, expectedRevision: review.revision, entryId,
          expectedEntryRevision: review.journalEntryRevision,
        })}>
        {review.journalEntryId ? 'Update journal entry' : 'Save to Journal'}</Button>}
      {review.journalEntryId && <a className="small" href={href('journal', review.journalEntryId)}>Open journal entry</a>}
    </div>
    {error && <p className="notice" role="alert">{reviewMessage(error)}</p>}
  </Card>
}

function Complete({ review }: { review: Review }) {
  const complete = useCompleteReview()
  const [include, setInclude] = useState(false)
  return <div className="reset-footer">
    {review.reflection.trim() !== '' && <label className="reset-check">
      <input type="checkbox" checked={include} onChange={event => setInclude(event.target.checked)} />
      Include my reflection in the saved summary
    </label>}
    <Button className="primary" disabled={complete.isPending}
      onClick={() => complete.mutate({ id: review.id, expectedRevision: review.revision, includeReflection: include })}>
      {complete.isPending ? 'Saving…' : 'Save Review'}</Button>
    {complete.error && <p className="notice" role="alert">{reviewMessage(complete.error)}</p>}
  </div>
}

export function ReviewScreen({ view, thisYear }: { view: ReviewView; thisYear: number }) {
  const { review, week } = view
  const draft = review.state === 'draft'
  return <>
    <header className="page-header reset-header">
      <div>
        <h1 tabIndex={-1}><span className="reset-glyph" aria-hidden="true">↻</span> Weekly Reset</h1>
        <p className="muted reset-week">{weekLabel(review.weekStart, review.weekEnd, thisYear)}</p>
      </div>
      <div className="reset-actions">
        <span className={`chip${draft ? '' : ' reset-state'}`}>{draft ? 'Draft' : 'Saved'}</span>
        <Button onClick={() => navigate('weekly-reset', 'history')}>History</Button>
      </div>
    </header>
    {!draft && <p className="muted small" role="status">This is the summary saved when the review was completed. Later changes elsewhere don’t alter it.</p>}
    <StatCards week={week} />
    <div className="reset-columns">
      <HighlightsPanel review={review} suggestions={week.suggestedHighlights} />
      <PrioritiesPanel review={review} candidates={view.candidates} />
    </div>
    <ReviewSections review={review} week={week} />
    <Reflection key={`${review.id}:${review.state}`} review={review} />
    {draft && <Complete review={review} />}
  </>
}

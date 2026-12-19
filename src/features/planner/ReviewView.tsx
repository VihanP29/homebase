import { useEffect, useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { addDays, formatDay, formatInstant, systemZone } from '../../lib/time'
import { DailyReviewExtras } from '../reviews/DailyReviewExtras'
import { useTaskStatus } from '../tasks/query'
import type { DayOverview, ReviewChoice } from './contracts'
import { formatMinutes } from './geometry'
import { useSubmitReview } from './query'
import { checkDraft, initialDraft, isReady, outcomeLabels, type ReviewDraft } from './review'

const choiceLabels: Record<ReviewChoice, string> = { roll: 'Move to', keep: 'Keep on this day', unplan: 'Back to backlog' }

/** End-of-day review: explicit choices for unfinished work and intentional rollover. */
export function ReviewView({ day }: { day: DayOverview }) {
  const { unfinished, completed, reviews } = day.review
  const [draft, setDraft] = useState<ReviewDraft>(() => initialDraft(unfinished, day.date))
  const [reflection, setReflection] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const [saved, setSaved] = useState(false)
  const submit = useSubmitReview()
  const status = useTaskStatus()

  // Keep choices already made when the list refreshes (e.g. a task completed).
  useEffect(() => setDraft(previous => initialDraft(unfinished, day.date, previous)), [unfinished, day.date])

  const check = checkDraft(draft, unfinished, day.date)
  const ready = isReady(check)
  const choose = (taskId: string, choice: ReviewChoice) =>
    setDraft(current => ({ ...current, [taskId]: { ...current[taskId], choice } }))
  const save = () => {
    if (!ready || submit.isPending) return
    submit.mutate({ id, date: day.date, timeZone: systemZone(), reflection, decisions: check.decisions }, {
      onSuccess: () => { setId(crypto.randomUUID()); setReflection(''); setSaved(true) },
    })
  }

  return <div className="pl-review">
    <section className="card" aria-labelledby="pl-review-summary">
      <h2 id="pl-review-summary">Review of {formatDay(day.date)}</h2>
      <dl className="pl-stats">
        <div><dt>Completed</dt><dd>{completed.length}</dd></div>
        <div><dt>Unfinished</dt><dd>{unfinished.length}</dd></div>
        <div><dt>Planned</dt><dd>{formatMinutes(day.totals.plannedMinutes)}</dd></div>
        <div><dt>Actual</dt><dd>{formatMinutes(day.totals.actualMinutes)}</dd></div>
      </dl>
      {completed.length > 0 && <>
        <h3 className="section-label">Completed</h3>
        <ul className="pl-checklist">
          {completed.map(task => <li key={task.id} className="done">
            <label><input type="checkbox" checked aria-label={`Reopen ${task.title}`}
              onChange={() => status.mutate({ id: task.id, status: 'open', operationId: crypto.randomUUID() })} />
              <span>{task.title}</span><span className="muted small">{formatInstant(task.completedAt)}</span></label>
          </li>)}
        </ul>
      </>}
    </section>

    <section className="card" aria-labelledby="pl-review-unfinished">
      <h2 id="pl-review-unfinished">Unfinished work</h2>
      <p className="muted small">Nothing moves unless you choose. Due dates never change. Check a task to mark it done.</p>
      {unfinished.length === 0 && <p className="muted pl-empty">Everything planned for this day is done or already decided.</p>}
      <ul className="pl-review-list">
        {unfinished.map(task => {
          const item = draft[task.taskId]
          const invalid = check.invalidDates.includes(task.taskId)
          return <li key={task.taskId}>
            <fieldset>
              <legend>
                <input type="checkbox" checked={false} aria-label={`Complete ${task.title}`}
                  onChange={() => status.mutate({ id: task.taskId, status: 'completed', operationId: crypto.randomUUID() })} />
                <span>{task.title}</span>
                {task.dueDate && <span className="chip">Due {formatDay(task.dueDate)}</span>}
                {task.plannedMinutes > 0 && <span className="chip">{formatMinutes(task.plannedMinutes)} planned</span>}
              </legend>
              <div className="pl-choices">
                {(['roll', 'keep', 'unplan'] as const).map(choice => <label key={choice}>
                  <input type="radio" name={`review-${task.taskId}`} checked={item?.choice === choice} onChange={() => choose(task.taskId, choice)} />
                  {choiceLabels[choice]}
                  {choice === 'roll' && <input type="date" aria-label={`New date for ${task.title}`} min={addDays(day.date, 1)}
                    value={item?.rollTo ?? ''} aria-invalid={invalid}
                    onChange={event => setDraft(current => ({ ...current, [task.taskId]: { choice: 'roll', rollTo: event.target.value } }))} />}
                </label>)}
              </div>
              {invalid && <p className="row-error">Choose a date after {formatDay(day.date)}.</p>}
            </fieldset>
          </li>
        })}
      </ul>
      <label className="pl-reflection">Reflection (optional)
        <textarea rows={3} maxLength={10000} value={reflection} onChange={event => setReflection(event.target.value)}
          placeholder="What went well? What got in the way?" />
      </label>
      <div className="form-actions">
        <Button className="primary" onClick={save} disabled={!ready || submit.isPending}>{submit.isPending ? 'Saving…' : 'Save review'}</Button>
        {!ready && <span className="muted small">{check.missing.length} task{check.missing.length === 1 ? '' : 's'} still need a choice.</span>}
        {saved && !submit.isPending && !submit.error && <span role="status" className="small">Review saved.</span>}
      </div>
      {(submit.error ?? status.error) && <ErrorNotice error={(submit.error ?? status.error)!}>
        {submit.error?.code === 'conflict' && <p className="small">The day changed since it loaded. Review the refreshed list and save again.</p>}
      </ErrorNotice>}
    </section>

    <DailyReviewExtras date={day.date} />

    <section className="card" aria-labelledby="pl-review-history">
      <h2 id="pl-review-history">Saved reviews</h2>
      {reviews.length === 0 ? <p className="muted pl-empty">No review saved for this day yet.</p>
        : reviews.map(review => <article key={review.id} className="pl-history">
          <h3 className="small">{formatInstant(review.createdAt)} · planned {formatMinutes(review.plannedMinutes)} · actual {formatMinutes(review.actualMinutes)}</h3>
          {review.reflection && <p>{review.reflection}</p>}
          <ul>
            {review.items.map((item, index) => <li key={index}>
              {item.taskTitle} — {outcomeLabels[item.outcome]}{item.rolledTo ? ` ${formatDay(item.rolledTo)}` : ''}
            </li>)}
          </ul>
        </article>)}
    </section>
  </div>
}

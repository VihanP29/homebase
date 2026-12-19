// Owner: Agent Q (M5). The mock's two cards: Highlights (suggested from the
// week, or written) and Next Week Priorities (typed tasks, projects, topics
// and goals with a title snapshot). Draft edits save immediately with a
// revision check; checking a priority off also works after completion.
import { useState } from 'react'
import { Button, Card } from '../../components/ui'
import type { Candidate, Review, SuggestedHighlight, TargetType } from './contracts'
import { reviewLimits, targetTypes } from './contracts'
import {
  addPriority, addWrittenHighlight, availableCandidates, highlightInputs, isDone, movePriority, priorityInputs,
  removePriority, reviewMessage, targetLabels, toggleSuggestion,
} from './logic'
import { useEditReview, usePriorityDone } from './query'

export function PrioritiesPanel({ review, candidates }: { review: Review; candidates: Candidate[] }) {
  const edit = useEditReview()
  const done = usePriorityDone()
  const [picking, setPicking] = useState(false)
  const [search, setSearch] = useState('')
  const [type, setType] = useState<TargetType | 'all'>('all')
  const draft = review.state === 'draft'
  const current = priorityInputs(review.priorities)
  const save = (priorities: ReturnType<typeof priorityInputs>) =>
    edit.mutate({ id: review.id, expectedRevision: review.revision, priorities })
  const matches = availableCandidates(candidates, current, search, type).slice(0, 30)
  const full = current.length >= reviewLimits.priorities
  const error = edit.error ?? done.error

  return <Card className="reset-card">
    <div className="reset-card-head">
      <h2>{draft ? 'Next week priorities' : 'Priorities chosen'}</h2>
      {draft && <Button aria-expanded={picking} disabled={full && !picking} onClick={() => setPicking(value => !value)}>
        {picking ? 'Done' : '+ Add'}</Button>}
    </div>
    {review.priorities.length === 0
      ? <p className="muted small">{draft
        ? 'Choose up to ten tasks, projects, learning topics or goals to focus on next week.'
        : 'No priorities were chosen this week.'}</p>
      : <ul className="reset-list" aria-label="Priorities">
        {review.priorities.map((priority, index) => <li key={priority.id} className={`reset-row${isDone(priority) ? ' done' : ''}`}>
          <label>
            <input type="checkbox" checked={isDone(priority)} disabled={done.isPending || (priority.targetDone && priority.doneAt === null)}
              onChange={event => done.mutate({ id: priority.id, expectedRevision: priority.revision, done: event.target.checked })} />
            <span className="reset-row-title">{priority.title}</span>
          </label>
          <span className="chip">{targetLabels[priority.targetType]}</span>
          {priority.targetMissing && <span className="chip" title="The original item was deleted or archived">Removed</span>}
          {draft && <span className="reset-row-tools">
            <Button aria-label={`Move ${priority.title} up`} disabled={index === 0 || edit.isPending}
              onClick={() => save(movePriority(current, priority.id, -1))}>↑</Button>
            <Button aria-label={`Move ${priority.title} down`} disabled={index === current.length - 1 || edit.isPending}
              onClick={() => save(movePriority(current, priority.id, 1))}>↓</Button>
            <Button aria-label={`Remove ${priority.title}`} disabled={edit.isPending}
              onClick={() => save(removePriority(current, priority.id))}>×</Button>
          </span>}
        </li>)}
      </ul>}
    {draft && picking && <>
      <div className="reset-add">
        <label className="reset-hidden" htmlFor="reset-priority-search">Find a priority</label>
        <input id="reset-priority-search" type="search" placeholder="Find a task, project, topic or goal…" value={search}
          onChange={event => setSearch(event.target.value)} />
        <select aria-label="Kind" value={type} onChange={event => setType(event.target.value as TargetType | 'all')}>
          <option value="all">Any kind</option>
          {targetTypes.map(entry => <option key={entry} value={entry}>{targetLabels[entry]}</option>)}
        </select>
      </div>
      {full
        ? <p className="muted small">Ten priorities chosen. Remove one to add another.</p>
        : matches.length === 0
          ? <p className="muted small">{candidates.length === 0 ? 'Nothing to choose yet. Add tasks, projects, topics or goals first.' : 'Nothing matches.'}</p>
          : <div className="reset-picker" role="list" aria-label="Priority candidates">
            {matches.map(candidate => <div role="listitem" key={`${candidate.targetType}:${candidate.id}`}>
              <Button disabled={edit.isPending} onClick={() => save(addPriority(current, candidate, crypto.randomUUID()))}>
                <span>{candidate.title}</span>
                <span className="muted small"> · {targetLabels[candidate.targetType]}{candidate.detail ? ` · ${candidate.detail}` : ''}</span>
              </Button>
            </div>)}
          </div>}
    </>}
    {error && <p className="notice" role="alert">{reviewMessage(error)}</p>}
  </Card>
}

export function HighlightsPanel({ review, suggestions }: { review: Review; suggestions: SuggestedHighlight[] }) {
  const edit = useEditReview()
  const [text, setText] = useState('')
  const draft = review.state === 'draft'
  const current = highlightInputs(review.highlights)
  const save = (highlights: ReturnType<typeof highlightInputs>) =>
    edit.mutate({ id: review.id, expectedRevision: review.revision, highlights }, { onSuccess: () => setText('') })
  const kept = new Set(current.map(entry => entry.sourceKey).filter(Boolean))
  const open = suggestions.filter(suggestion => !kept.has(suggestion.key))

  if (!draft) return <Card className="reset-card">
    <h2>Highlights</h2>
    {review.highlights.length === 0
      ? <p className="muted small">No highlights were kept this week.</p>
      : <ul className="reset-list" aria-label="Highlights">
        {review.highlights.map(highlight => <li key={highlight.id} className="reset-row">
          <span aria-hidden="true">✓</span><span className="reset-row-title">{highlight.text}</span></li>)}
      </ul>}
  </Card>

  return <Card className="reset-card">
    <h2>Highlights</h2>
    {current.length === 0 && open.length === 0 && <p className="muted small">
      Nothing stood out automatically this week. Write a highlight below.</p>}
    {(current.length > 0 || open.length > 0) && <ul className="reset-list" aria-label="Highlights">
      {current.map(entry => <li key={entry.id} className="reset-row">
        <label>
          <input type="checkbox" checked disabled={edit.isPending}
            onChange={() => save(current.filter(other => other.id !== entry.id))} />
          <span className="reset-row-title">{entry.text}</span>
        </label>
      </li>)}
      {open.map(suggestion => <li key={suggestion.key} className="reset-row">
        <label>
          <input type="checkbox" checked={false} disabled={edit.isPending || current.length >= reviewLimits.highlights}
            onChange={() => save(toggleSuggestion(current, suggestion, crypto.randomUUID()))} />
          <span className="reset-row-title muted">{suggestion.text}</span>
        </label>
      </li>)}
    </ul>}
    <form className="reset-add" onSubmit={event => {
      event.preventDefault()
      const next = addWrittenHighlight(current, text, crypto.randomUUID())
      if (next.length > current.length) save(next)
    }}>
      <label className="reset-hidden" htmlFor="reset-highlight">Add a highlight</label>
      <input id="reset-highlight" placeholder="Add a highlight…" maxLength={reviewLimits.highlightChars} value={text}
        onChange={event => setText(event.target.value)} />
      <button type="submit" className="button" disabled={edit.isPending || !text.trim() || current.length >= reviewLimits.highlights}>Add</button>
    </form>
    {edit.error && <p className="notice" role="alert">{reviewMessage(edit.error)}</p>}
  </Card>
}

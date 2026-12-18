// The main Free-Time suggestion and the "Other ideas" list (owner: Agent M).
import { useState } from 'react'
import { Button } from '../../components/ui'
import type { Suggestion } from './contracts'
import { MoreMenu, SnoozeMenu, type SuggestionActions } from './actions'
import { activityLabels, activityTone, artTone, groupGlyph, metaLine, seenLabel } from './rules'

export function Art({ suggestion }: { suggestion: Suggestion }) {
  return <div className="ft-art" data-art={artTone(suggestion.group)} aria-hidden="true">
    <span>{groupGlyph[suggestion.group]}</span>
  </div>
}

export function SuggestionCard({ suggestion, actions, onAnother, anotherLabel, now }: {
  suggestion: Suggestion
  actions: SuggestionActions
  onAnother: () => void
  anotherLabel: string
  now: number
}) {
  const [details, setDetails] = useState(false)
  const busy = actions.pending
  return <article className="ft-suggestion" aria-labelledby="ft-primary-title">
    <Art suggestion={suggestion} />
    <h2 id="ft-primary-title">{suggestion.title}</h2>
    <p className="ft-meta">
      <span className="ft-tag" data-tone={activityTone[suggestion.activity]}>{metaLine(suggestion)}</span>
      <span className="small muted">{seenLabel(suggestion, now)}</span>
    </p>
    {suggestion.description && <p className="ft-description">{suggestion.description}</p>}
    <div className="ft-why">
      <p><strong>Why this?</strong> {suggestion.why || `Something you saved under ${suggestion.categoryLabel.toLowerCase()}.`}</p>
      {suggestion.reasons.length > 3 && <Button className="ghost small" aria-expanded={details} onClick={() => setDetails(open => !open)}>
        {details ? 'Fewer reasons' : 'All reasons'}</Button>}
      {details && <ul>{suggestion.reasons.map(reason => <li key={reason.code + reason.text}>{reason.text}</li>)}</ul>}
    </div>
    <div className="ft-actions">
      <Button className="primary" disabled={busy} onClick={() => actions.start(suggestion)}>▶ Start</Button>
      <Button disabled={busy} onClick={onAnother}>{anotherLabel}</Button>
      <Button disabled={busy} onClick={() => actions.act(suggestion, 'saved_for_later')}>Save for later</Button>
      <span className="ft-spacer" />
      <Button disabled={busy} onClick={() => actions.act(suggestion, 'experienced')}>Experienced</Button>
      <SnoozeMenu suggestion={suggestion} actions={actions} />
      <Button disabled={busy} onClick={() => actions.act(suggestion, 'hidden')}>Hide</Button>
      <MoreMenu suggestion={suggestion} actions={actions} />
    </div>
  </article>
}

export function IdeaList({ items, onPick, label }: { items: Suggestion[]; onPick: (suggestion: Suggestion) => void; label: string }) {
  return <ul className="ft-ideas" aria-label={label}>
    {items.map(item => <li key={`${item.entity.entityType}:${item.entity.entityId}`}>
      <button type="button" className="ft-idea" onClick={() => onPick(item)}
        aria-label={`Show ${item.title}: ${metaLine(item)}`}>
        <span className="ft-tag" data-tone={activityTone[item.activity]}>{activityLabels[item.activity]}</span>
        <span>
          <span className="ft-idea-title">{item.title}</span>
          <span className="small muted">{metaLine(item)}</span>
        </span>
      </button>
    </li>)}
  </ul>
}

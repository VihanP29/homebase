// Owner: Agent O (M5). Explicit link picker: search unarchived tasks, projects,
// milestones, learning topics, resources, events and goals by title.
import { useState } from 'react'
import { Button } from '../../components/ui'
import type { LinkTarget, TargetType } from './contracts'
import { journalMessage, targetLabels } from './logic'
import { useLinkTargets } from './query'

export function LinkPicker({ existing, onPick, onClose }: {
  existing: { targetType: TargetType; targetId: string }[]
  onPick: (target: LinkTarget) => void
  onClose: () => void
}) {
  const [query, setQuery] = useState('')
  const targets = useLinkTargets(query, true)
  const taken = new Set(existing.map(link => `${link.targetType}:${link.targetId}`))
  const options = (targets.data ?? []).filter(target => !taken.has(`${target.targetType}:${target.targetId}`))
  return <div className="journal-link-picker" role="group" aria-label="Add a link">
    <div className="form-actions">
      <input type="search" aria-label="Find something to link" placeholder="Find a task, project, topic, event…"
        value={query} autoFocus onChange={event => setQuery(event.target.value)}
        onKeyDown={event => { if (event.key === 'Escape') onClose() }} />
      <Button onClick={onClose}>Done</Button>
    </div>
    {targets.error
      ? <div className="notice"><p role="alert">{journalMessage(targets.error)}</p>
        <Button onClick={() => void targets.refetch()}>Retry</Button></div>
      : !targets.data
        ? <p role="status" className="muted small">Loading…</p>
        : options.length === 0
          ? <p className="muted small">{query.trim() ? 'Nothing matches. Archived items can’t be linked.' : 'Nothing to link yet.'}</p>
          : <ul className="journal-link-options" aria-label="Link candidates">
            {options.map(target => <li key={`${target.targetType}:${target.targetId}`}>
              <button type="button" className="journal-link-option" onClick={() => onPick(target)}>
                <span className="chip">{targetLabels[target.targetType]}</span>
                <span>{target.title}</span>
                {target.targetType === 'calendar_event' && target.context && <span className="muted small">{target.context}</span>}
              </button>
            </li>)}
          </ul>}
  </div>
}

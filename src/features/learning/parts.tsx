// Shared learning building blocks (owner: Agent K, M4).
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import type { TopicState, TopicSummary } from './contracts'
import { optionalProgress, stateLabels } from './rules'

export function Failed({ error, retry, children }: { error: CommandError; retry: () => void; children?: ReactNode }) {
  return <ErrorNotice error={error}><Button onClick={retry}>Retry</Button>{children}</ErrorNotice>
}

/** Message for the one-open-session rule; other errors use the shared copy. */
export function WriteError({ error }: { error: CommandError | null }) {
  if (!error) return null
  if (error.code === 'validation' && error.field === 'openSession') {
    return <p role="alert" className="small danger-text">Another learning session is open. Finish or discard it first.</p>
  }
  if (error.code === 'validation' && error.field === 'otherId') {
    return <p role="alert" className="small danger-text">That link isn’t possible: a topic can’t build on itself or on a topic that builds on it.</p>
  }
  return <ErrorNotice error={error} />
}

export const StateChip = ({ state, archived = false }: { state: TopicState; archived?: boolean }) =>
  <span className="chip state-chip">{archived ? 'Archived' : stateLabels[state]}</span>

/** Optional progress, shown only when the user opted in. */
export function TopicProgress({ topic, show }: { topic: TopicSummary; show: boolean }) {
  const progress = show ? optionalProgress(topic) : null
  if (!progress) return null
  return <div className="learning-progress" title={`${progress.done} of ${progress.total} milestones and exercises`}>
    <span className="bar" role="progressbar" aria-label={`${topic.title} progress`} aria-valuemin={0} aria-valuemax={100}
      aria-valuenow={progress.percent}><span style={{ width: `${progress.percent}%` }} /></span>
    <span className="percent">{progress.percent}%</span>
  </div>
}

/** Current time, ticking every `ms` while mounted (for the session timer). */
export function useNow(ms = 1000) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), ms)
    return () => clearInterval(timer)
  }, [ms])
  return now
}

/** WAI-ARIA tabs with arrow, Home and End keys (automatic activation). */
export function Tabs<T extends string>({ tabs, selected, onSelect, label, idPrefix, panelId, counts, children }: {
  tabs: readonly { id: T; label: string }[]; selected: T; onSelect: (id: T) => void; label: string
  idPrefix: string; panelId: string; counts?: Partial<Record<T, number>>; children?: ReactNode
}) {
  const ref = useRef<HTMLDivElement>(null)
  const onKey = (event: KeyboardEvent) => {
    const index = tabs.findIndex(tab => tab.id === selected)
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    const edge = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : null
    if (!step && edge === null) return
    event.preventDefault()
    const next = tabs[edge ?? (index + step + tabs.length) % tabs.length].id
    onSelect(next)
    ref.current?.querySelector<HTMLElement>(`[data-tab="${next}"]`)?.focus()
  }
  return <div className="learning-tabs">
    <div role="tablist" aria-label={label} ref={ref} onKeyDown={onKey}>
      {tabs.map(tab => <button key={tab.id} type="button" role="tab" id={`${idPrefix}-${tab.id}`} data-tab={tab.id}
        aria-selected={selected === tab.id} aria-controls={panelId} tabIndex={selected === tab.id ? 0 : -1}
        onClick={() => onSelect(tab.id)}>
        {tab.label}{counts?.[tab.id] !== undefined && <span className="tab-count"> {counts[tab.id]}</span>}
      </button>)}
    </div>
    {children}
  </div>
}

import { useEffect, useRef, useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { formatInstant, systemZone } from '../../lib/time'
import type { FocusAction, FocusMode, FocusSession } from './contracts'
import { elapsedMs, focusTotals, formatClock, isActive, isDue, presetOf, presets, remainingMs } from './focus'
import { formatMinutes } from './geometry'
import { useNow } from './hooks'
import { useChangeFocus, useStartFocus } from './query'

export type FocusTarget = { key: string; label: string; taskId?: string; blockId?: string }

/**
 * Focus timer bound to the one focus session record. Used by the Plan tab
 * card, the Focus tab and the Home `focus-timer` widget.
 */
export function FocusTimer({ active, targets = [], large = false, preset }: {
  active: FocusSession | null; targets?: FocusTarget[]; large?: boolean
  /** Preselected target (e.g. "Start focus" on a block). */
  preset?: FocusTarget | null
}) {
  const now = useNow(1000)
  const start = useStartFocus()
  const change = useChangeFocus()
  const [mode, setMode] = useState<FocusMode>('pomodoro')
  const [target, setTarget] = useState('')
  const [startId, setStartId] = useState(() => crypto.randomUUID())
  const finishing = useRef<string | null>(null)
  const running = isActive(active) ? active : null

  useEffect(() => { if (preset) setTarget(preset.key) }, [preset])

  // The timer ran out while open: finish once (the operation id makes a retry safe).
  useEffect(() => {
    if (running && isDue(running, now) && finishing.current !== running.id && !change.isPending) {
      finishing.current = running.id
      change.mutate({ id: running.id, operationId: crypto.randomUUID(), action: 'finish' })
    }
  }, [running, now, change])

  const act = (action: FocusAction) => running && change.mutate({ id: running.id, operationId: crypto.randomUUID(), action })
  const begin = () => {
    const chosen = [...targets, ...(preset ? [preset] : [])].find(item => item.key === target)
    const { minutes } = presetOf(mode)
    start.mutate({
      id: startId, mode, plannedMinutes: minutes, timeZone: systemZone(),
      ...(chosen?.taskId ? { taskId: chosen.taskId } : {}), ...(chosen?.blockId ? { blockId: chosen.blockId } : {}),
    }, { onSuccess: () => setStartId(crypto.randomUUID()) })
  }
  const clock = running ? formatClock(remainingMs(running, now)) : formatClock(presetOf(mode).minutes * 60_000)
  const progress = running ? Math.min(1, elapsedMs(running, now) / (running.plannedMinutes * 60_000)) : 0
  const radius = large ? 92 : 54
  const circumference = 2 * Math.PI * radius
  const size = radius * 2 + 16
  const error = start.error ?? change.error
  const options = [...targets, ...(preset && !targets.some(item => item.key === preset.key) ? [preset] : [])]

  return <div className={`pl-focus${large ? ' large' : ''}`}>
    <figure className="pl-clock" aria-label={running ? `${clock} remaining, ${running.state}` : `${clock} ${presetOf(mode).label}`}>
      <svg viewBox={`0 0 ${size} ${size}`} width={size} height={size} aria-hidden="true">
        <circle cx={size / 2} cy={size / 2} r={radius} className="w-ring-track" />
        <circle cx={size / 2} cy={size / 2} r={radius} className="w-ring-value" strokeDasharray={circumference}
          strokeDashoffset={circumference * (1 - progress)} transform={`rotate(-90 ${size / 2} ${size / 2})`} />
      </svg>
      <figcaption aria-hidden="true">
        <strong>{clock}</strong>
        <span>{running ? (running.state === 'paused' ? 'Paused' : running.title) : 'Ready'}</span>
      </figcaption>
    </figure>
    {running
      ? <>
        <p className="muted small pl-focus-meta">{presetOf(running.mode).label} · {running.plannedMinutes} min · started {formatInstant(running.startedAt)}</p>
        <div className="form-actions pl-focus-controls">
          {running.state === 'running'
            ? <Button className="primary" onClick={() => act('pause')} disabled={change.isPending}>Pause</Button>
            : <Button className="primary" onClick={() => act('resume')} disabled={change.isPending}>Resume</Button>}
          <Button onClick={() => act('stop')} disabled={change.isPending}>Finish now</Button>
          <Button onClick={() => act('skip')} disabled={change.isPending}>Skip</Button>
        </div>
      </>
      : <>
        <div className="pl-inline-form">
          <label>Mode<select value={mode} onChange={event => setMode(event.target.value as FocusMode)}>
            {presets.map(item => <option key={item.mode} value={item.mode}>{item.label} · {item.minutes} min</option>)}
          </select></label>
          {options.length > 0 && <label>For<select value={target} onChange={event => setTarget(event.target.value)}>
            <option value="">No task</option>
            {options.map(item => <option key={item.key} value={item.key}>{item.label}</option>)}
          </select></label>}
        </div>
        <div className="form-actions pl-focus-controls">
          <Button className="primary" onClick={begin} disabled={start.isPending}>{start.isPending ? 'Starting…' : 'Start'}</Button>
        </div>
      </>}
    {error && <ErrorNotice error={error}>
      {error.code === 'conflict' && <p className="small">Another focus session is already active. It is shown once the planner reloads.</p>}
    </ErrorNotice>}
  </div>
}

const stateLabels: Record<FocusSession['state'], string> = { running: 'Running', paused: 'Paused', completed: 'Completed', skipped: 'Skipped' }

/** Focus tab: a larger timer and the day's sessions with planned vs actual. */
export function FocusView({ active, sessions, targets, preset }: {
  active: FocusSession | null; sessions: FocusSession[]; targets: FocusTarget[]; preset: FocusTarget | null
}) {
  const totals = focusTotals(sessions)
  return <div className="pl-focus-view">
    <section className="card" aria-labelledby="pl-focus-title">
      <h2 id="pl-focus-title">Focus session</h2>
      <FocusTimer active={active} targets={targets} preset={preset} large />
    </section>
    <section className="card" aria-labelledby="pl-history-title">
      <div className="pl-card-head">
        <h2 id="pl-history-title">Sessions this day</h2>
        <span className="muted small">{totals.sessions} focus · planned {formatMinutes(totals.plannedMinutes)} · actual {formatMinutes(totals.actualMinutes)}</span>
      </div>
      {sessions.length === 0
        ? <p className="muted pl-empty">No focus sessions on this day yet. Start one to compare planned and actual time.</p>
        : <table className="pl-table">
          <thead><tr><th scope="col">Session</th><th scope="col">Started</th><th scope="col">Planned</th><th scope="col">Actual</th><th scope="col">State</th></tr></thead>
          <tbody>
            {sessions.map(session => <tr key={session.id}>
              <td>{session.title}<span className="muted small"> · {presetOf(session.mode).label}</span>
                {session.note && <div className="muted small">{session.note}</div>}</td>
              <td>{formatInstant(session.startedAt)}</td>
              <td>{session.plannedMinutes} min</td>
              <td>{session.actualMinutes} min</td>
              <td>{stateLabels[session.state]}</td>
            </tr>)}
          </tbody>
        </table>}
    </section>
  </div>
}

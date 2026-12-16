import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Area } from '../../lib/contracts'
import { isWallTime, minutesOf, systemZone, timeOf } from '../../lib/time'
import type { BlockKind, TimeBlock } from '../schedule/contracts'
import { blockSpan, DAY_MINUTES, MIN_BLOCK_MINUTES, placementOf, type Span } from './geometry'
import type { useBlockMutations } from './query'
import { spanLabel } from './Timeline'

type Mutations = ReturnType<typeof useBlockMutations>

const kindLabels: Record<BlockKind, string> = { task: 'Task', focus: 'Focus', personal: 'Personal', routine: 'Routine', break: 'Break' }

/** Details and actions for the selected block (keyboard reachable). */
export function BlockPanel({ block, date, conflicts, mutations, onMove, onClose, onFocus, priority, onTogglePriority, focusDisabled }: {
  block: TimeBlock; date: string; conflicts: string[] | undefined; mutations: Mutations
  onMove: (block: TimeBlock, span: Span) => void; onClose: () => void; onFocus: (block: TimeBlock) => void
  priority: boolean | null; onTogglePriority: () => void; focusDisabled: boolean
}) {
  const span = blockSpan(block, date) ?? { start: 0, end: block.durationMinutes }
  const [start, setStart] = useState(timeOf(span.start))
  const [duration, setDuration] = useState(String(span.end - span.start))
  const [confirmRemove, setConfirmRemove] = useState(false)
  const error = mutations.edit.error ?? mutations.remove.error
  const setStatus = (status: TimeBlock['status']) => mutations.edit.mutate({
    id: block.id, expectedRevision: block.revision, title: block.title, areaId: block.areaId, kind: block.kind, notes: block.notes, status,
  })
  const minutes = Number(duration)
  const validTime = isWallTime(start) && Number.isInteger(minutes) && minutes >= MIN_BLOCK_MINUTES && minutesOf(start) + minutes <= DAY_MINUTES
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (validTime) onMove(block, { start: minutesOf(start), end: minutesOf(start) + minutes })
  }
  return <section className="pl-panel" aria-label={`Block ${block.title}`}>
    <div className="pl-panel-head">
      <div>
        <h3>{block.title}</h3>
        <p className="muted small">{kindLabels[block.kind]} · {spanLabel(span)}{block.status !== 'planned' ? ` · ${block.status}` : ''}</p>
      </div>
      <Button className="ghost" aria-label="Close block details" onClick={onClose}>✕</Button>
    </div>
    {conflicts && <p className="pl-warning" role="note">⚠ Overlaps {conflicts.join(', ')}. Overlaps are allowed; move a block if this is not intended.</p>}
    <form className="pl-inline-form" onSubmit={submit}>
      <label>Start<input type="time" step={900} value={start} onChange={event => setStart(event.target.value)} /></label>
      <label>Minutes<input type="number" min={MIN_BLOCK_MINUTES} max={DAY_MINUTES} step={15} value={duration}
        onChange={event => setDuration(event.target.value)} aria-invalid={!validTime} /></label>
      <Button type="submit" disabled={!validTime}>Update time</Button>
    </form>
    <div className="form-actions">
      {block.status === 'planned'
        ? <>
          <Button onClick={() => setStatus('done')}>Mark done</Button>
          <Button onClick={() => setStatus('skipped')}>Skip</Button>
        </>
        : <Button onClick={() => setStatus('planned')}>Back to planned</Button>}
      <Button onClick={() => onFocus(block)} disabled={focusDisabled}>Start focus</Button>
      {priority !== null && <Button aria-pressed={priority} onClick={onTogglePriority}>{priority ? '★ Priority' : '☆ Make priority'}</Button>}
      {confirmRemove
        ? <Button className="danger" onClick={() => mutations.remove.mutate(block.id, { onSuccess: onClose })}>Confirm remove</Button>
        : <Button onClick={() => setConfirmRemove(true)}>Remove block</Button>}
    </div>
    {block.taskId && <p className="muted small">Removing the block keeps the task and its planned date.</p>}
    {error && <ErrorNotice error={error} />}
  </section>
}

const blockKinds: Exclude<BlockKind, 'task'>[] = ['personal', 'routine', 'break', 'focus']

/** Creates a non-task block (meals, breaks, routines). Keeps its id until saved. */
export function AddBlockForm({ date, areas, defaultStart, mutations, onDone }: {
  date: string; areas: Area[]; defaultStart: number; mutations: Mutations; onDone: (id: string) => void
}) {
  const [id, setId] = useState(() => crypto.randomUUID())
  const [title, setTitle] = useState('')
  const [kind, setKind] = useState<Exclude<BlockKind, 'task'>>('personal')
  const [areaId, setAreaId] = useState('')
  const [start, setStart] = useState(timeOf(defaultStart))
  const [duration, setDuration] = useState('60')
  const minutes = Number(duration)
  const valid = title.trim() !== '' && title.length <= 200 && isWallTime(start) && Number.isInteger(minutes)
    && minutes >= MIN_BLOCK_MINUTES && minutesOf(start) + minutes <= DAY_MINUTES
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!valid || mutations.create.isPending) return
    const span = { start: minutesOf(start), end: minutesOf(start) + minutes }
    mutations.create.mutate({ id, title: title.trim(), kind, ...(areaId ? { areaId } : {}), ...placementOf(span, date, systemZone()) }, {
      onSuccess: result => { setId(crypto.randomUUID()); onDone(result.block.id) },
    })
  }
  return <form className="pl-panel pl-add-block" onSubmit={submit} aria-label="Add block">
    <h3>Add block</h3>
    <label>Title<input value={title} maxLength={200} required onChange={event => setTitle(event.target.value)} placeholder="Lunch, gym, commute…" /></label>
    <div className="pl-inline-form">
      <label>Type<select value={kind} onChange={event => setKind(event.target.value as typeof kind)}>
        {blockKinds.map(value => <option key={value} value={value}>{kindLabels[value]}</option>)}
      </select></label>
      <label>Area<select value={areaId} onChange={event => setAreaId(event.target.value)}>
        <option value="">None</option>
        {areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
      </select></label>
      <label>Start<input type="time" step={900} value={start} onChange={event => setStart(event.target.value)} /></label>
      <label>Minutes<input type="number" min={MIN_BLOCK_MINUTES} step={15} value={duration} onChange={event => setDuration(event.target.value)} /></label>
    </div>
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={!valid || mutations.create.isPending}>{mutations.create.isPending ? 'Adding…' : 'Add block'}</Button>
      <Button onClick={() => onDone('')}>Cancel</Button>
    </div>
    {mutations.create.error && <ErrorNotice error={mutations.create.error} />}
  </form>
}

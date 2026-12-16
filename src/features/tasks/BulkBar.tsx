import { useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { isLocalDate, type TaskOverview } from '../../lib/contracts'
import { taskClient } from '../../lib/native'
import { useTasksWrite } from './query'
import { postpone, type Postpone } from './views'

/**
 * Actions for a selection. Each action is one native command and one
 * transaction: move, reschedule (or postpone), complete and archive.
 */
export function BulkBar({ ids, overview, today, onClear }: {
  ids: string[]; overview: TaskOverview; today: string; onClear: () => void
}) {
  const [listId, setListId] = useState('')
  const [date, setDate] = useState('')
  const move = useTasksWrite(taskClient.move)
  const reschedule = useTasksWrite(taskClient.reschedule)
  const complete = useTasksWrite(taskClient.setStatuses)
  const archive = useTasksWrite(taskClient.archiveMany)
  const pending = move.isPending || reschedule.isPending || complete.isPending || archive.isPending
  const error = move.error ?? reschedule.error ?? complete.error ?? archive.error
  const done = { onSuccess: onClear }
  const reset = () => { move.reset(); reschedule.reset(); complete.reset(); archive.reset() }
  const open = ids.filter(id => overview.tasks.find(task => task.id === id)?.status === 'open')
  const later = (option: Postpone) => { reset(); reschedule.mutate({ ids, ...postpone(option, today) }, done) }
  return <div className="bulk-bar card" role="region" aria-label="Selected tasks">
    <strong>{ids.length} selected</strong>
    <form className="inline-form" onSubmit={event => {
      event.preventDefault()
      if (listId) { reset(); move.mutate({ ids, listId }, done) }
    }}>
      <select aria-label="Move selected to list" value={listId} onChange={e => setListId(e.target.value)}>
        <option value="">Move to…</option>
        {overview.lists.map(list => <option key={list.id} value={list.id}>{list.areaName} · {list.name}</option>)}
      </select>
      <Button type="submit" disabled={!listId || pending}>Move</Button>
    </form>
    <form className="inline-form" onSubmit={event => {
      event.preventDefault()
      if (isLocalDate(date)) { reset(); reschedule.mutate({ ids, plannedDate: date, someday: false }, done) }
    }}>
      <input type="date" aria-label="Plan selected for" value={date} onChange={e => setDate(e.target.value)} />
      <Button type="submit" disabled={!isLocalDate(date) || pending}>Reschedule</Button>
    </form>
    <Button disabled={pending} onClick={() => later('tomorrow')}>Tomorrow</Button>
    <Button disabled={pending} onClick={() => later('next_week')}>Next week</Button>
    <Button disabled={pending} onClick={() => later('someday')}>Someday</Button>
    <Button disabled={pending} onClick={() => { reset(); reschedule.mutate({ ids, plannedDate: null, someday: false }, done) }}>
      Clear plan</Button>
    <Button disabled={pending || open.length === 0} onClick={() => {
      reset()
      complete.mutate({ changes: open.map(id => ({ id, status: 'completed', operationId: crypto.randomUUID() })) }, done)
    }}>Complete{open.length !== ids.length && open.length > 0 ? ` ${open.length}` : ''}</Button>
    <Button disabled={pending} onClick={() => { reset(); archive.mutate({ ids }, done) }}>Archive</Button>
    <Button className="ghost" onClick={onClear}>Clear selection</Button>
    {error && <ErrorNotice error={error}>
      {move.error && <p className="muted">Subtasks move with their parent. Select the parent task, or detach the subtask first.</p>}
      <p className="muted">Nothing in the selection was changed.</p>
    </ErrorNotice>}
  </div>
}

import { useState } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { Task, TaskOverview } from '../../lib/contracts'
import { taskClient } from '../../lib/native'
import { ContainerError } from './AreaBoard'
import { useArchivedTasks, useTaskMutation, useTasksWrite } from './query'
import { History } from './TaskInspector'

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' })

/**
 * Archived areas, lists and tasks. Restoring is always available; permanent
 * deletion applies to archived tasks only and needs explicit confirmation.
 */
export function ArchivedView({ overview, focusId }: { overview: TaskOverview; focusId: string | null }) {
  const query = useArchivedTasks()
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [confirming, setConfirming] = useState<string[] | null>(null)
  const [history, setHistory] = useState<string | null>(focusId)
  const restoreArea = useTasksWrite(taskClient.setAreaArchived)
  const restoreList = useTasksWrite(taskClient.setListArchived)
  const remove = useTasksWrite(taskClient.deleteMany)
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading archive…</p>
  const { areas, lists, tasks } = query.data
  const archivedAreas = new Set(areas.map(entry => entry.area.id))
  const containerError = restoreArea.error ?? restoreList.error
  const toggle = (id: string) => setSelected(current => {
    const next = new Set(current)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    return next
  })
  if (areas.length + lists.length + tasks.length === 0) {
    return <Card className="empty-state"><p className="muted">Nothing archived. Archived tasks, lists and areas appear here.</p></Card>
  }
  return <div className="archive">
    {containerError && <ContainerError error={containerError} />}
    {areas.length > 0 && <section className="task-section" aria-label="Archived areas">
      <h2 className="section-label">Areas <span className="muted">{areas.length}</span></h2>
      <ul className="task-list">{areas.map(({ area, archivedAt }) => <li key={area.id} className="task-row">
        <span className="task-title">{area.name}</span>
        <span className="muted small">Archived {dateFormat.format(archivedAt)}</span>
        <Button disabled={restoreArea.isPending}
          onClick={() => restoreArea.mutate({ id: area.id, expectedRevision: area.revision, archived: false })}>Restore</Button>
      </li>)}</ul>
    </section>}
    {lists.length > 0 && <section className="task-section" aria-label="Archived lists">
      <h2 className="section-label">Lists <span className="muted">{lists.length}</span></h2>
      <ul className="task-list">{lists.map(({ list, archivedAt }) => <li key={list.id} className="task-row">
        <span className="task-title">{list.name} <span className="muted small">in {list.areaName}</span></span>
        <span className="muted small">Archived {dateFormat.format(archivedAt)}</span>
        {archivedAreas.has(list.areaId)
          ? <span className="muted small">Restore {list.areaName} first</span>
          : <Button disabled={restoreList.isPending}
            onClick={() => restoreList.mutate({ id: list.id, expectedRevision: list.revision, archived: false })}>Restore</Button>}
      </li>)}</ul>
    </section>}
    {tasks.length > 0 && <section className="task-section" aria-label="Archived tasks">
      <div className="section-toolbar">
        <h2 className="section-label">Tasks <span className="muted">{tasks.length}</span></h2>
        <span className="spacer" />
        {selected.size > 0 && <Button className="danger" onClick={() => setConfirming([...selected])}>
          Delete {selected.size} permanently…</Button>}
      </div>
      {confirming && <div className="notice confirm-bar" role="alertdialog" aria-label="Confirm permanent deletion">
        <p>Permanently delete {confirming.length === 1 ? 'this task' : `${confirming.length} tasks`} and their subtasks?
          Their completion history is removed too. This can’t be undone.</p>
        <div className="form-actions">
          <Button className="danger" autoFocus disabled={remove.isPending} onClick={() => remove.mutate({ ids: confirming }, {
            onSuccess: () => { setConfirming(null); setSelected(new Set()) },
          })}>{remove.isPending ? 'Deleting…' : 'Delete permanently'}</Button>
          <Button onClick={() => { setConfirming(null); remove.reset() }}>Cancel</Button>
        </div>
        {remove.error && <ErrorNotice error={remove.error}>
          <p className="muted">Only archived tasks can be deleted. Refresh and try again.</p></ErrorNotice>}
      </div>}
      <ul className="task-list">{tasks.map(({ task, archivedAt }) => <ArchivedRow key={task.id} task={task}
        archivedAt={archivedAt} overview={overview} selected={selected.has(task.id)} onToggle={() => toggle(task.id)}
        showHistory={history === task.id} onHistory={() => setHistory(current => current === task.id ? null : task.id)}
        onDelete={() => setConfirming([task.id])} />)}</ul>
    </section>}
  </div>
}

function ArchivedRow({ task, archivedAt, overview, selected, onToggle, showHistory, onHistory, onDelete }: {
  task: Task; archivedAt: number; overview: TaskOverview; selected: boolean; onToggle: () => void
  showHistory: boolean; onHistory: () => void; onDelete: () => void
}) {
  const restore = useTaskMutation(taskClient.restore)
  const listActive = overview.lists.some(list => list.id === task.listId)
  const parentActive = task.parentTaskId === null || overview.tasks.some(item => item.id === task.parentTaskId)
  const [target, setTarget] = useState(listActive ? task.listId : overview.lists[0]?.id ?? '')
  return <li className={`task-row archived${task.status === 'completed' ? ' done' : ''}`}>
    <input type="checkbox" className="select-box" checked={selected} onChange={onToggle} aria-label={`Select ${task.title}`} />
    <span className="task-title">{task.title}{task.parentTaskId && <span className="muted small"> (subtask)</span>}</span>
    <span className="muted small">Archived {dateFormat.format(archivedAt)}</span>
    {!listActive && task.parentTaskId === null && <select aria-label={`Restore ${task.title} to list`} value={target}
      onChange={e => setTarget(e.target.value)}>
      {overview.lists.map(list => <option key={list.id} value={list.id}>{list.areaName} · {list.name}</option>)}
    </select>}
    <Button disabled={restore.isPending || !parentActive || (!listActive && task.parentTaskId === null && !target)}
      title={parentActive ? undefined : 'Restore its parent task first'}
      onClick={() => restore.mutate(listActive || task.parentTaskId !== null ? { id: task.id } : { id: task.id, listId: target })}>
      Restore</Button>
    <Button aria-expanded={showHistory} onClick={onHistory}>History</Button>
    <Button className="danger" onClick={onDelete}>Delete…</Button>
    {!parentActive && <span className="row-error">Restore its parent task first.</span>}
    {restore.error && <span className="row-error" role="alert">Couldn’t restore. Check the destination list and try again.</span>}
    {showHistory && <div className="row-detail"><History taskId={task.id} /></div>}
  </li>
}

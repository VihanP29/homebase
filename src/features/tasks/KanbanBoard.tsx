import { useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Stage, Task, TaskOverview } from '../../lib/contracts'
import { useTaskStage, useTaskStatus } from './query'
import { dragTask, draggedTask, QuickAdd, taskDragType } from './TaskRow'
import { useLookups } from './TaskRows'
import { dateLabel, kanban, subtaskProgress, type BoardColumn } from './views'

type Column = BoardColumn['id']
const doneLimit = 30

/**
 * To do / In progress / Done. Dragging between open columns sets the stage.
 * Dropping on Done never completes directly: it asks for confirmation. Every
 * card also has a "Move to" control as the keyboard alternative.
 */
export function KanbanBoard({ overview, tasks, today, openId, onOpen }: {
  overview: TaskOverview; tasks: Task[]; today: string; openId: string | null; onOpen: (task: Task) => void
}) {
  const stage = useTaskStage()
  const status = useTaskStatus()
  const [confirm, setConfirm] = useState<Task | null>(null)
  const [over, setOver] = useState<Column | null>(null)
  const columns = kanban(tasks)
  const byId = new Map(tasks.map(task => [task.id, task]))

  const moveTo = (task: Task, column: Column, fromDrag: boolean) => {
    if (column === 'done') {
      if (task.status === 'completed') return
      if (fromDrag) setConfirm(task)
      else status.toggle(task)
      return
    }
    if (task.stage !== column) stage.mutate({ id: task.id, stage: column })
    if (task.status === 'completed') status.toggle(task)
  }

  return <div className="board">
    {confirm && <div className="notice confirm-bar" role="alertdialog" aria-label="Confirm completion">
      <p>Complete “{confirm.title}”?</p>
      <div className="form-actions">
        <Button className="primary" autoFocus onClick={() => { status.toggle(confirm); setConfirm(null) }}>Complete</Button>
        <Button onClick={() => setConfirm(null)}>Cancel</Button>
      </div>
    </div>}
    {(stage.error || status.error) && <ErrorNotice error={(stage.error ?? status.error)!} />}
    <div className="board-columns">
      {columns.map(column => <section key={column.id} aria-label={`${column.label} column`}
        className={`board-column card${over === column.id ? ' drop-target' : ''}`}
        onDragOver={event => {
          if (!event.dataTransfer.types.includes(taskDragType)) return
          event.preventDefault()
          setOver(column.id)
        }}
        onDragLeave={() => setOver(null)}
        onDrop={event => {
          setOver(null)
          const task = byId.get(draggedTask(event))
          if (!task) return
          event.preventDefault()
          moveTo(task, column.id, true)
        }}>
        <h2 className="section-label">{column.label} <span className="muted">{column.tasks.length}</span></h2>
        <ul className="board-cards">
          {(column.id === 'done' ? column.tasks.slice(0, doneLimit) : column.tasks).map(task =>
            <Card key={task.id} task={task} overview={overview} today={today} open={task.id === openId}
              column={column.id} onOpen={onOpen} onMove={target => moveTo(task, target, false)} />)}
        </ul>
        {column.tasks.length === 0 && <p className="muted small">
          {column.id === 'done' ? 'Completed tasks appear here.' : 'Drop a card here or use Move to.'}</p>}
        {column.id === 'done' && column.tasks.length > doneLimit &&
          <p className="muted small">{column.tasks.length - doneLimit} more in Completed.</p>}
        {column.id !== 'done' && <QuickAdd compact label={`Add to ${column.label}`} defaults={{ stage: column.id as Stage }} />}
      </section>)}
    </div>
  </div>
}

function Card({ task, overview, today, open, column, onOpen, onMove }: {
  task: Task; overview: TaskOverview; today: string; open: boolean; column: Column
  onOpen: (task: Task) => void; onMove: (column: Column) => void
}) {
  const { lists, blocked } = useLookups(overview)
  const progress = subtaskProgress(overview.tasks, task.id)
  const waiting = blocked.get(task.id) ?? 0
  return <li className={`board-card${open ? ' selected' : ''}${task.status === 'completed' ? ' done' : ''}`}
    draggable onDragStart={event => dragTask(event, task)}>
    <button type="button" className="task-title" onClick={() => onOpen(task)}>{task.title}</button>
    <div className="task-meta">
      {task.priority !== null && <span className={`flag p${task.priority}`} aria-label={`Priority ${task.priority}`}>⚑</span>}
      <span className="chip">{lists.get(task.listId)?.name}</span>
      {progress.total > 0 && <span className="chip">☑ {progress.done}/{progress.total}</span>}
      {waiting > 0 && <span className="chip blocked">Blocked · {waiting}</span>}
      {task.dueDate && <span className={`chip${task.status === 'open' && task.dueDate < today ? ' overdue' : ''}`}>
        Due · {dateLabel(task.dueDate, today)}</span>}
    </div>
    <label className="move-to small">Move to
      <select value={column} onChange={event => onMove(event.target.value as Column)}>
        <option value="todo">To do</option>
        <option value="doing">In progress</option>
        <option value="done">Done (complete)</option>
      </select>
    </label>
  </li>
}

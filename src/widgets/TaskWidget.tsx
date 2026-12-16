import { Button, ErrorNotice } from '../components/ui'
import { QuickAdd, TaskRow } from '../features/tasks/TaskRow'
import { useTasks, useToday } from '../features/tasks/query'
import { priorityTasks, todayFocus } from '../features/tasks/views'
import type { TaskWidgetConfig } from './registry'

/** Renders a filtered view of the shared task query; it holds no task copies. */
export function TaskWidget({ config }: { config: TaskWidgetConfig }) {
  const query = useTasks()
  const today = useToday()
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading tasks…</p>
  const lists = new Map(query.data.lists.map(list => [list.id, list]))
  const all = config.filter === 'today' ? todayFocus(query.data.tasks, today) : priorityTasks(query.data.tasks)
  const shown = all.slice(0, config.limit)
  return <>
    {shown.length === 0
      ? <p className="muted">{config.filter === 'today' ? 'Nothing planned or due today.' : 'No prioritized open tasks. Set a priority in Tasks.'}</p>
      : <ul className="task-list compact">
        {shown.map(task => <TaskRow key={task.id} task={task} today={today} list={lists.get(task.listId)} />)}
      </ul>}
    {all.length > shown.length && <a className="muted small" href="#tasks">{all.length - shown.length} more in Tasks</a>}
    {config.filter === 'today' && <QuickAdd defaults={{ plannedDate: today }} label="Add to today" />}
  </>
}

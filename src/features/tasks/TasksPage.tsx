import { useMemo, useState } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { QuickAdd, TaskRow } from './TaskRow'
import { TaskInspector } from './TaskInspector'
import { useTasks, useToday } from './query'
import { createDefaults, sections, type ViewId } from './views'

const views: { id: ViewId; label: string }[] = [
  { id: 'today', label: 'Today' }, { id: 'tomorrow', label: 'Tomorrow' }, { id: 'upcoming', label: 'Upcoming' },
  { id: 'all', label: 'All' }, { id: 'completed', label: 'Completed' },
]

export default function TasksPage() {
  const query = useTasks()
  const today = useToday()
  const [view, setView] = useState<ViewId>('today')
  const [selected, setSelected] = useState<string | null>(null)
  const overview = query.data
  const lists = useMemo(() => new Map(overview?.lists.map(list => [list.id, list])), [overview])
  const groups = overview ? sections(overview.tasks, view, today) : []
  const visible = groups.filter(group => group.tasks.length > 0)
  const task = overview?.tasks.find(item => item.id === selected)

  return <div className={`tasks-layout${task ? ' with-inspector' : ''}`}>
    <div className="page-column wide">
      <header className="page-header"><h1 tabIndex={-1}>Tasks</h1></header>
      <nav className="filter-bar" aria-label="Task views">
        {views.map(item => <Button key={item.id} aria-pressed={view === item.id} onClick={() => setView(item.id)}>{item.label}</Button>)}
        {overview?.lists.map(list => <Button key={list.id} aria-pressed={view === `list:${list.id}`}
          onClick={() => setView(`list:${list.id}`)}>{list.name}</Button>)}
      </nav>
      {view !== 'completed' && <QuickAdd key={view} defaults={createDefaults(view, today)} />}
      {!overview ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading tasks…</p>
        : visible.length === 0
          ? <Card className="empty-state"><p className="muted">{view === 'completed' ? 'Nothing completed yet.' : 'Nothing here. Add a task above.'}</p></Card>
          : visible.map(group => <section key={group.id} className="task-section" aria-label={group.label}>
            {groups.length > 1 && <h2 className="section-label">{group.label} <span className="muted">{group.tasks.length}</span></h2>}
            <ul className="task-list">
              {group.tasks.map(item => <TaskRow key={item.id} task={item} today={today} selected={item.id === selected}
                list={lists.get(item.listId)} onOpen={next => setSelected(next.id)} />)}
            </ul>
          </section>)}
    </div>
    {task && overview && <TaskInspector key={task.id} task={task} lists={overview.lists}
      onClose={() => setSelected(null)} />}
  </div>
}

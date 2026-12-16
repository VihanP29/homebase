import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { navigate, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { Priority, Task, TaskOverview } from '../../lib/contracts'
import { taskClient } from '../../lib/native'
import { AreaCard, NewArea } from './AreaBoard'
import { ArchivedView } from './ArchivedView'
import { BulkBar } from './BulkBar'
import { KanbanBoard } from './KanbanBoard'
import { useTasks, useTaskStatus, useTasksWrite, useToday } from './query'
import { TaskInspector } from './TaskInspector'
import { QuickAdd } from './TaskRow'
import { TaskRows, type RowContext } from './TaskRows'
import {
  applyFilters, areaGroups, createDefaults, hasFilters, noFilters, sections, taskIdFromParam, usedTags, viewForTask,
  type Filters, type ViewId,
} from './views'
import './tasks.css'

const views: { id: ViewId; label: string }[] = [
  { id: 'today', label: 'Today' }, { id: 'tomorrow', label: 'Tomorrow' }, { id: 'upcoming', label: 'Upcoming' },
  { id: 'all', label: 'All' }, { id: 'someday', label: 'Someday' }, { id: 'board', label: 'Board' },
  { id: 'completed', label: 'Completed' }, { id: 'archived', label: 'Archived' },
]
const empty: Partial<Record<string, string>> = {
  today: 'Nothing planned or due today. Add a task above.',
  tomorrow: 'Nothing planned or due tomorrow.',
  upcoming: 'No upcoming plans or deadlines.',
  someday: 'No Someday tasks. Postpone a task to Someday to park it here.',
  completed: 'Nothing completed yet.',
}

export default function TasksPage() {
  const query = useTasks()
  const today = useToday()
  const { param } = useLocation()
  const openId = taskIdFromParam(param)
  const [view, setView] = useState<ViewId>('today')
  const [filters, setFilters] = useState<Filters>(noFilters)
  const [selection, setSelection] = useState<Set<string> | null>(null)
  const [focusId, setFocusId] = useState<string | null>(null)
  const page = useRef<HTMLDivElement>(null)
  const status = useTaskStatus()
  const move = useTasksWrite(taskClient.move)
  const overview = query.data
  const task = overview?.tasks.find(item => item.id === openId)

  const open = useCallback((next: Task | string) => navigate('tasks', typeof next === 'string' ? next : next.id), [])
  const close = useCallback(() => {
    const id = openId
    navigate('tasks')
    // Return focus to the row the inspector belonged to.
    requestAnimationFrame(() => page.current?.querySelector<HTMLElement>(`[data-task-row="${id}"]`)?.focus())
  }, [openId])
  const show = (next: ViewId) => { setView(next); setSelection(current => current && new Set()) }

  // Deep link `#tasks/<id>`: once per linked id, show a view containing the task
  // and drop filters hiding it. Later refetches never override the chosen view.
  const linked = useRef<string | null>(null)
  useEffect(() => {
    if (!openId) { linked.current = null; return }
    const target = overview?.tasks.find(item => item.id === openId)
    if (!overview || !target || linked.current === openId) return
    linked.current = openId
    setView(current => viewForTask(target, current, today, overview.lists))
    setFilters(current => applyFilters([target], current, overview.lists).length ? current : noFilters)
    setFocusId(openId)
  }, [overview, openId, today])

  // Keep exactly one roving tab stop among the visible rows.
  useEffect(() => {
    const ids = [...page.current?.querySelectorAll<HTMLElement>('[data-task-row]') ?? []].map(row => row.dataset.taskRow!)
    if (focusId === null || !ids.includes(focusId)) {
      const next = ids[0] ?? null
      if (next !== focusId) setFocusId(next)
    }
  })

  const filtered = useMemo(() => overview ? applyFilters(overview.tasks, filters, overview.lists) : [], [overview, filters])
  const toggleSelection = useCallback((id: string) => setSelection(current => {
    const next = new Set(current ?? [])
    if (next.has(id)) next.delete(id)
    else next.add(id)
    return next
  }), [])

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement
    if (event.key === 'Escape' && openId) { event.preventDefault(); close(); return }
    const id = target.dataset.taskRow
    if (!id || event.metaKey || event.ctrlKey || event.altKey) return
    const rows = [...page.current!.querySelectorAll<HTMLElement>('[data-task-row]')]
    const index = rows.indexOf(target)
    const focus = (row: HTMLElement | undefined) => { if (row) { row.focus(); setFocusId(row.dataset.taskRow!) } }
    const current = overview?.tasks.find(item => item.id === id)
    switch (event.key) {
      case 'ArrowDown': case 'j': focus(rows[index + 1]); break
      case 'ArrowUp': case 'k': focus(rows[index - 1]); break
      case 'Home': focus(rows[0]); break
      case 'End': focus(rows[rows.length - 1]); break
      case 'x': case ' ': if (current) status.toggle(current); break
      case 'Enter': open(id); break
      case 's': if (selection) toggleSelection(id); else return; break
      default: return
    }
    event.preventDefault()
  }

  const context: RowContext | null = overview ? {
    overview, today, onOpen: open, openId, focusId, selection, toggleSelection,
    onMove: (taskId, listId, beforeId) => move.mutate({ ids: [taskId], listId, beforeId }),
  } : null

  return <div className={`tasks-layout${openId && overview ? ' with-inspector' : ''}`} ref={page} onKeyDown={onKeyDown}
    onFocus={event => { const id = (event.target as HTMLElement).dataset.taskRow; if (id) setFocusId(id) }}>
    <div className="page-column wide">
      <header className="page-header tasks-header">
        <h1 tabIndex={-1}>Tasks</h1>
        <span className="spacer" />
        <KeyboardHelp />
      </header>
      <nav className="filter-bar view-tabs" aria-label="Task views">
        {views.map(item => <Button key={item.id} aria-pressed={view === item.id} onClick={() => show(item.id)}>{item.label}</Button>)}
      </nav>
      {overview && <Toolbar overview={overview} view={view} filters={filters} setFilters={setFilters}
        selecting={selection !== null} onSelecting={on => setSelection(on ? new Set() : null)} onView={show} />}
      {selection && selection.size > 0 && overview && <BulkBar ids={[...selection]} overview={overview} today={today}
        onClear={() => setSelection(new Set())} />}
      {move.error && <ErrorNotice error={move.error}><p className="muted">Subtasks move with their parent task.</p></ErrorNotice>}
      {!overview || !context ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading tasks…</p>
        : <ViewBody view={view} overview={overview} tasks={filtered} context={context} onView={show} openId={openId} />}
    </div>
    {openId && overview && (task
      ? <TaskInspector key={task.id} task={task} overview={overview} today={today} onClose={close} onOpen={open} />
      : <aside className="inspector card" aria-label="Task details">
        <p role="alert">This task isn’t among your active tasks. It may be archived, in an archived list, or deleted.</p>
        <div className="form-actions">
          <Button onClick={() => show('archived')}>Open Archived</Button>
          <Button onClick={close}>Close</Button>
        </div>
      </aside>)}
  </div>
}

function ViewBody({ view, overview, tasks, context, onView, openId }: {
  view: ViewId; overview: TaskOverview; tasks: Task[]; context: RowContext; onView: (view: ViewId) => void; openId: string | null
}) {
  const { today } = context
  if (view === 'archived') return <ArchivedView overview={overview} focusId={openId} />
  if (view === 'board') return <KanbanBoard overview={overview} tasks={tasks} today={today} openId={openId} onOpen={context.onOpen} />
  if (view === 'all' || view.startsWith('area:')) {
    const groups = areaGroups(overview, tasks, today)
    if (view === 'all') return <>
      <QuickAdd key={view} defaults={{}} label="Add a task" />
      <div className="area-grid">
        {groups.map(group => <AreaCard key={group.area.id} group={group} areas={overview.areas} context={context} onView={onView} />)}
      </div>
      <div className="form-actions area-actions"><NewArea /></div>
    </>
    const group = groups.find(item => `area:${item.area.id}` === view)
    if (!group) return <Missing what="area" onView={onView} />
    return <>
      <Crumbs items={[{ label: 'All', view: 'all' }, { label: group.area.name }]} onView={onView} />
      <AreaCard group={group} areas={overview.areas} context={context} onView={onView} expanded />
    </>
  }
  const list = view.startsWith('list:') ? overview.lists.find(item => `list:${item.id}` === view) : undefined
  if (view.startsWith('list:') && !list) return <Missing what="list" onView={onView} />
  const groups = sections(tasks, view, today, overview.lists)
  const visible = groups.filter(group => group.tasks.length > 0)
  const listContext = list ? { ...context, hideList: true } : { ...context, onMove: undefined }
  return <>
    {list && <Crumbs items={[{ label: 'All', view: 'all' }, { label: list.areaName, view: `area:${list.areaId}` }, { label: list.name }]}
      onView={onView} />}
    {view !== 'completed' && <QuickAdd key={view} defaults={createDefaults(view, today)}
      label={view === 'upcoming' ? 'Add a task for tomorrow' : view === 'someday' ? 'Add a Someday task' : 'Add a task'} />}
    {visible.length === 0
      ? <Card className="empty-state"><p className="muted">{empty[view] ?? 'No open tasks in this list. Add one above.'}</p></Card>
      : visible.map(group => <section key={group.id} className="task-section" aria-label={group.label}>
        {groups.length > 1 && <h2 className="section-label">{group.label} <span className="muted">{group.tasks.length}</span></h2>}
        <TaskRows tasks={group.tasks} context={listContext} />
      </section>)}
  </>
}

function Missing({ what, onView }: { what: string; onView: (view: ViewId) => void }) {
  return <Card className="empty-state">
    <p className="muted">This {what} is archived or no longer exists.</p>
    <div className="form-actions centered"><Button onClick={() => onView('all')}>Show all tasks</Button>
      <Button onClick={() => onView('archived')}>Open Archived</Button></div>
  </Card>
}

function Crumbs({ items, onView }: { items: { label: string; view?: ViewId }[]; onView: (view: ViewId) => void }) {
  return <nav className="crumbs" aria-label="Breadcrumb"><ol>
    {items.map((item, index) => <li key={index}>{item.view
      ? <button type="button" className="link-button" onClick={() => onView(item.view!)}>{item.label}</button>
      : <span aria-current="page">{item.label}</span>}</li>)}
  </ol></nav>
}

function Toolbar({ overview, view, filters, setFilters, selecting, onSelecting, onView }: {
  overview: TaskOverview; view: ViewId; filters: Filters; setFilters: (filters: Filters) => void
  selecting: boolean; onSelecting: (on: boolean) => void; onView: (view: ViewId) => void
}) {
  const tags = usedTags(overview.tasks)
  const filterable = view !== 'archived'
  return <div className="task-toolbar">
    {filterable && <>
      <label className="filter">Priority
        <select value={filters.priority ?? ''} onChange={e => setFilters({ ...filters,
          priority: e.target.value === '' ? null : e.target.value === 'none' ? 'none' : Number(e.target.value) as Priority })}>
          <option value="">Any</option><option value={1}>High</option><option value={2}>Medium</option>
          <option value={3}>Low</option><option value="none">None</option>
        </select></label>
      <label className="filter">Tag
        <select value={filters.tag ?? ''} onChange={e => setFilters({ ...filters, tag: e.target.value || null })}>
          <option value="">Any</option>
          {tags.map(tag => <option key={tag} value={tag}>#{tag}</option>)}
        </select></label>
      <label className="filter">Area or list
        <select value={filters.scope ?? ''} onChange={e => setFilters({ ...filters, scope: e.target.value || null })}>
          <option value="">All</option>
          {overview.areas.map(area => <optgroup key={area.id} label={area.name}>
            <option value={`area:${area.id}`}>All of {area.name}</option>
            {overview.lists.filter(list => list.areaId === area.id).map(list =>
              <option key={list.id} value={`list:${list.id}`}>{list.name}</option>)}
          </optgroup>)}
        </select></label>
      {hasFilters(filters) && <Button className="ghost" onClick={() => setFilters(noFilters)}>Clear filters</Button>}
    </>}
    <span className="spacer" />
    {view !== 'board' && view !== 'archived' &&
      <Button aria-pressed={selecting} onClick={() => onSelecting(!selecting)}>{selecting ? 'Done selecting' : 'Select'}</Button>}
    {filters.scope && view !== filters.scope && filterable && <Button className="ghost"
      onClick={() => onView(filters.scope as ViewId)}>Open {filters.scope.startsWith('area:') ? 'area' : 'list'}</Button>}
  </div>
}

function KeyboardHelp() {
  return <details className="kbd-help">
    <summary className="button">Keyboard</summary>
    <div className="kbd-panel card" role="note" aria-label="Keyboard shortcuts">
      <dl>
        <dt><kbd>↑</kbd> <kbd>↓</kbd> or <kbd>k</kbd> <kbd>j</kbd></dt><dd>Move between tasks</dd>
        <dt><kbd>x</kbd> or <kbd>Space</kbd></dt><dd>Complete or reopen</dd>
        <dt><kbd>Enter</kbd></dt><dd>Open details</dd>
        <dt><kbd>Esc</kbd></dt><dd>Close details</dd>
        <dt><kbd>s</kbd></dt><dd>Select (while selecting)</dd>
      </dl>
      <p className="muted small">Instead of dragging, use the List field in details, Select then Move, or Move to on board cards.</p>
    </div>
  </details>
}

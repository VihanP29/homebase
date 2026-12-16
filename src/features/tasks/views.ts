import { isId, type Area, type Priority, type Stage, type Task, type TaskList, type TaskOverview } from '../../lib/contracts'

/** Local calendar date (YYYY-MM-DD) in the user's current time zone. */
export function localDate(now = new Date(), offsetDays = 0): string {
  const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() + offsetDays)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

/** Adds days to a local date without passing through UTC. */
export const addDays = (date: string, days: number) => localDate(new Date(`${date}T12:00:00`), days)

export type ViewId = 'today' | 'tomorrow' | 'upcoming' | 'all' | 'someday' | 'completed' | 'board' | 'archived'
  | `area:${string}` | `list:${string}`
export type Section = { id: string; label: string; tasks: Task[] }

const open = (task: Task) => task.status === 'open'
const firstDate = (task: Task) => [task.plannedDate, task.dueDate].filter((d): d is string => d !== null).sort()[0]
const byDate = (a: Task, b: Task) => (firstDate(a) ?? '9999').localeCompare(firstDate(b) ?? '9999')
const byPriority = (a: Task, b: Task) => (a.priority ?? 9) - (b.priority ?? 9)
const byCompletion = (a: Task, b: Task) => (b.completedAt ?? 0) - (a.completedAt ?? 0)

/**
 * Today = planned for today or due today. Overdue deadlines and earlier plans are
 * shown separately and never moved automatically (no forced rollover).
 */
export function sections(tasks: Task[], view: ViewId, today: string, lists: TaskList[] = []): Section[] {
  const tomorrow = addDays(today, 1)
  if (view === 'today') return [
    { id: 'overdue', label: 'Overdue', tasks: tasks.filter(t => open(t) && t.dueDate !== null && t.dueDate < today) },
    { id: 'earlier', label: 'Planned earlier', tasks: tasks.filter(t => open(t) && t.plannedDate !== null && t.plannedDate < today
      && !(t.dueDate !== null && t.dueDate <= today)) },
    { id: 'today', label: 'Today', tasks: tasks.filter(t => open(t) && (t.plannedDate === today || t.dueDate === today)).sort(byPriority) },
  ]
  if (view === 'tomorrow') return [{ id: 'tomorrow', label: 'Tomorrow',
    tasks: tasks.filter(t => open(t) && (t.plannedDate === tomorrow || t.dueDate === tomorrow)).sort(byPriority) }]
  if (view === 'upcoming') return [{ id: 'upcoming', label: 'Upcoming',
    tasks: tasks.filter(t => open(t) && (firstDate(t) ?? '') > today).sort(byDate) }]
  if (view === 'someday') return [{ id: 'someday', label: 'Someday', tasks: tasks.filter(t => open(t) && t.someday) }]
  if (view === 'completed') return [{ id: 'completed', label: 'Completed', tasks: tasks.filter(t => !open(t)).sort(byCompletion) }]
  if (view === 'all') return [
    { id: 'scheduled', label: 'Scheduled', tasks: tasks.filter(t => open(t) && firstDate(t) !== undefined).sort(byDate) },
    { id: 'unscheduled', label: 'No date', tasks: tasks.filter(t => open(t) && firstDate(t) === undefined) },
  ]
  if (view.startsWith('area:')) {
    const areaId = view.slice(5)
    return lists.filter(list => list.areaId === areaId).map(list => ({
      id: `list:${list.id}`, label: list.name, tasks: tasks.filter(t => open(t) && t.listId === list.id),
    }))
  }
  if (view.startsWith('list:')) {
    const listId = view.slice(5)
    return [
      { id: view, label: 'Open', tasks: tasks.filter(t => open(t) && t.listId === listId) },
      { id: `${view}:done`, label: 'Completed', tasks: tasks.filter(t => !open(t) && t.listId === listId).sort(byCompletion) },
    ]
  }
  return []
}

/** Whether a task appears in a view's sections (used to keep deep links in view). */
export function viewContains(view: ViewId, task: Task, today: string, lists: TaskList[] = []): boolean {
  if (view === 'board') return task.parentTaskId === null
  if (view === 'archived') return false
  return sections([task], view, today, lists).some(section => section.tasks.length > 0)
}

/** The view a deep link should show: the current one when it already contains the task. */
export function viewForTask(task: Task, current: ViewId, today: string, lists: TaskList[] = []): ViewId {
  if (viewContains(current, task, today, lists)) return current
  if (task.status === 'completed') return 'completed'
  if (viewContains('today', task, today)) return 'today'
  if (task.someday) return 'someday'
  return `list:${task.listId}`
}

/** `#tasks/<taskId>`: a canonical task id or nothing. */
export const taskIdFromParam = (param: string | null): string | null => param !== null && isId(param) ? param : null

/** One row with its subtasks. A subtask whose parent isn't in the same set is its own row. */
export type Nested = { task: Task; subtasks: Task[] }
export function nest(tasks: Task[]): Nested[] {
  const present = new Set(tasks.map(task => task.id))
  const children = new Map<string, Task[]>()
  for (const task of tasks) {
    if (task.parentTaskId !== null && present.has(task.parentTaskId)) {
      children.set(task.parentTaskId, [...children.get(task.parentTaskId) ?? [], task])
    }
  }
  return tasks.filter(task => task.parentTaskId === null || !present.has(task.parentTaskId))
    .map(task => ({ task, subtasks: children.get(task.id) ?? [] }))
}

/** Subtask progress of a parent, from the whole overview. */
export function subtaskProgress(tasks: Task[], parentId: string): { done: number; total: number } {
  const subtasks = tasks.filter(task => task.parentTaskId === parentId)
  return { done: subtasks.filter(task => !open(task)).length, total: subtasks.length }
}

export type Filters = { priority: Priority | 'none' | null; tag: string | null; scope: string | null }
export const noFilters: Filters = { priority: null, tag: null, scope: null }
export const hasFilters = (filters: Filters) => filters.priority !== null || filters.tag !== null || filters.scope !== null

/** Priority, tag (case-insensitive) and `area:<id>` / `list:<id>` scope filters. */
export function applyFilters(tasks: Task[], filters: Filters, lists: TaskList[]): Task[] {
  const areaOf = new Map(lists.map(list => [list.id, list.areaId]))
  const tag = filters.tag?.toLowerCase() ?? null
  return tasks.filter(task => {
    if (filters.priority === 'none' ? task.priority !== null : filters.priority !== null && task.priority !== filters.priority) return false
    if (tag !== null && !task.tags.some(name => name.toLowerCase() === tag)) return false
    if (filters.scope?.startsWith('list:') && task.listId !== filters.scope.slice(5)) return false
    if (filters.scope?.startsWith('area:') && areaOf.get(task.listId) !== filters.scope.slice(5)) return false
    return true
  })
}

/** Tag names used by at least one task, for the tag filter. */
export function usedTags(tasks: Task[]): string[] {
  const names = new Map<string, string>()
  for (const name of tasks.flatMap(task => task.tags)) if (!names.has(name.toLowerCase())) names.set(name.toLowerCase(), name)
  return [...names.values()].sort((a, b) => a.localeCompare(b))
}

export type BoardColumn = { id: Stage | 'done'; label: string; tasks: Task[] }
/** Kanban: open top-level tasks by stage; completed tasks are the Done column, newest first. */
export function kanban(tasks: Task[]): BoardColumn[] {
  const top = tasks.filter(task => task.parentTaskId === null)
  return [
    { id: 'todo', label: 'To do', tasks: top.filter(t => open(t) && t.stage === 'todo') },
    { id: 'doing', label: 'In progress', tasks: top.filter(t => open(t) && t.stage === 'doing') },
    { id: 'done', label: 'Done', tasks: top.filter(t => !open(t)).sort(byCompletion) },
  ]
}

export type Postpone = 'tomorrow' | 'next_week' | 'someday'
/**
 * Quick postponement of the planned date. Tomorrow is the next day, next week is
 * the following Monday, Someday clears the plan. The deadline never changes.
 */
export function postpone(option: Postpone, today: string): { plannedDate: string | null; someday: boolean } {
  if (option === 'someday') return { plannedDate: null, someday: true }
  if (option === 'tomorrow') return { plannedDate: addDays(today, 1), someday: false }
  const weekday = new Date(`${today}T12:00:00`).getDay()
  return { plannedDate: addDays(today, (8 - weekday) % 7 || 7), someday: false }
}

export type AreaGroup = { area: Area; lists: { list: TaskList; tasks: Task[] }[]; done: number; total: number }
/**
 * Area cards for the All view: each area's lists with open tasks plus tasks
 * completed today, and progress over those top-level tasks.
 */
export function areaGroups(overview: Pick<TaskOverview, 'areas' | 'lists'>, tasks: Task[], today: string): AreaGroup[] {
  const shown = (task: Task) => open(task) || (task.completedAt !== null && localDate(new Date(task.completedAt)) === today)
  return overview.areas.map(area => {
    const lists = overview.lists.filter(list => list.areaId === area.id)
      .map(list => ({ list, tasks: tasks.filter(task => task.listId === list.id && shown(task)) }))
    const top = lists.flatMap(entry => entry.tasks).filter(task => task.parentTaskId === null)
    return { area, lists, done: top.filter(task => !open(task)).length, total: top.length }
  })
}

/** Open tasks for today's focus: due or planned today, plus overdue deadlines. */
export function todayFocus(tasks: Task[], today: string): Task[] {
  return tasks.filter(t => open(t) && (t.plannedDate === today || (t.dueDate !== null && t.dueDate <= today)))
    .sort((a, b) => byPriority(a, b) || byDate(a, b))
}

export function priorityTasks(tasks: Task[]): Task[] {
  return tasks.filter(t => open(t) && t.priority !== null).sort((a, b) => byPriority(a, b) || byDate(a, b))
}

export type CreateDefaults = { plannedDate?: string; listId?: string; someday?: boolean; stage?: Stage; parentTaskId?: string }
/** Default fields for inline creation so a task added in a view appears there. */
export function createDefaults(view: ViewId, today: string): CreateDefaults {
  if (view === 'today') return { plannedDate: today }
  if (view === 'tomorrow' || view === 'upcoming') return { plannedDate: addDays(today, 1) }
  if (view === 'someday') return { someday: true }
  if (view.startsWith('list:')) return { listId: view.slice(5) }
  return {}
}

/** Short relative label for a local date. */
export function dateLabel(date: string, today: string): string {
  if (date === today) return 'Today'
  if (date === addDays(today, 1)) return 'Tomorrow'
  if (date === addDays(today, -1)) return 'Yesterday'
  const [year, month, day] = date.split('-').map(Number)
  const value = new Date(year, month - 1, day)
  return value.toLocaleDateString(undefined, { month: 'short', day: 'numeric',
    ...(year !== Number(today.slice(0, 4)) ? { year: 'numeric' } : {}) })
}

/** "45m", "1h", "1h 30m". */
export function estimateLabel(minutes: number): string {
  const hours = Math.floor(minutes / 60)
  const rest = minutes % 60
  return hours === 0 ? `${rest}m` : rest === 0 ? `${hours}h` : `${hours}h ${rest}m`
}

/** Parses "90", "45m", "1h", "1h 30m", "1.5h" into minutes (1..10080) or undefined. */
export function parseEstimate(input: string): number | null | undefined {
  const text = input.trim().toLowerCase()
  if (text === '') return null
  const match = /^(?:(\d+(?:\.\d+)?)\s*h)?\s*(?:(\d+)\s*m?)?$/.exec(text)
  if (!match || (match[1] === undefined && match[2] === undefined)) return undefined
  const minutes = Math.round(Number(match[1] ?? 0) * 60) + Number(match[2] ?? 0)
  return minutes >= 1 && minutes <= 10080 ? minutes : undefined
}

/** Splits a comma-separated tag field into names (Rust normalizes and deduplicates). */
export const parseTags = (input: string) => input.split(',').map(name => name.trim()).filter(name => name !== '')

import type { Task } from '../../lib/contracts'

/** Local calendar date (YYYY-MM-DD) in the user's current time zone. */
export function localDate(now = new Date(), offsetDays = 0): string {
  const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() + offsetDays)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export type ViewId = 'today' | 'tomorrow' | 'upcoming' | 'all' | 'completed' | `list:${string}`
export type Section = { id: string; label: string; tasks: Task[] }

const open = (task: Task) => task.status === 'open'
const firstDate = (task: Task) => [task.plannedDate, task.dueDate].filter((d): d is string => d !== null).sort()[0]
const byDate = (a: Task, b: Task) => (firstDate(a) ?? '9999').localeCompare(firstDate(b) ?? '9999')
const byPriority = (a: Task, b: Task) => (a.priority ?? 9) - (b.priority ?? 9)

/**
 * Today = planned for today or due today. Overdue deadlines and earlier plans are
 * shown separately and never moved automatically (no forced rollover).
 */
export function sections(tasks: Task[], view: ViewId, today: string): Section[] {
  const tomorrow = localDate(new Date(`${today}T12:00:00`), 1)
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
  if (view === 'completed') return [{ id: 'completed', label: 'Completed',
    tasks: tasks.filter(t => !open(t)).sort((a, b) => (b.completedAt ?? 0) - (a.completedAt ?? 0)) }]
  if (view === 'all') return [
    { id: 'scheduled', label: 'Scheduled', tasks: tasks.filter(t => open(t) && firstDate(t) !== undefined).sort(byDate) },
    { id: 'unscheduled', label: 'No date', tasks: tasks.filter(t => open(t) && firstDate(t) === undefined) },
  ]
  const listId = view.slice(5)
  return [{ id: view, label: 'Open', tasks: tasks.filter(t => open(t) && t.listId === listId) }]
}

/** Open tasks for today's focus: due or planned today, plus overdue deadlines. */
export function todayFocus(tasks: Task[], today: string): Task[] {
  return tasks.filter(t => open(t) && (t.plannedDate === today || (t.dueDate !== null && t.dueDate <= today)))
    .sort((a, b) => byPriority(a, b) || byDate(a, b))
}

export function priorityTasks(tasks: Task[]): Task[] {
  return tasks.filter(t => open(t) && t.priority !== null).sort((a, b) => byPriority(a, b) || byDate(a, b))
}

/** Default dates for inline creation so a task added in a view appears there. */
export function createDefaults(view: ViewId, today: string): { plannedDate?: string; listId?: string } {
  if (view === 'today') return { plannedDate: today }
  if (view === 'tomorrow') return { plannedDate: localDate(new Date(`${today}T12:00:00`), 1) }
  if (view.startsWith('list:')) return { listId: view.slice(5) }
  return {}
}

/** Short relative label for a local date. */
export function dateLabel(date: string, today: string): string {
  if (date === today) return 'Today'
  if (date === localDate(new Date(`${today}T12:00:00`), 1)) return 'Tomorrow'
  if (date === localDate(new Date(`${today}T12:00:00`), -1)) return 'Yesterday'
  const [year, month, day] = date.split('-').map(Number)
  const value = new Date(year, month - 1, day)
  return value.toLocaleDateString(undefined, { month: 'short', day: 'numeric',
    ...(year !== Number(today.slice(0, 4)) ? { year: 'numeric' } : {}) })
}

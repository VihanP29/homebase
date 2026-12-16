import type { Task, TaskList } from '../lib/contracts'
import { localDate } from '../features/tasks/views'
import type { TaskListConfig, TaskScope } from './registry'

/**
 * Pure selections over the shared task query. Widgets never copy tasks; they
 * select from the one cached overview so completion updates every widget.
 */
const open = (task: Task) => task.status === 'open'
const byPriority = (a: Task, b: Task) => (a.priority ?? 9) - (b.priority ?? 9)
const firstDate = (task: Task) => [task.plannedDate, task.dueDate].filter((d): d is string => d !== null).sort()[0]
const byDate = (a: Task, b: Task) => (firstDate(a) ?? '9999').localeCompare(firstDate(b) ?? '9999')
const byDue = (a: Task, b: Task) => (a.dueDate ?? '9999').localeCompare(b.dueDate ?? '9999') || byPriority(a, b)
const openFirst = (a: Task, b: Task) => Number(!open(a)) - Number(!open(b))

export const addDays = (date: string, days: number) => localDate(new Date(`${date}T12:00:00`), days)

export function inScope(task: Task, scope: TaskScope, lists: ReadonlyMap<string, TaskList>): boolean {
  if (scope.kind === 'all') return true
  if (scope.kind === 'list') return task.listId === scope.id
  return lists.get(task.listId)?.areaId === scope.id
}

/** Tasks for a configurable task list widget, open before completed. */
export function taskListSelection(tasks: Task[], lists: ReadonlyMap<string, TaskList>, config: TaskListConfig, today: string): Task[] {
  const matches: Record<TaskListConfig['filter'], (task: Task) => boolean> = {
    today: task => task.plannedDate === today || (task.dueDate !== null && task.dueDate <= today),
    upcoming: task => (firstDate(task) ?? '') > today,
    priority: task => task.priority !== null,
    open: () => true,
    overdue: task => task.dueDate !== null && task.dueDate < today,
  }
  const order = config.filter === 'priority' ? (a: Task, b: Task) => byPriority(a, b) || byDate(a, b)
    : config.filter === 'overdue' ? byDue
      : config.filter === 'open' ? (a: Task, b: Task) => byDate(a, b) || byPriority(a, b)
        : (a: Task, b: Task) => byDate(a, b) || byPriority(a, b)
  return tasks
    .filter(task => inScope(task, config.scope, lists) && matches[config.filter](task) && (config.showCompleted || open(task)))
    .sort((a, b) => openFirst(a, b) || order(a, b))
}

export type TodayProgress = { done: number; total: number; tasks: Task[]; overdue: Task[] }

/**
 * Today's focus: tasks planned for or due today, open first. The ring counts
 * completed against all of them. Overdue deadlines are listed separately and
 * excluded from the ring so an old miss never lowers today's progress.
 */
export function todayProgress(tasks: Task[], today: string): TodayProgress {
  const todays = tasks.filter(task => task.plannedDate === today || task.dueDate === today)
    .sort((a, b) => openFirst(a, b) || byPriority(a, b))
  const overdue = tasks.filter(task => open(task) && task.dueDate !== null && task.dueDate < today
    && task.plannedDate !== today).sort(byDue)
  return { done: todays.filter(task => !open(task)).length, total: todays.length, tasks: todays, overdue }
}

export function prioritySelection(tasks: Task[]): Task[] {
  return tasks.filter(task => open(task) && task.priority !== null).sort((a, b) => byPriority(a, b) || byDue(a, b))
}

export type Deadlines = { overdue: Task[]; upcoming: Task[] }

/** Open tasks by actual deadline only. A planned date never makes a task appear here. */
export function deadlineSelection(tasks: Task[], today: string, days: number): Deadlines {
  const last = addDays(today, days)
  const due = tasks.filter(task => open(task) && task.dueDate !== null)
  return {
    overdue: due.filter(task => task.dueDate! < today).sort(byDue),
    upcoming: due.filter(task => task.dueDate! >= today && task.dueDate! <= last).sort(byDue),
  }
}

/** Distinct areas named by the task lists. */
export function areasOf(lists: TaskList[]): { id: string; name: string }[] {
  const seen = new Map<string, string>()
  for (const list of lists) if (!seen.has(list.areaId)) seen.set(list.areaId, list.areaName)
  return [...seen].map(([id, name]) => ({ id, name }))
}

import type { Task, TaskOverview } from '../../lib/contracts'
import { addDays } from '../../widgets/taskViews'
import type { Clock, TaskConfig } from './config'
import type { Countdown } from './contracts'

export function clockLabel(clock: Clock) {
  return clock.label.trim() || clock.zone.split('/').at(-1)?.replaceAll('_', ' ') || clock.zone
}

export function clockDisplay(clock: Clock, hour12: boolean, now: Date) {
  const options = { timeZone: clock.zone }
  return {
    time: new Intl.DateTimeFormat(undefined, { ...options, hour: 'numeric', minute: '2-digit', hour12 }).format(now),
    date: new Intl.DateTimeFormat(undefined, { ...options, weekday: 'short', month: 'short', day: 'numeric' }).format(now),
  }
}

export function visibleCountdowns(rows: Countdown[], birthdays: boolean, limit: number) {
  return rows.filter(row => row.archivedAt === null && !row.next.passed
    && (birthdays ? row.kind === 'birthday' && row.next.daysAway <= 60 : row.kind !== 'birthday')).slice(0, limit)
}

export const dueWindowLabels: Record<TaskConfig['window'], string> = {
  any: 'Any deadline', overdue: 'Overdue', today: 'Due today', week: 'Today through the next 7 days',
  month: 'Today through the next 30 days', unscheduled: 'No deadline',
}

export function customTaskSelection(overview: TaskOverview, config: TaskConfig, today: string) {
  const lists = new Map(overview.lists.map(list => [list.id, list]))
  const tag = overview.tags.find(tag => tag.id === config.tagId)
  const upper = addDays(today, config.window === 'week' ? 7 : 30)
  const matchesDeadline: Record<TaskConfig['window'], (date: Task['dueDate']) => boolean> = {
    any: () => true,
    overdue: date => date !== null && date < today,
    today: date => date === today,
    week: date => date !== null && date >= today && date <= upper,
    month: date => date !== null && date >= today && date <= upper,
    unscheduled: date => date === null,
  }
  return overview.tasks.filter(task => task.status === 'open'
    && (config.areaId === null || lists.get(task.listId)?.areaId === config.areaId)
    && (config.listId === null || task.listId === config.listId)
    && (config.tagId === null || (tag !== undefined && task.tags.includes(tag.name)))
    && (config.priority === 'any' || task.priority === (config.priority === 'none' ? null : config.priority))
    && matchesDeadline[config.window](task.dueDate))
    .sort((a, b) => (a.dueDate ?? '9999').localeCompare(b.dueDate ?? '9999') || (a.priority ?? 4) - (b.priority ?? 4))
}

export function moveOrder(ids: string[], at: number, offset: -1 | 1) {
  const next = ids.slice()
  const target = at + offset
  if (at < 0 || at >= ids.length || target < 0 || target >= ids.length) return next
  next[at] = ids[target]
  next[target] = ids[at]
  return next
}

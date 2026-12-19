// Owner: Agent R (M5). Pure goal and habit helpers: labels, cache merges,
// frequency text, check-off counts, heatmap layout and field messages.
// Wording rule: nothing here says missed, failed, broken or overdue.
import { errorMessage } from '../../components/ui'
import { addDays, parseDate, startOfWeek } from '../../lib/time'
import type { GoalsError } from './client'
import type {
  DayCell, DayStatus, Frequency, Goal, GoalCategory, GoalsOverview, GoalState, Habit, LinkType, ProgressMode,
} from './contracts'

export const categoryLabels: Record<GoalCategory, string> = {
  personal: 'Personal', career: 'Career', learning: 'Learning', financial: 'Financial', health: 'Health and fitness',
  project: 'Project outcome',
}
export const categoryGlyphs: Record<GoalCategory, string> = {
  personal: '☺', career: '◆', learning: '✎', financial: '◈', health: '♥', project: '▣',
}
export const stateLabels: Record<GoalState, string> = {
  active: 'Active', paused: 'Paused', achieved: 'Reached', dropped: 'Set aside',
}
export const progressModeLabels: Record<ProgressMode, string> = {
  none: 'No measure', manual: 'Manual percentage', target: 'Target value', linked: 'Linked tasks and milestones',
}
export const frequencyLabels: Record<Frequency, string> = {
  daily: 'Every day', weekly: 'Times per week', days: 'Chosen weekdays',
}
export const linkTypeLabels: Record<LinkType, string> = {
  project: 'Project', task: 'Task', milestone: 'Milestone', habit: 'Habit',
}
export const statusLabels: Record<DayStatus, string> = {
  done: 'Done', partial: 'Partly done', open: 'Not logged', rest: 'Rest day', paused: 'Paused',
  before: 'Before this habit started', future: 'Still ahead',
}
export const weekdayLetters = ['M', 'T', 'W', 'T', 'F', 'S', 'S'] as const
export const weekdayNames = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'] as const

const byOrder = <T extends { archivedAt: number | null; sortOrder: number; createdAt: number; id: string }>(a: T, b: T) =>
  Number(a.archivedAt !== null) - Number(b.archivedAt !== null) || a.sortOrder - b.sortOrder
  || a.createdAt - b.createdAt || a.id.localeCompare(b.id)

const goalRank = (goal: Goal) => (goal.state === 'achieved' ? 1 : goal.state === 'dropped' ? 2 : 0)

export function sortGoals(goals: Goal[]): Goal[] {
  return [...goals].sort((a, b) =>
    Number(a.archivedAt !== null) - Number(b.archivedAt !== null) || goalRank(a) - goalRank(b) || byOrder(a, b))
}

export function sortHabits(habits: Habit[]): Habit[] {
  return [...habits].sort((a, b) =>
    Number(a.archivedAt !== null) - Number(b.archivedAt !== null)
    || Number(a.state === 'paused') - Number(b.state === 'paused') || byOrder(a, b))
}

/** Replaces or adds a goal, keeping the newer revision. */
export function mergeGoal(current: GoalsOverview | undefined, goal: Goal): GoalsOverview | undefined {
  if (!current) return current
  const existing = current.goals.find(entry => entry.id === goal.id)
  if (existing && existing.revision > goal.revision) return current
  const goals = existing ? current.goals.map(entry => (entry.id === goal.id ? goal : entry)) : [...current.goals, goal]
  return { ...current, goals: sortGoals(goals) }
}

/** Replaces or adds a habit. Logs do not change the revision, so a same
 * revision always takes the incoming (fresher) derived fields. */
export function mergeHabit(current: GoalsOverview | undefined, habit: Habit): GoalsOverview | undefined {
  if (!current) return current
  const existing = current.habits.find(entry => entry.id === habit.id)
  if (existing && existing.revision > habit.revision) return current
  const habits = existing ? current.habits.map(entry => (entry.id === habit.id ? habit : entry)) : [...current.habits, habit]
  return { ...current, habits: sortHabits(habits) }
}

// ---- Weekdays ----

export const daysOf = (mask: number) => weekdayNames.map((_, index) => (mask & (1 << index)) !== 0)
export const maskOf = (days: boolean[]) => days.reduce((mask, on, index) => (on ? mask | (1 << index) : mask), 0)

export function frequencyText(habit: Pick<Habit, 'frequency' | 'targetCount' | 'weekdays'>): string {
  const times = (count: number) => (count === 1 ? 'once' : count === 2 ? 'twice' : `${count} times`)
  switch (habit.frequency) {
    case 'daily': return habit.targetCount === 1 ? 'Every day' : `${times(habit.targetCount)} a day`.replace(/^./, c => c.toUpperCase())
    case 'weekly': return `${times(habit.targetCount)} a week`.replace(/^./, c => c.toUpperCase())
    case 'days': {
      const days = daysOf(habit.weekdays)
      if (days.every(Boolean)) return habit.targetCount === 1 ? 'Every day' : `${times(habit.targetCount)} a day`
      const names = weekdayNames.filter((_, index) => days[index]).map(name => name.slice(0, 3)).join(', ')
      return habit.targetCount === 1 ? names : `${names} · ${times(habit.targetCount)} a day`
    }
  }
}

// ---- Check-off ----

/** Completions that make a day done (any log, for a weekly habit). */
export const dailyTarget = (habit: Pick<Habit, 'frequency' | 'targetCount'>) =>
  habit.frequency === 'weekly' ? 1 : habit.targetCount

/**
 * The next count when the user taps a day: one more until the day's target,
 * then back to nothing (unlog). Null means unlog.
 */
export function nextCount(habit: Pick<Habit, 'frequency' | 'targetCount'>, count: number): number | null {
  const target = dailyTarget(habit)
  return count >= target ? null : count + 1
}

export const canLog = (habit: Habit) => habit.state === 'active' && habit.archivedAt === null

/** Habits for today's check-off: active, and asked today or already logged. */
export function habitsForToday(habits: Habit[]): Habit[] {
  return sortHabits(habits).filter(habit => canLog(habit) && (habit.dueToday || habit.todayCount > 0
    || habit.week.some(cell => cell.date === habit.today && cell.status !== 'rest')))
}

export function streakText(habit: Habit): string | null {
  if (habit.streak === null) return null
  const unit = habit.frequency === 'weekly' ? 'week' : 'day'
  return `${habit.streak} ${unit}${habit.streak === 1 ? '' : 's'} in a row`
}

export function weekSummary(habit: Habit): string {
  if (habit.frequency === 'weekly') return `${habit.weekCount} of ${habit.targetCount} this week`
  const done = habit.week.filter(cell => cell.status === 'done').length
  return `${done} ${done === 1 ? 'day' : 'days'} done this week`
}

// ---- Goals ----

const month = new Intl.DateTimeFormat(undefined, { month: 'short', year: 'numeric' })
const day = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', year: 'numeric' })

export const formatMonth = (date: string) => month.format(parseDate(date))
export const formatLocalDay = (date: string) => day.format(parseDate(date))
export const formatInstant = (ms: number) => day.format(new Date(ms))

export function goalSubtitle(goal: Goal): string {
  const parts: string[] = [categoryLabels[goal.category]]
  if (goal.targetDate) parts.push(formatMonth(goal.targetDate))
  if (goal.state !== 'active') parts.push(stateLabels[goal.state])
  return parts.join(' · ')
}

export function progressText(goal: Goal): string {
  const { percent, done, total } = goal.progress
  switch (goal.progressMode) {
    case 'none': return 'No progress measure'
    case 'manual': return percent === null ? 'Not estimated yet' : `${percent}%`
    case 'target': return `${done ?? 0} of ${total ?? 0}${goal.unit ? ` ${goal.unit}` : ''}`
    case 'linked': return total ? `${done} of ${total} linked done` : 'Link tasks or milestones to measure progress'
  }
}

export const linkedCount = (goal: Goal, type: LinkType) => goal.links.filter(link => link.targetType === type).length

// ---- Heatmap ----

export type HeatCell = DayCell & { level: 0 | 1 | 2 | 3 | 4 }

/** 0 nothing, 1–4 share of the day's target (4 = reached). */
export function heatLevel(cell: DayCell, target: number): HeatCell['level'] {
  if (cell.count <= 0) return 0
  if (cell.count >= target) return 4
  return Math.max(1, Math.min(3, Math.ceil((cell.count / target) * 3))) as 1 | 2 | 3
}

/** Monday-first columns of seven days (one column per week). */
export function heatColumns(days: DayCell[], target: number): HeatCell[][] {
  const columns: HeatCell[][] = []
  for (const cell of days) {
    const weekday = (parseDate(cell.date).getDay() + 6) % 7
    if (columns.length === 0 || weekday === 0) columns.push([])
    columns[columns.length - 1].push({ ...cell, level: heatLevel(cell, target) })
  }
  return columns
}

/** History range for the heatmap: `weeks` whole weeks ending with this one. */
export function historyRange(today: string, weeks = 26): { from: string; to: string } {
  const monday = startOfWeek(today, 1)
  return { from: addDays(monday, -7 * (weeks - 1)), to: addDays(monday, 6) }
}

// ---- Messages ----

export function goalsMessage(error: GoalsError): string {
  if (error.code === 'conflict') return 'This changed elsewhere or is archived. The latest version is loading.'
  if (error.code === 'validation') {
    switch (error.field) {
      case 'title': return 'Goal titles need 1 to 200 characters.'
      case 'name': return 'Habit names need 1 to 200 characters.'
      case 'description': return 'That description is too long.'
      case 'targetDate': return 'Choose a valid target date, or leave it empty.'
      case 'manualProgress': return 'Progress goes from 0 to 100%.'
      case 'targetValue': return 'A target value needs a whole number of at least 1.'
      case 'currentValue': return 'The current value is a whole number of 0 or more.'
      case 'unit': return 'Units can be up to 40 characters.'
      case 'progressMode': return 'This goal’s progress follows its mode; switch to manual or target to set it.'
      case 'areaId': return 'That area is archived or no longer exists.'
      case 'targetId': return 'That item is archived or no longer exists, so it can’t be linked.'
      case 'targetCount': return 'Choose a target between 1 and 50.'
      case 'weekdays': return 'Choose at least one weekday.'
      case 'timezone': return 'That time zone isn’t recognized.'
      case 'reminderTime': return 'Enter a reminder time such as 08:30, or leave it empty.'
      case 'localDate': return 'Only today and earlier days can be logged.'
      case 'count': return 'A day’s count goes from 1 to 50.'
      case 'state': return 'This habit is paused. Resume it to log days.'
      case 'to': return 'Choose a shorter history range.'
    }
  }
  return errorMessage(error)
}

export const dayLabel = (cell: DayCell, target: number) =>
  `${formatLocalDay(cell.date)}: ${statusLabels[cell.status]}${cell.count > 0 && target > 1 ? ` (${cell.count} of ${target})` : ''}`

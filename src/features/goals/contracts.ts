// Owner: Agent R (M5). Wire contracts for goals and habits. Mirrors
// `src-tauri/src/goals`. No status here means "failed" or "missed": a
// scheduled day without a log is `open`, a paused day is `paused`.
import { isId, isInstant, isRevision, nullable, object } from '../../lib/contracts'
import { isLocalDate, isWallTime } from '../../lib/time'

export const goalCategories = ['personal', 'career', 'learning', 'financial', 'health', 'project'] as const
export type GoalCategory = typeof goalCategories[number]
export const goalStates = ['active', 'paused', 'achieved', 'dropped'] as const
export type GoalState = typeof goalStates[number]
export const progressModes = ['none', 'manual', 'target', 'linked'] as const
export type ProgressMode = typeof progressModes[number]
export const linkTypes = ['project', 'task', 'milestone', 'habit'] as const
export type LinkType = typeof linkTypes[number]
export const frequencies = ['daily', 'weekly', 'days'] as const
export type Frequency = typeof frequencies[number]
export type HabitState = 'active' | 'paused'
export const dayStatuses = ['done', 'partial', 'open', 'rest', 'paused', 'before', 'future'] as const
export type DayStatus = typeof dayStatuses[number]

export type GoalLink = { targetType: LinkType; id: string; title: string; done: boolean; archived: boolean }
export type Progress = { percent: number | null; done: number | null; total: number | null }
export type Goal = {
  id: string; title: string; description: string; category: GoalCategory; areaId: string | null
  targetDate: string | null; state: GoalState; progressMode: ProgressMode; manualProgress: number | null
  targetValue: number | null; currentValue: number | null; unit: string | null; achievedAt: number | null
  sortOrder: number; createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
  links: GoalLink[]; progress: Progress
}
export type Pause = { id: string; pausedAt: number; pausedOn: string; resumedAt: number | null; resumedOn: string | null }
export type DayCell = { date: string; count: number; status: DayStatus }
export type Habit = {
  id: string; name: string; description: string; areaId: string | null; frequency: Frequency
  targetCount: number; weekdays: number; timezone: string; state: HabitState; pausedAt: number | null
  showStreak: boolean; reminderTime: string | null; sortOrder: number; createdAt: number; updatedAt: number
  archivedAt: number | null; revision: number
  today: string; todayCount: number; dueToday: boolean; week: DayCell[]; weekCount: number
  /** Only when `showStreak` is on. */
  streak: number | null
  loggedDays: number; nextReminderOn: string | null; pauses: Pause[]; goalIds: string[]
}
export type GoalsOverview = { goals: Goal[]; habits: Habit[] }
export type WeekCell = { weekStart: string; count: number; asked: number; reached: number; pausedDays: number }
export type HabitHistory = {
  habitId: string; from: string; to: string; today: string; days: DayCell[]; weeks: WeekCell[]
  loggedDays: number; totalCount: number
}

export type GoalFields = {
  title: string; description: string; category: GoalCategory; areaId: string | null; targetDate: string | null
  progressMode: ProgressMode; manualProgress: number | null; targetValue: number | null
  currentValue: number | null; unit: string | null
}
export type NewGoal = GoalFields & { id: string }
export type GoalEdit = GoalFields & { id: string; expectedRevision: number }
export type GoalStateChange = { id: string; expectedRevision: number; state: GoalState }
export type GoalProgressChange = { id: string; expectedRevision: number; value: number }
export type ArchiveChange = { id: string; expectedRevision: number; archived: boolean }
export type GoalLinkChange = { goalId: string; targetType: LinkType; targetId: string; linked: boolean }
export type HabitFields = {
  name: string; description: string; areaId: string | null; frequency: Frequency; targetCount: number
  weekdays: number; timezone: string; showStreak: boolean; reminderTime: string | null
}
export type NewHabit = HabitFields & { id: string }
export type HabitEdit = HabitFields & { id: string; expectedRevision: number }
export type PauseChange = { id: string; expectedRevision: number; paused: boolean }
export type DayLog = { habitId: string; localDate: string; count: number }
export type DayUnlog = { habitId: string; localDate: string }
export type HistoryRequest = { habitId: string; from: string; to: string }

export type GoalCreateResult = { goal: Goal; created: boolean }
export type HabitResult = { habit: Habit; changed: boolean; remindersChanged: boolean }

/** Matches the Rust limits. */
export const goalLimits = {
  titleChars: 200, goalDescriptionChars: 5000, habitDescriptionChars: 2000, unitChars: 40,
  maxValue: 1_000_000_000, targetCount: 50, historyDays: 800,
} as const

const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'
const isIntIn = (min: number, max: number) => (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max
const isCount = isIntIn(0, Number.MAX_SAFE_INTEGER)
const oneOf = <T extends string>(values: readonly T[]) => (value: unknown): value is T =>
  values.some(entry => entry === value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)
const named = (value: unknown): value is string => isString(value) && value.trim().length > 0

export const isGoalCategory = oneOf(goalCategories)
export const isGoalState = oneOf(goalStates)
export const isProgressMode = oneOf(progressModes)
export const isLinkType = oneOf(linkTypes)
export const isFrequency = oneOf(frequencies)
const isHabitState = oneOf<HabitState>(['active', 'paused'])
export const isDayStatus = oneOf(dayStatuses)

export const isGoalLink = (value: unknown): value is GoalLink =>
  object(value) && keys(value, 5) && isLinkType(value.targetType) && isId(value.id) && isString(value.title)
  && isBool(value.done) && isBool(value.archived)

const isProgress = (value: unknown): value is Progress =>
  object(value) && keys(value, 3) && nullable(isIntIn(0, 100))(value.percent)
  && nullable(isCount)(value.done) && nullable(isCount)(value.total)

export function isGoal(value: unknown): value is Goal {
  if (!object(value) || !keys(value, 20)) return false
  return isId(value.id) && named(value.title) && isString(value.description) && isGoalCategory(value.category)
    && nullable(isId)(value.areaId) && nullable(isLocalDate)(value.targetDate) && isGoalState(value.state)
    && isProgressMode(value.progressMode) && nullable(isIntIn(0, 100))(value.manualProgress)
    && nullable(isIntIn(1, goalLimits.maxValue))(value.targetValue) && nullable(isCount)(value.currentValue)
    && nullable(isString)(value.unit) && nullable(isInstant)(value.achievedAt)
    && (value.state === 'achieved') === (value.achievedAt !== null)
    && Number.isInteger(value.sortOrder) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
    && arrayOf(isGoalLink)(value.links) && isProgress(value.progress)
}

const isPause = (value: unknown): value is Pause =>
  object(value) && keys(value, 5) && isId(value.id) && isInstant(value.pausedAt) && isLocalDate(value.pausedOn)
  && nullable(isInstant)(value.resumedAt) && nullable(isLocalDate)(value.resumedOn)
  && (value.resumedAt === null) === (value.resumedOn === null)

export const isDayCell = (value: unknown): value is DayCell =>
  object(value) && keys(value, 3) && isLocalDate(value.date) && isCount(value.count) && isDayStatus(value.status)

export function isHabit(value: unknown): value is Habit {
  if (!object(value) || !keys(value, 27)) return false
  return isId(value.id) && named(value.name) && isString(value.description) && nullable(isId)(value.areaId)
    && isFrequency(value.frequency) && isIntIn(1, goalLimits.targetCount)(value.targetCount)
    && isIntIn(1, 127)(value.weekdays) && named(value.timezone) && isHabitState(value.state)
    && nullable(isInstant)(value.pausedAt) && (value.state === 'paused') === (value.pausedAt !== null)
    && isBool(value.showStreak) && nullable(isWallTime)(value.reminderTime)
    && Number.isInteger(value.sortOrder) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
    && isLocalDate(value.today) && isCount(value.todayCount) && isBool(value.dueToday)
    && arrayOf(isDayCell)(value.week) && (value.week as unknown[]).length === 7 && isCount(value.weekCount)
    // A streak is only ever sent when the habit opted in.
    && nullable(isCount)(value.streak) && (value.streak === null || value.showStreak === true)
    && isCount(value.loggedDays) && nullable(isLocalDate)(value.nextReminderOn)
    && arrayOf(isPause)(value.pauses) && arrayOf(isId)(value.goalIds)
}

export const isGoalsOverview = (value: unknown): value is GoalsOverview =>
  object(value) && keys(value, 2) && arrayOf(isGoal)(value.goals) && arrayOf(isHabit)(value.habits)

const isWeekCell = (value: unknown): value is WeekCell =>
  object(value) && keys(value, 5) && isLocalDate(value.weekStart) && isCount(value.count) && isCount(value.asked)
  && isCount(value.reached) && isCount(value.pausedDays)

export const isHabitHistory = (value: unknown): value is HabitHistory =>
  object(value) && keys(value, 8) && isId(value.habitId) && isLocalDate(value.from) && isLocalDate(value.to)
  && isLocalDate(value.today) && arrayOf(isDayCell)(value.days) && arrayOf(isWeekCell)(value.weeks)
  && isCount(value.loggedDays) && isCount(value.totalCount)

export const isGoalCreateResult = (value: unknown): value is GoalCreateResult =>
  object(value) && keys(value, 2) && isGoal(value.goal) && isBool(value.created)

export const isHabitResult = (value: unknown): value is HabitResult =>
  object(value) && keys(value, 3) && isHabit(value.habit) && isBool(value.changed) && isBool(value.remindersChanged)

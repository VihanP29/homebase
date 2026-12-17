/** Planner contract (owner: Agent F, mirrors `src-tauri/src/planner/`). */
import { isAreaColor, isId, isInstant, isRevision, nullable, object, type AreaColor } from '../../lib/contracts'
import { isLocalDate } from '../../lib/time'

export type DayQuery = { date: string; timeZone: string }

export type DailyPlan = {
  date: string
  /** Wall-clock minutes of the date: 0 is midnight, 1440 the next midnight. */
  availableStartMinute: number
  availableEndMinute: number
  notes: string
  priorities: string[]
  /** 0 when the date has no saved plan. */
  revision: number
}
export type PlanUpdate = Omit<DailyPlan, 'revision'> & { expectedRevision: number }

export const trayReasons = ['planned', 'carried', 'overdue', 'due_soon'] as const
export type TrayReason = typeof trayReasons[number]
export type TrayTask = {
  id: string; title: string; listId: string; areaId: string; priority: 1 | 2 | 3 | null
  dueDate: string | null; plannedDate: string | null; estimateMinutes: number | null; revision: number; reason: TrayReason
}
export type AreaGroup = { areaId: string; name: string; color: AreaColor | null; tasks: TrayTask[] }
export type Totals = {
  dayMinutes: number; availableMinutes: number; plannedMinutes: number; unscheduledMinutes: number
  unestimatedTasks: number; committedMinutes: number; freeMinutes: number; overloaded: boolean; actualMinutes: number
}
export type Suggestion = { taskId: string; blockId: string | null; title: string; minutes: number; dueDate: string | null }
export type AreaTime = { areaId: string | null; name: string; color: AreaColor | null; plannedMinutes: number; actualMinutes: number }

export const focusModes = ['deep_work', 'pomodoro', 'short_break', 'long_break'] as const
export type FocusMode = typeof focusModes[number]
export const focusStates = ['running', 'paused', 'completed', 'skipped'] as const
export type FocusState = typeof focusStates[number]
export type FocusSession = {
  id: string; taskId: string | null; blockId: string | null; title: string; mode: FocusMode; plannedMinutes: number
  state: FocusState; startedAt: number; pausedAt: number | null; pausedMs: number; endedAt: number | null
  localDate: string; timeZone: string; note: string; revision: number; actualMinutes: number
}
export type FocusStart = {
  id: string; taskId?: string; blockId?: string; title?: string; mode: FocusMode; plannedMinutes: number; timeZone: string
}
export type FocusAction = 'pause' | 'resume' | 'finish' | 'stop' | 'skip'
export type FocusChange = { id: string; operationId: string; action: FocusAction; note?: string }
export type FocusResult = { session: FocusSession; changed: boolean }

export type ReviewCandidate = {
  taskId: string; title: string; areaId: string; plannedDate: string; dueDate: string | null; revision: number; plannedMinutes: number
}
export type CompletedTask = { id: string; title: string; areaId: string; completedAt: number }
export const reviewOutcomes = ['done', 'rolled', 'unplanned', 'kept'] as const
export type ReviewOutcome = typeof reviewOutcomes[number]
export type ReviewItem = {
  taskId: string | null; taskTitle: string; outcome: ReviewOutcome; rolledTo: string | null; previousPlannedDate: string | null
}
export type DailyReview = {
  id: string; date: string; timeZone: string; reflection: string; plannedMinutes: number; actualMinutes: number
  createdAt: number; items: ReviewItem[]
}
export type ReviewChoice = 'roll' | 'keep' | 'unplan'
export type ReviewDecision = { taskId: string; expectedRevision: number; choice: ReviewChoice; rollTo?: string }
export type ReviewSubmit = { id: string; date: string; timeZone: string; reflection: string; decisions: ReviewDecision[] }
export type ReviewResult = { review: DailyReview; changed: boolean; tasksChanged: boolean }

export type DayOverview = {
  date: string; timeZone: string; plan: DailyPlan; tray: AreaGroup[]; totals: Totals; suggestions: Suggestion[]
  breakdown: AreaTime[]
  focus: { active: FocusSession | null; sessions: FocusSession[] }
  review: { unfinished: ReviewCandidate[]; completed: CompletedTask[]; reviews: DailyReview[] }
}

// ---- Validators ----

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const int = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const nonNegative = (value: unknown): value is number => int(value) && value >= 0
const text = (value: unknown): value is string => typeof value === 'string'
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)
const isPriority = (value: unknown) => value === null || value === 1 || value === 2 || value === 3
const isColor = nullable(isAreaColor)
const isMinute = (value: unknown): value is number => int(value) && value >= 0 && value <= 1440

export function isDailyPlan(value: unknown): value is DailyPlan {
  return object(value) && isLocalDate(value.date) && isMinute(value.availableStartMinute) && isMinute(value.availableEndMinute)
    && (value.availableEndMinute as number) > (value.availableStartMinute as number)
    && text(value.notes) && arrayOf(isId)(value.priorities) && isRevision(value.revision)
}

function isTrayTask(value: unknown): value is TrayTask {
  return object(value) && isId(value.id) && text(value.title) && isId(value.listId) && isId(value.areaId)
    && isPriority(value.priority) && nullable(isLocalDate)(value.dueDate) && nullable(isLocalDate)(value.plannedDate)
    && nullable(nonNegative)(value.estimateMinutes) && isRevision(value.revision) && oneOf(trayReasons)(value.reason)
}

const isGroup = (value: unknown): value is AreaGroup =>
  object(value) && isId(value.areaId) && text(value.name) && isColor(value.color) && arrayOf(isTrayTask)(value.tasks)

const isTotals = (value: unknown): value is Totals =>
  object(value) && nonNegative(value.dayMinutes) && nonNegative(value.availableMinutes) && nonNegative(value.plannedMinutes)
    && nonNegative(value.unscheduledMinutes) && nonNegative(value.unestimatedTasks) && nonNegative(value.committedMinutes)
    && int(value.freeMinutes) && typeof value.overloaded === 'boolean' && nonNegative(value.actualMinutes)

const isSuggestion = (value: unknown): value is Suggestion =>
  object(value) && isId(value.taskId) && nullable(isId)(value.blockId) && text(value.title) && nonNegative(value.minutes)
    && nullable(isLocalDate)(value.dueDate)

const isAreaTime = (value: unknown): value is AreaTime =>
  object(value) && nullable(isId)(value.areaId) && text(value.name) && isColor(value.color)
    && nonNegative(value.plannedMinutes) && nonNegative(value.actualMinutes)

export function isFocusSession(value: unknown): value is FocusSession {
  return object(value) && isId(value.id) && nullable(isId)(value.taskId) && nullable(isId)(value.blockId) && text(value.title)
    && oneOf(focusModes)(value.mode) && int(value.plannedMinutes) && (value.plannedMinutes as number) >= 1
    && oneOf(focusStates)(value.state) && isInstant(value.startedAt) && nullable(isInstant)(value.pausedAt)
    && nonNegative(value.pausedMs) && nullable(isInstant)(value.endedAt) && isLocalDate(value.localDate)
    && text(value.timeZone) && text(value.note) && isRevision(value.revision) && nonNegative(value.actualMinutes)
    && ((value.state === 'paused') === (value.pausedAt !== null))
    && ((value.state === 'completed' || value.state === 'skipped') === (value.endedAt !== null))
}

export const isFocusResult = (value: unknown): value is FocusResult =>
  object(value) && isFocusSession(value.session) && typeof value.changed === 'boolean'

const isCandidate = (value: unknown): value is ReviewCandidate =>
  object(value) && isId(value.taskId) && text(value.title) && isId(value.areaId) && isLocalDate(value.plannedDate)
    && nullable(isLocalDate)(value.dueDate) && isRevision(value.revision) && nonNegative(value.plannedMinutes)

const isCompleted = (value: unknown): value is CompletedTask =>
  object(value) && isId(value.id) && text(value.title) && isId(value.areaId) && isInstant(value.completedAt)

const isReviewItem = (value: unknown): value is ReviewItem =>
  object(value) && nullable(isId)(value.taskId) && text(value.taskTitle) && oneOf(reviewOutcomes)(value.outcome)
    && nullable(isLocalDate)(value.rolledTo) && nullable(isLocalDate)(value.previousPlannedDate)
    && ((value.outcome === 'rolled') === (value.rolledTo !== null))

export const isDailyReview = (value: unknown): value is DailyReview =>
  object(value) && isId(value.id) && isLocalDate(value.date) && text(value.timeZone) && text(value.reflection)
    && nonNegative(value.plannedMinutes) && nonNegative(value.actualMinutes) && isInstant(value.createdAt)
    && arrayOf(isReviewItem)(value.items)

export const isReviewResult = (value: unknown): value is ReviewResult =>
  object(value) && isDailyReview(value.review) && typeof value.changed === 'boolean' && typeof value.tasksChanged === 'boolean'

export function isDayOverview(value: unknown): value is DayOverview {
  if (!object(value) || !object(value.focus) || !object(value.review)) return false
  const { focus, review } = value
  return isLocalDate(value.date) && text(value.timeZone) && isDailyPlan(value.plan) && arrayOf(isGroup)(value.tray)
    && isTotals(value.totals) && arrayOf(isSuggestion)(value.suggestions) && arrayOf(isAreaTime)(value.breakdown)
    && nullable(isFocusSession)(focus.active) && arrayOf(isFocusSession)(focus.sessions)
    && arrayOf(isCandidate)(review.unfinished) && arrayOf(isCompleted)(review.completed) && arrayOf(isDailyReview)(review.reviews)
}

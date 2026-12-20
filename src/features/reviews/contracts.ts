// Owner: Agent Q (M5). Wire contracts for the Weekly Reset. Mirrors
// `src-tauri/src/reviews`. A completed review's `week` is its frozen snapshot;
// a draft's is computed live. The reflection only ever arrives on `Review`
// (the Weekly Reset page) — never in summaries, objectives or daily extras.
import { isId, isInstant, isLocalDate, isRevision, nullable, object } from '../../lib/contracts'

export const sections = ['responsibilities', 'projects', 'learning', 'personal', 'inbox', 'finances'] as const
export type Section = typeof sections[number]
export const targetTypes = ['task', 'project', 'learning_topic', 'goal'] as const
export type TargetType = typeof targetTypes[number]
export type ReviewState = 'draft' | 'completed'

export type Listed<T> = { total: number; items: T[] }
export type Stats = {
  tasksCompleted: number; projectsWorkedOn: number; milestonesReached: number
  learningSessions: number; learningMinutes: number; journalEntries: number
}
export type TaskLine = {
  id: string; title: string; dueDate: string | null; plannedDate: string | null; completedAt: number | null
  projectName: string | null; areaName: string; revision: number
}
export type AreaAttention = { areaId: string; name: string; overdue: number; unfinished: number }
export type Responsibilities = {
  completed: Listed<TaskLine>; unfinished: Listed<TaskLine>; overdue: Listed<TaskLine>; upcoming: Listed<TaskLine>
  areasNeedingAttention: AreaAttention[]
}
export type MilestoneLine = { id: string; title: string; projectId: string; projectName: string; completedAt: number }
export type ProjectLine = { id: string; name: string; status: string; tasksCompleted: number; lastWorkedAt: number | null }
export type NextAction = {
  projectId: string; projectName: string; taskId: string; title: string; plannedDate: string | null; revision: number
}
export type ProjectsSection = {
  milestonesReached: MilestoneLine[]; workedOn: ProjectLine[]; inactive: ProjectLine[]; nextActions: NextAction[]
}
export type SessionLine = { id: string; topicId: string; topicTitle: string; startedAt: number; minutes: number }
export type TopicLine = { id: string; title: string; state: string }
export type ResourceLine = { id: string; title: string }
export type LearningSection = {
  sessions: Listed<SessionLine>; topicsExplored: TopicLine[]; resourcesConsumed: Listed<ResourceLine>
  topicsToContinue: TopicLine[]
}
export type ExploreLine = { id: string; title: string; category: string; revision: number }
export type ReminderLine = { id: string; title: string; dueAt: number }
export type EventLine = { eventId: string; title: string; startDate: string; startTime: string | null; allDay: boolean }
export type PersonalSection = {
  savedExplore: Listed<ExploreLine>; reminders: Listed<ReminderLine>; upcomingEvents: Listed<EventLine>
  shopping: Listed<ShoppingLine> | null
}
export type CaptureLine = { id: string; title: string; private: boolean; capturedAt: number; forgotten: boolean; revision: number }
export type CandidateLine = { entityType: string; entityId: string; title: string; why: string; revision: number }
export type InboxSection = { open: Listed<CaptureLine>; rediscover: CandidateLine[] }
type ShoppingLine = { id: string; name: string; quantity: number; unit: string }
type SpendingLine = { currency: string; amountMinor: string }
type BudgetLine = { month: string; category: string | null; currency: string; amountMinor: number; remainingMinor: string }
type BillLine = { id: string; name: string; due: string; currency: string; amountMinor: number }
export type FinancesSection = {
  available: boolean; spending: SpendingLine[]; budgets: BudgetLine[]; bills: Listed<BillLine> | null
}
export type SuggestedHighlight = { key: string; text: string }
export type WeekData = {
  weekStart: string; weekEnd: string; referenceDate: string; stats: Stats
  responsibilities: Responsibilities | null; projects: ProjectsSection | null; learning: LearningSection | null
  personal: PersonalSection | null; inbox: InboxSection | null; finances: FinancesSection | null
  suggestedHighlights: SuggestedHighlight[]
}

export type Priority = {
  id: string; targetType: TargetType; targetId: string | null; title: string; rank: number; note: string
  doneAt: number | null; targetDone: boolean; targetMissing: boolean; revision: number
}
export type Highlight = { id: string; position: number; text: string; sourceKey: string | null }
export type Review = {
  id: string; weekStart: string; weekEnd: string; timeZone: string; state: ReviewState
  skippedSections: Section[]; reflection: string; journalEntryId: string | null; journalEntryRevision: number | null
  reflectionIncluded: boolean; priorities: Priority[]; highlights: Highlight[]
  startedAt: number; completedAt: number | null; updatedAt: number; revision: number
}
export type SnapshotPriority = { targetType: TargetType; targetId: string | null; title: string; rank: number; note: string }
export type Snapshot = {
  version: number; weekStart: string; weekEnd: string; timeZone: string; completedAt: number
  skippedSections: Section[]; week: WeekData; priorities: SnapshotPriority[]; highlights: string[]
  /** Only when the user chose to include the reflection. */
  reflection?: string
}
export type Candidate = { targetType: TargetType; id: string; title: string; detail: string | null }
export type ReviewView = { review: Review; week: WeekData; snapshot: Snapshot | null; candidates: Candidate[] }
export type ReviewSummary = {
  id: string; weekStart: string; weekEnd: string; state: ReviewState; completedAt: number | null
  stats: Stats | null; priorityCount: number; skippedSections: Section[]; revision: number
}
export type ReviewSettings = { defaultSkippedSections: Section[]; revision: number }
export type Overview = {
  thisWeekStart: string; current: ReviewSummary | null; history: ReviewSummary[]; settings: ReviewSettings
}
export type Objectives = {
  thisWeekStart: string; reviewId: string | null; reviewWeekStart: string | null; priorities: Priority[]
  thisWeekState: ReviewState | null; thisWeekReviewId: string | null
}
export type StatKey = keyof Stats
export type StatDelta = { key: StatKey; earlier: number; later: number; change: number }
export type Comparison = {
  earlier: ReviewSummary; later: ReviewSummary; earlierSnapshot: Snapshot; laterSnapshot: Snapshot
  deltas: StatDelta[]; repeatedPriorities: string[]
}
export type StartResult = { review: Review; created: boolean }
export type FocusSummary = { sessions: number; plannedMinutes: number; actualMinutes: number; inProgress: boolean }
export type DailyExtras = { date: string; completed: TaskLine[]; focus: FocusSummary; journalEntries: number }

// ---- Requests ----
export type StartReview = { id: string; timeZone: string; weekStart?: string }
export type PriorityInput = { id: string; targetType: TargetType; targetId: string | null; note?: string }
export type HighlightInput = { id: string; text: string; sourceKey?: string | null }
export type ReviewEdit = {
  id: string; expectedRevision: number; skippedSections?: Section[]; reflection?: string
  priorities?: PriorityInput[]; highlights?: HighlightInput[]
}
export type CompleteReview = { id: string; expectedRevision: number; includeReflection: boolean }
export type JournalSave = { id: string; expectedRevision: number; entryId: string; expectedEntryRevision?: number | null }
export type PriorityDone = { id: string; expectedRevision: number; done: boolean }
export type RescheduleTask = { reviewId: string; taskId: string; expectedRevision: number; plannedDate: string | null }
export type ArchiveTarget = { reviewId: string; id: string; expectedRevision: number }
export type SettingsUpdate = { expectedRevision: number; defaultSkippedSections: Section[] }

/** Matches the Rust limits. */
export const reviewLimits = {
  priorities: 10, highlights: 10, reflectionChars: 20_000, noteChars: 500, highlightChars: 200,
} as const

// ---- Guards ----
const keys = (value: Record<string, unknown>, count: number) => Object.keys(value).length === count
const isString = (value: unknown): value is string => typeof value === 'string'
const isText = (value: unknown): value is string => typeof value === 'string' && value.trim().length > 0
const isBool = (value: unknown): value is boolean => typeof value === 'boolean'
const isCount = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const isSigned = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const oneOf = <T extends string>(values: readonly T[]) => (value: unknown): value is T =>
  values.some(entry => entry === value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)
const shape = <T>(count: number, check: (value: Record<string, unknown>) => boolean) =>
  (value: unknown): value is T => object(value) && keys(value, count) && check(value)
const listed = <T>(check: (value: unknown) => value is T) => shape<Listed<T>>(2, value =>
  isCount(value.total) && arrayOf(check)(value.items) && (value.items as T[]).length <= (value.total as number))

export const isSection = oneOf(sections)
export const isTargetType = oneOf(targetTypes)
const isState = oneOf<ReviewState>(['draft', 'completed'])
const isSections = arrayOf(isSection)

export const isStats = shape<Stats>(6, value => isCount(value.tasksCompleted) && isCount(value.projectsWorkedOn)
  && isCount(value.milestonesReached) && isCount(value.learningSessions) && isCount(value.learningMinutes)
  && isCount(value.journalEntries))
const isTaskLine = shape<TaskLine>(8, value => isId(value.id) && isText(value.title)
  && nullable(isLocalDate)(value.dueDate) && nullable(isLocalDate)(value.plannedDate)
  && nullable(isInstant)(value.completedAt) && nullable(isString)(value.projectName) && isString(value.areaName)
  && isRevision(value.revision))
const isArea = shape<AreaAttention>(4, value => isId(value.areaId) && isString(value.name)
  && isCount(value.overdue) && isCount(value.unfinished))
const isResponsibilities = shape<Responsibilities>(5, value => listed(isTaskLine)(value.completed)
  && listed(isTaskLine)(value.unfinished) && listed(isTaskLine)(value.overdue) && listed(isTaskLine)(value.upcoming)
  && arrayOf(isArea)(value.areasNeedingAttention))
const isMilestone = shape<MilestoneLine>(5, value => isId(value.id) && isText(value.title) && isId(value.projectId)
  && isString(value.projectName) && isInstant(value.completedAt))
const isProjectLine = shape<ProjectLine>(5, value => isId(value.id) && isText(value.name) && isString(value.status)
  && isCount(value.tasksCompleted) && nullable(isInstant)(value.lastWorkedAt))
const isNextAction = shape<NextAction>(6, value => isId(value.projectId) && isString(value.projectName)
  && isId(value.taskId) && isText(value.title) && nullable(isLocalDate)(value.plannedDate) && isRevision(value.revision))
const isProjects = shape<ProjectsSection>(4, value => arrayOf(isMilestone)(value.milestonesReached)
  && arrayOf(isProjectLine)(value.workedOn) && arrayOf(isProjectLine)(value.inactive)
  && arrayOf(isNextAction)(value.nextActions))
const isSession = shape<SessionLine>(5, value => isId(value.id) && isId(value.topicId) && isString(value.topicTitle)
  && isInstant(value.startedAt) && isCount(value.minutes))
const isTopic = shape<TopicLine>(3, value => isId(value.id) && isText(value.title) && isString(value.state))
const isResource = shape<ResourceLine>(2, value => isId(value.id) && isText(value.title))
const isLearning = shape<LearningSection>(4, value => listed(isSession)(value.sessions)
  && arrayOf(isTopic)(value.topicsExplored) && listed(isResource)(value.resourcesConsumed)
  && arrayOf(isTopic)(value.topicsToContinue))
const isExploreLine = shape<ExploreLine>(4, value => isId(value.id) && isText(value.title)
  && isString(value.category) && isRevision(value.revision))
const isReminder = shape<ReminderLine>(3, value => isId(value.id) && isText(value.title) && isInstant(value.dueAt))
const isEvent = shape<EventLine>(5, value => isId(value.eventId) && isString(value.title)
  && isLocalDate(value.startDate) && nullable(isString)(value.startTime) && isBool(value.allDay))
const isShopping = shape<ShoppingLine>(4, v => isId(v.id) && isText(v.name) && isCount(v.quantity) && isString(v.unit))
const isPersonal = shape<PersonalSection>(4, value => listed(isExploreLine)(value.savedExplore)
  && listed(isReminder)(value.reminders) && listed(isEvent)(value.upcomingEvents) && nullable(listed(isShopping))(value.shopping))
const isCapture = shape<CaptureLine>(6, value => isId(value.id) && isText(value.title) && isBool(value.private)
  && isInstant(value.capturedAt) && isBool(value.forgotten) && isRevision(value.revision)
  // A private capture never carries its text.
  && (!value.private || value.title === 'Private capture'))
const isCandidateLine = shape<CandidateLine>(5, value => isString(value.entityType) && isId(value.entityId)
  && isString(value.title) && isString(value.why) && isRevision(value.revision))
const isInbox = shape<InboxSection>(2, value => listed(isCapture)(value.open)
  && arrayOf(isCandidateLine)(value.rediscover))
const currency = (v: unknown) => isString(v) && /^[A-Z]{3}$/.test(v)
const minor = (v: unknown) => isString(v) && /^-?[0-9]+$/.test(v)
const isSpending = shape<SpendingLine>(2, v => currency(v.currency) && minor(v.amountMinor))
const isBudget = shape<BudgetLine>(5, v => isText(v.month) && nullable(isText)(v.category)
  && currency(v.currency) && isCount(v.amountMinor) && minor(v.remainingMinor))
const isBill = shape<BillLine>(5, v => isId(v.id) && isText(v.name) && isLocalDate(v.due)
  && currency(v.currency) && isCount(v.amountMinor))
const isFinances = shape<FinancesSection>(4, v => isBool(v.available) && arrayOf(isSpending)(v.spending)
  && arrayOf(isBudget)(v.budgets) && nullable(listed(isBill))(v.bills))
const isSuggested = shape<SuggestedHighlight>(2, value => isText(value.key) && isText(value.text))

export const isWeekData = shape<WeekData>(11, value => isLocalDate(value.weekStart) && isLocalDate(value.weekEnd)
  && isLocalDate(value.referenceDate) && isStats(value.stats)
  && nullable(isResponsibilities)(value.responsibilities) && nullable(isProjects)(value.projects)
  && nullable(isLearning)(value.learning) && nullable(isPersonal)(value.personal) && nullable(isInbox)(value.inbox)
  && nullable(isFinances)(value.finances) && arrayOf(isSuggested)(value.suggestedHighlights))

export const isPriority = shape<Priority>(10, value => isId(value.id) && isTargetType(value.targetType)
  && nullable(isId)(value.targetId) && isText(value.title) && isCount(value.rank) && isString(value.note)
  && nullable(isInstant)(value.doneAt) && isBool(value.targetDone) && isBool(value.targetMissing)
  && isRevision(value.revision))
const isHighlight = shape<Highlight>(4, value => isId(value.id) && isCount(value.position) && isText(value.text)
  && nullable(isString)(value.sourceKey))

export const isReview = shape<Review>(16, value => isId(value.id) && isLocalDate(value.weekStart)
  && isLocalDate(value.weekEnd) && isText(value.timeZone) && isState(value.state) && isSections(value.skippedSections)
  && isString(value.reflection) && nullable(isId)(value.journalEntryId) && nullable(isRevision)(value.journalEntryRevision)
  && isBool(value.reflectionIncluded) && arrayOf(isPriority)(value.priorities) && arrayOf(isHighlight)(value.highlights)
  && isInstant(value.startedAt) && nullable(isInstant)(value.completedAt) && isInstant(value.updatedAt)
  && isRevision(value.revision) && (value.state === 'completed') === (value.completedAt !== null))

const isSnapshotPriority = shape<SnapshotPriority>(5, value => isTargetType(value.targetType)
  && nullable(isId)(value.targetId) && isText(value.title) && isCount(value.rank) && isString(value.note))

export function isSnapshot(value: unknown): value is Snapshot {
  if (!object(value)) return false
  const count = Object.keys(value).length
  return (count === 9 || (count === 10 && isString(value.reflection)))
    && isCount(value.version) && isLocalDate(value.weekStart) && isLocalDate(value.weekEnd) && isText(value.timeZone)
    && isInstant(value.completedAt) && isSections(value.skippedSections) && isWeekData(value.week)
    && arrayOf(isSnapshotPriority)(value.priorities) && arrayOf(isString)(value.highlights)
}

const isCandidate = shape<Candidate>(4, value => isTargetType(value.targetType) && isId(value.id)
  && isText(value.title) && nullable(isString)(value.detail))

export const isReviewView = shape<ReviewView>(4, value => isReview(value.review) && isWeekData(value.week)
  && nullable(isSnapshot)(value.snapshot) && arrayOf(isCandidate)(value.candidates)
  // Completed reviews show their snapshot; drafts have none.
  && ((value.review as Review).state === 'completed') === (value.snapshot !== null))

export const isReviewSummary = shape<ReviewSummary>(9, value => isId(value.id) && isLocalDate(value.weekStart)
  && isLocalDate(value.weekEnd) && isState(value.state) && nullable(isInstant)(value.completedAt)
  && nullable(isStats)(value.stats) && isCount(value.priorityCount) && isSections(value.skippedSections)
  && isRevision(value.revision))
export const isReviewSettings = shape<ReviewSettings>(2, value => isSections(value.defaultSkippedSections)
  && isRevision(value.revision))
export const isOverview = shape<Overview>(4, value => isLocalDate(value.thisWeekStart)
  && nullable(isReviewSummary)(value.current) && arrayOf(isReviewSummary)(value.history)
  && isReviewSettings(value.settings))
export const isObjectives = shape<Objectives>(6, value => isLocalDate(value.thisWeekStart)
  && nullable(isId)(value.reviewId) && nullable(isLocalDate)(value.reviewWeekStart)
  && arrayOf(isPriority)(value.priorities) && nullable(isState)(value.thisWeekState)
  && nullable(isId)(value.thisWeekReviewId))
const statKeys: readonly StatKey[] = [
  'tasksCompleted', 'projectsWorkedOn', 'milestonesReached', 'learningSessions', 'learningMinutes', 'journalEntries',
]
const isDelta = shape<StatDelta>(4, value => oneOf(statKeys)(value.key) && isCount(value.earlier)
  && isCount(value.later) && isSigned(value.change))
export const isComparison = shape<Comparison>(6, value => isReviewSummary(value.earlier)
  && isReviewSummary(value.later) && isSnapshot(value.earlierSnapshot) && isSnapshot(value.laterSnapshot)
  && arrayOf(isDelta)(value.deltas) && arrayOf(isString)(value.repeatedPriorities))
export const isStartResult = shape<StartResult>(2, value => isReview(value.review) && isBool(value.created))
const isFocus = shape<FocusSummary>(4, value => isCount(value.sessions) && isCount(value.plannedMinutes)
  && isCount(value.actualMinutes) && isBool(value.inProgress))
export const isDailyExtras = shape<DailyExtras>(4, value => isLocalDate(value.date)
  && arrayOf(isTaskLine)(value.completed) && isFocus(value.focus) && isCount(value.journalEntries))
export const isChanged = (value: unknown): value is boolean => typeof value === 'boolean'

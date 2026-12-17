/** Projects contract (owner: Agent H, M3; mirrors `src-tauri/src/projects/`). */
import { isId, isInstant, isLocalDate, isRevision, nullable, object } from '../../lib/contracts'

export const projectStatuses = ['active', 'planned', 'on_hold', 'someday', 'completed'] as const
export type ProjectStatus = typeof projectStatuses[number]
export const progressModes = ['tasks', 'milestones', 'manual'] as const
export type ProgressMode = typeof progressModes[number]
export type MilestoneStatus = 'open' | 'done'
export const objectiveKinds = ['objective', 'criterion'] as const
export type ObjectiveKind = typeof objectiveKinds[number]
export const phaseStatuses = ['planned', 'active', 'done'] as const
export type PhaseStatus = typeof phaseStatuses[number]
export const decisionStatuses = ['proposed', 'accepted', 'superseded'] as const
export type DecisionStatus = typeof decisionStatuses[number]

export type Progress = { mode: ProgressMode; done: number; total: number; percent: number }
export type MilestoneRef = { id: string; title: string; dueDate: string | null }
export type NextAction = { taskId: string; title: string; priority: 1 | 2 | 3 | null; dueDate: string | null; pinned: boolean }

export type Project = {
  id: string; name: string; description: string; status: ProjectStatus; areaId: string | null; boardId: string
  coverAttachmentId: string | null; progressMode: ProgressMode; manualProgress: number | null; pinnedTaskId: string | null
  sortOrder: number; createdAt: number; updatedAt: number; archivedAt: number | null; revision: number
}
export type ProjectSummary = Project & {
  progress: Progress; currentMilestone: MilestoneRef | null; nextAction: NextAction | null
  openTasks: number; completedTasks: number; openMilestones: number; completedMilestones: number
  resourceCount: number; lastWorkedAt: number | null
}
export type ProjectsOverview = { projects: ProjectSummary[] }

export type Milestone = {
  id: string; projectId: string; title: string; notes: string; dueDate: string | null; status: MilestoneStatus
  completedAt: number | null; sortOrder: number; createdAt: number; updatedAt: number; archivedAt: number | null
  revision: number; openTasks: number; completedTasks: number
}
export type TaskRef = { id: string; title: string }
export type ProjectTask = {
  id: string; projectId: string; milestoneId: string | null; listId: string; parentTaskId: string | null; title: string
  completed: boolean; priority: 1 | 2 | 3 | null; dueDate: string | null; plannedDate: string | null; someday: boolean
  completedAt: number | null; updatedAt: number; revision: number; blockedBy: TaskRef[]
}
export type Objective = {
  id: string; projectId: string; kind: ObjectiveKind; text: string; metAt: number | null; sortOrder: number
  createdAt: number; updatedAt: number; revision: number
}
export type Phase = {
  id: string; projectId: string; title: string; notes: string; startDate: string | null; endDate: string | null
  status: PhaseStatus; sortOrder: number; createdAt: number; updatedAt: number; revision: number
}
export type Decision = {
  id: string; projectId: string; title: string; context: string; decision: string; status: DecisionStatus
  decidedOn: string | null; createdAt: number; updatedAt: number; revision: number
}
export type ProjectNote = { id: string; title: string; excerpt: string; private: boolean; updatedAt: number }
export type ProjectResource = { id: string; kind: 'link' | 'file'; title: string; url: string | null }
export type ActivityItem = {
  id: string; eventType: string; occurredAt: number; entityType: string; entityId: string; title: string
  projectId: string; projectName: string
}
export type ProjectDetail = {
  summary: ProjectSummary; milestones: Milestone[]; tasks: ProjectTask[]; backlog: string[]; objectives: Objective[]
  phases: Phase[]; decisions: Decision[]; notes: ProjectNote[]; resources: ProjectResource[]; activity: ActivityItem[]
}
export type CalendarMilestone = {
  id: string; projectId: string; projectName: string; title: string; dueDate: string; status: MilestoneStatus; revision: number
}
export type TaskProject = { taskId: string; projectId: string | null; milestoneId: string | null; revision: number }
export type CaptureKind = 'task' | 'note'
export type CaptureResult = { kind: CaptureKind; id: string }

// ---- Requests ----

export type NewProject = {
  id: string; boardId: string; name: string; description?: string; status?: ProjectStatus; areaId?: string | null
  progressMode?: ProgressMode
}
export type ProjectEdit = {
  id: string; expectedRevision: number; name: string; description: string; status: ProjectStatus; areaId: string | null
  progressMode: ProgressMode; manualProgress: number | null; pinnedTaskId: string | null; coverAttachmentId: string | null
}
export type ProjectArchive = { id: string; expectedRevision: number; archived: boolean }
export type NewMilestone = { id: string; projectId: string; title: string; notes?: string; dueDate?: string | null }
export type MilestoneEdit = { id: string; expectedRevision: number; title: string; notes: string; dueDate: string | null }
export type MilestoneStatusChange = { id: string; expectedRevision: number; status: MilestoneStatus }
export type MilestoneArchive = { id: string; expectedRevision: number; archived: boolean }
export type NewProjectTask = {
  projectId: string; milestoneId?: string | null
  task: { id: string; title: string; priority?: 1 | 2 | 3 | null; dueDate?: string | null; plannedDate?: string | null; notes?: string }
}
export type TaskProjectChange = { taskId: string; expectedRevision: number; projectId: string | null; milestoneId: string | null }
export type ProjectCapture = { id: string; projectId: string; kind: CaptureKind; text: string }
export type NewObjective = { id: string; projectId: string; kind: ObjectiveKind; text: string }
export type ObjectiveEdit = { id: string; expectedRevision: number; text: string; met: boolean }
export type ItemDelete = { id: string; expectedRevision: number }
export type NewPhase = {
  id: string; projectId: string; title: string; notes?: string; startDate?: string | null; endDate?: string | null; status?: PhaseStatus
}
export type PhaseEdit = {
  id: string; expectedRevision: number; title: string; notes: string; startDate: string | null; endDate: string | null; status: PhaseStatus
}
export type NewDecision = {
  id: string; projectId: string; title: string; context?: string; decision?: string; status?: DecisionStatus; decidedOn?: string | null
}
export type DecisionEdit = {
  id: string; expectedRevision: number; title: string; context: string; decision: string; status: DecisionStatus; decidedOn: string | null
}
export type ActivityQuery = { projectId?: string | null; limit: number }
export type MilestoneRange = { from: string; to: string }

// ---- Validators ----

const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const text = (value: unknown): value is string => typeof value === 'string'
const named = (value: unknown): value is string => typeof value === 'string' && value.trim().length > 0
const count = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const order = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const percent = (value: unknown): value is number => count(value) && value <= 100
const priority = (value: unknown): value is 1 | 2 | 3 => value === 1 || value === 2 || value === 3
const bool = (value: unknown): value is boolean => typeof value === 'boolean'
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)

/** Exactly these keys: a contract drift is a visible error, never silent. */
function shaped(value: unknown, keys: readonly string[]): value is Record<string, unknown> {
  if (!object(value)) return false
  const own = Object.keys(value)
  return own.length === keys.length && keys.every(key => key in value)
}

export const isProjectStatus = oneOf(projectStatuses)
export const isProgressMode = oneOf(progressModes)
const isMilestoneStatus = (value: unknown): value is MilestoneStatus => value === 'open' || value === 'done'

export function isProgress(value: unknown): value is Progress {
  return shaped(value, ['mode', 'done', 'total', 'percent']) && isProgressMode(value.mode) && count(value.done)
    && count(value.total) && percent(value.percent) && value.done <= value.total
}

const isMilestoneRef = (value: unknown): value is MilestoneRef =>
  shaped(value, ['id', 'title', 'dueDate']) && isId(value.id) && named(value.title) && nullable(isLocalDate)(value.dueDate)

const isNextAction = (value: unknown): value is NextAction =>
  shaped(value, ['taskId', 'title', 'priority', 'dueDate', 'pinned']) && isId(value.taskId) && named(value.title)
  && nullable(priority)(value.priority) && nullable(isLocalDate)(value.dueDate) && bool(value.pinned)

const projectKeys = ['id', 'name', 'description', 'status', 'areaId', 'boardId', 'coverAttachmentId', 'progressMode',
  'manualProgress', 'pinnedTaskId', 'sortOrder', 'createdAt', 'updatedAt', 'archivedAt', 'revision'] as const
const summaryKeys = [...projectKeys, 'progress', 'currentMilestone', 'nextAction', 'openTasks', 'completedTasks',
  'openMilestones', 'completedMilestones', 'resourceCount', 'lastWorkedAt'] as const

export function isProjectSummary(value: unknown): value is ProjectSummary {
  return shaped(value, summaryKeys) && isId(value.id) && named(value.name) && text(value.description)
    && isProjectStatus(value.status) && nullable(isId)(value.areaId) && isId(value.boardId)
    && nullable(isId)(value.coverAttachmentId) && isProgressMode(value.progressMode)
    && nullable(percent)(value.manualProgress) && nullable(isId)(value.pinnedTaskId) && order(value.sortOrder)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && nullable(isInstant)(value.archivedAt)
    && isRevision(value.revision) && isProgress(value.progress) && nullable(isMilestoneRef)(value.currentMilestone)
    && nullable(isNextAction)(value.nextAction) && count(value.openTasks) && count(value.completedTasks)
    && count(value.openMilestones) && count(value.completedMilestones) && count(value.resourceCount)
    && nullable(isInstant)(value.lastWorkedAt)
}

export const isProjectsOverview = (value: unknown): value is ProjectsOverview =>
  shaped(value, ['projects']) && arrayOf(isProjectSummary)(value.projects)

export function isMilestone(value: unknown): value is Milestone {
  return shaped(value, ['id', 'projectId', 'title', 'notes', 'dueDate', 'status', 'completedAt', 'sortOrder',
    'createdAt', 'updatedAt', 'archivedAt', 'revision', 'openTasks', 'completedTasks'])
    && isId(value.id) && isId(value.projectId) && named(value.title) && text(value.notes)
    && nullable(isLocalDate)(value.dueDate) && isMilestoneStatus(value.status) && nullable(isInstant)(value.completedAt)
    && (value.status === 'done') === (value.completedAt !== null) && order(value.sortOrder)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && nullable(isInstant)(value.archivedAt)
    && isRevision(value.revision) && count(value.openTasks) && count(value.completedTasks)
}

const isTaskRef = (value: unknown): value is TaskRef => shaped(value, ['id', 'title']) && isId(value.id) && named(value.title)

export function isProjectTask(value: unknown): value is ProjectTask {
  return shaped(value, ['id', 'projectId', 'milestoneId', 'listId', 'parentTaskId', 'title', 'completed', 'priority',
    'dueDate', 'plannedDate', 'someday', 'completedAt', 'updatedAt', 'revision', 'blockedBy'])
    && isId(value.id) && isId(value.projectId) && nullable(isId)(value.milestoneId) && isId(value.listId)
    && nullable(isId)(value.parentTaskId) && named(value.title) && bool(value.completed) && nullable(priority)(value.priority)
    && nullable(isLocalDate)(value.dueDate) && nullable(isLocalDate)(value.plannedDate) && bool(value.someday)
    && nullable(isInstant)(value.completedAt) && value.completed === (value.completedAt !== null)
    && isInstant(value.updatedAt) && isRevision(value.revision) && arrayOf(isTaskRef)(value.blockedBy)
}

export function isObjective(value: unknown): value is Objective {
  return shaped(value, ['id', 'projectId', 'kind', 'text', 'metAt', 'sortOrder', 'createdAt', 'updatedAt', 'revision'])
    && isId(value.id) && isId(value.projectId) && oneOf(objectiveKinds)(value.kind) && named(value.text)
    && nullable(isInstant)(value.metAt) && order(value.sortOrder) && isInstant(value.createdAt)
    && isInstant(value.updatedAt) && isRevision(value.revision)
}

export function isPhase(value: unknown): value is Phase {
  return shaped(value, ['id', 'projectId', 'title', 'notes', 'startDate', 'endDate', 'status', 'sortOrder',
    'createdAt', 'updatedAt', 'revision'])
    && isId(value.id) && isId(value.projectId) && named(value.title) && text(value.notes)
    && nullable(isLocalDate)(value.startDate) && nullable(isLocalDate)(value.endDate)
    && !(typeof value.startDate === 'string' && typeof value.endDate === 'string' && value.endDate < value.startDate)
    && oneOf(phaseStatuses)(value.status) && order(value.sortOrder) && isInstant(value.createdAt)
    && isInstant(value.updatedAt) && isRevision(value.revision)
}

export function isDecision(value: unknown): value is Decision {
  return shaped(value, ['id', 'projectId', 'title', 'context', 'decision', 'status', 'decidedOn', 'createdAt',
    'updatedAt', 'revision'])
    && isId(value.id) && isId(value.projectId) && named(value.title) && text(value.context) && text(value.decision)
    && oneOf(decisionStatuses)(value.status) && nullable(isLocalDate)(value.decidedOn) && isInstant(value.createdAt)
    && isInstant(value.updatedAt) && isRevision(value.revision)
}

const isProjectNote = (value: unknown): value is ProjectNote =>
  shaped(value, ['id', 'title', 'excerpt', 'private', 'updatedAt']) && isId(value.id) && named(value.title)
  && text(value.excerpt) && bool(value.private) && isInstant(value.updatedAt)

const isProjectResource = (value: unknown): value is ProjectResource =>
  shaped(value, ['id', 'kind', 'title', 'url']) && isId(value.id) && (value.kind === 'link' || value.kind === 'file')
  && named(value.title) && nullable(text)(value.url) && (value.kind === 'link') === (value.url !== null)

export function isActivityItem(value: unknown): value is ActivityItem {
  return shaped(value, ['id', 'eventType', 'occurredAt', 'entityType', 'entityId', 'title', 'projectId', 'projectName'])
    && isId(value.id) && named(value.eventType) && isInstant(value.occurredAt) && named(value.entityType)
    && isId(value.entityId) && text(value.title) && isId(value.projectId) && named(value.projectName)
}
export const isActivityItems = arrayOf(isActivityItem)

export function isProjectDetail(value: unknown): value is ProjectDetail {
  return shaped(value, ['summary', 'milestones', 'tasks', 'backlog', 'objectives', 'phases', 'decisions', 'notes',
    'resources', 'activity'])
    && isProjectSummary(value.summary) && arrayOf(isMilestone)(value.milestones) && arrayOf(isProjectTask)(value.tasks)
    && arrayOf(isId)(value.backlog) && arrayOf(isObjective)(value.objectives) && arrayOf(isPhase)(value.phases)
    && arrayOf(isDecision)(value.decisions) && arrayOf(isProjectNote)(value.notes)
    && arrayOf(isProjectResource)(value.resources) && isActivityItems(value.activity)
    && value.milestones.every(item => item.projectId === (value.summary as ProjectSummary).id)
    && value.tasks.every(item => item.projectId === (value.summary as ProjectSummary).id)
}

export function isCalendarMilestone(value: unknown): value is CalendarMilestone {
  return shaped(value, ['id', 'projectId', 'projectName', 'title', 'dueDate', 'status', 'revision'])
    && isId(value.id) && isId(value.projectId) && named(value.projectName) && named(value.title)
    && isLocalDate(value.dueDate) && isMilestoneStatus(value.status) && isRevision(value.revision)
}
export const isCalendarMilestones = arrayOf(isCalendarMilestone)

export const isTaskProject = (value: unknown): value is TaskProject =>
  shaped(value, ['taskId', 'projectId', 'milestoneId', 'revision']) && isId(value.taskId) && nullable(isId)(value.projectId)
  && nullable(isId)(value.milestoneId) && isRevision(value.revision) && !(value.projectId === null && value.milestoneId !== null)

export const isCaptureResult = (value: unknown): value is CaptureResult =>
  shaped(value, ['kind', 'id']) && (value.kind === 'task' || value.kind === 'note') && isId(value.id)

/** Field limits shared with Rust validation. */
export const limits = {
  name: 200, description: 2000, milestoneTitle: 200, milestoneNotes: 10_000, objective: 500,
  phaseTitle: 200, phaseNotes: 4000, decisionTitle: 200, decisionText: 10_000, taskTitle: 500,
} as const

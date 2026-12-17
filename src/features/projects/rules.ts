/** Pure view logic for projects (tested in src/test/projects.test.ts). */
import type { ActivityItem, Milestone, Phase, ProjectEdit, ProjectStatus, ProjectSummary } from './contracts'

export type OverviewTab = ProjectStatus | 'archived'
export const overviewTabs: { id: OverviewTab; label: string }[] = [
  { id: 'active', label: 'Active' }, { id: 'planned', label: 'Planned' }, { id: 'on_hold', label: 'On hold' },
  { id: 'someday', label: 'Someday' }, { id: 'completed', label: 'Completed' }, { id: 'archived', label: 'Archived' },
]

export const statusLabels: Record<ProjectStatus, string> = {
  active: 'Active', planned: 'Planned', on_hold: 'On hold', someday: 'Someday', completed: 'Completed',
}

/** Archived projects only show under Archived, whatever their status. */
export function projectsInTab(projects: ProjectSummary[], tab: OverviewTab): ProjectSummary[] {
  return projects.filter(project => tab === 'archived'
    ? project.archivedAt !== null
    : project.archivedAt === null && project.status === tab)
}

export function tabCounts(projects: ProjectSummary[]): Record<OverviewTab, number> {
  const counts = Object.fromEntries(overviewTabs.map(tab => [tab.id, 0])) as Record<OverviewTab, number>
  for (const project of projects) counts[project.archivedAt !== null ? 'archived' : project.status] += 1
  return counts
}

export const projectTabs = [
  { id: 'overview', label: 'Overview' }, { id: 'tasks', label: 'Tasks' }, { id: 'milestones', label: 'Milestones' },
  { id: 'roadmap', label: 'Roadmap' }, { id: 'decisions', label: 'Decisions' }, { id: 'resources', label: 'Resources' },
  { id: 'board', label: 'Board' },
] as const
export type ProjectTab = typeof projectTabs[number]['id']

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/

/** `#projects/<id>` or `#projects/<id>/<tab>`. Anything else is the overview. */
export function parseProjectParam(param: string | null): { projectId: string; tab: ProjectTab } | null {
  if (!param) return null
  const [id, tab] = param.split('/')
  if (!uuid.test(id)) return null
  const known = projectTabs.find(item => item.id === tab)
  return { projectId: id, tab: known && known.id !== 'board' ? known.id : 'overview' }
}

/** The editable fields of a project, ready to change and send back. */
export function editFrom(project: ProjectSummary): ProjectEdit {
  return {
    id: project.id, expectedRevision: project.revision, name: project.name, description: project.description,
    status: project.status, areaId: project.areaId, progressMode: project.progressMode,
    manualProgress: project.manualProgress, pinnedTaskId: project.pinnedTaskId, coverAttachmentId: project.coverAttachmentId,
  }
}

const dayMs = 86_400_000
const startOfDay = (at: number) => { const date = new Date(at); date.setHours(0, 0, 0, 0); return date.getTime() }

/** "Last worked on …" in calendar days of the local time zone. */
export function lastWorkedLabel(at: number | null, now: number): string {
  if (at === null) return 'Not worked on yet'
  const days = Math.round((startOfDay(now) - startOfDay(at)) / dayMs)
  if (days <= 0) return 'Last worked on today'
  if (days === 1) return 'Last worked on yesterday'
  if (days < 14) return `Last worked on ${days} days ago`
  return `Last worked on ${new Date(at).toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })}`
}

/** Abstract cover art: one of the design system's category tints, stable per project. */
export const artPalette = ['projects', 'learning', 'career', 'classes', 'personal', 'life_admin'] as const
export function artFor(id: string): typeof artPalette[number] {
  let hash = 0
  for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) >>> 0
  return artPalette[hash % artPalette.length]
}

export type RoadmapGroup = { phase: Phase | null; milestones: Milestone[] }

/**
 * Milestones placed into roadmap phases by due date (first phase whose dated
 * range contains it). Undated milestones, and dates outside every phase, go
 * to the trailing "Unscheduled" group. Archived milestones are left out.
 */
export function roadmap(phases: Phase[], milestones: Milestone[]): RoadmapGroup[] {
  const groups: RoadmapGroup[] = phases.map(phase => ({ phase, milestones: [] }))
  const rest: Milestone[] = []
  for (const milestone of milestones) {
    if (milestone.archivedAt !== null) continue
    const due = milestone.dueDate
    const group = due === null ? undefined : groups.find(({ phase }) =>
      phase !== null && (phase.startDate !== null || phase.endDate !== null)
      && (phase.startDate === null || phase.startDate <= due) && (phase.endDate === null || due <= phase.endDate))
    ;(group?.milestones ?? rest).push(milestone)
  }
  return rest.length > 0 || groups.length === 0 ? [...groups, { phase: null, milestones: rest }] : groups
}

const activityLabels: Record<string, string> = {
  'task.completed': 'Completed task',
  'task.reopened': 'Reopened task',
  'project.created': 'Created project',
  'project.status_changed': 'Changed status of',
  'project.archived': 'Archived project',
  'project.restored': 'Restored project',
  'project.milestone_completed': 'Reached milestone',
  'project.milestone_reopened': 'Reopened milestone',
  'project.decision_recorded': 'Recorded decision',
}
export const activityLabel = (item: Pick<ActivityItem, 'eventType'>) => activityLabels[item.eventType] ?? 'Updated'

/** Next actions of active, unarchived projects: most urgent first. */
export function nextActions(projects: ProjectSummary[]) {
  const rank = (priority: number | null) => priority ?? 9
  return projects
    .filter(project => project.archivedAt === null && project.status === 'active' && project.nextAction !== null)
    .map(project => ({ project, action: project.nextAction! }))
    .sort((a, b) => Number(b.action.pinned) - Number(a.action.pinned)
      || rank(a.action.priority) - rank(b.action.priority)
      || (a.action.dueDate ?? '9999').localeCompare(b.action.dueDate ?? '9999')
      || a.project.sortOrder - b.project.sortOrder)
}

export const progressLabel = (project: ProjectSummary) => {
  const { mode, done, total, percent } = project.progress
  if (mode === 'manual') return `${percent}%`
  if (total === 0) return mode === 'tasks' ? 'No tasks yet' : 'No milestones yet'
  return `${done} / ${total} ${mode === 'tasks' ? 'tasks' : 'milestones'}`
}

export const dueLabel = (date: string, today: string) => {
  const label = new Date(`${date}T12:00:00`).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
  return date < today ? `Overdue · ${label}` : date === today ? 'Due today' : `Due ${label}`
}

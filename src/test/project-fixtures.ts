import type { Milestone, Phase, ProjectDetail, ProjectSummary, ProjectTask } from '../features/projects/contracts'

// Synthetic project fixtures shared by the project tests.
export const id = (n: number) => `6f1c2a40-0000-4000-8000-${String(n).padStart(12, '0')}`
export const at = 1_800_000_000_000

export const summary = (n: number, patch: Partial<ProjectSummary> = {}): ProjectSummary => ({
  id: id(n), name: `Project ${n}`, description: 'Durable dispatch', status: 'active', areaId: null, boardId: id(n + 100),
  coverAttachmentId: null, progressMode: 'tasks', manualProgress: null, pinnedTaskId: null, sortOrder: n,
  createdAt: at, updatedAt: at, archivedAt: null, revision: 0,
  progress: { mode: 'tasks', done: 1, total: 2, percent: 50 }, currentMilestone: { id: id(n + 200), title: 'Lifecycle', dueDate: '2027-02-01' },
  nextAction: { taskId: id(n + 300), title: 'Add failure-injection test', priority: 1, dueDate: null, pinned: false },
  openTasks: 1, completedTasks: 1, openMilestones: 1, completedMilestones: 0, resourceCount: 2, lastWorkedAt: at,
  ...patch,
})

export const milestone = (n: number, patch: Partial<Milestone> = {}): Milestone => ({
  id: id(n), projectId: id(1), title: `Milestone ${n}`, notes: '', dueDate: null, status: 'open', completedAt: null,
  sortOrder: n, createdAt: at, updatedAt: at, archivedAt: null, revision: 0, openTasks: 0, completedTasks: 0, ...patch,
})

export const task = (n: number, patch: Partial<ProjectTask> = {}): ProjectTask => ({
  id: id(n), projectId: id(1), milestoneId: null, listId: id(900), parentTaskId: null, title: `Task ${n}`, completed: false,
  priority: null, dueDate: null, plannedDate: null, someday: false, completedAt: null, updatedAt: at, revision: 0, blockedBy: [],
  ...patch,
})

export const phase = (n: number, patch: Partial<Phase> = {}): Phase => ({
  id: id(n), projectId: id(1), title: `Phase ${n}`, notes: '', startDate: null, endDate: null, status: 'planned',
  sortOrder: n, createdAt: at, updatedAt: at, revision: 0, ...patch,
})

export const detail = (patch: Partial<ProjectDetail> = {}): ProjectDetail => ({
  summary: summary(1, { nextAction: { taskId: id(11), title: 'Task 11', priority: 1, dueDate: null, pinned: false } }),
  milestones: [milestone(21, { dueDate: '2027-02-01', openTasks: 1 }), milestone(22, { status: 'done', completedAt: at })],
  tasks: [task(11, { priority: 1, milestoneId: id(21) }), task(12, { plannedDate: '2027-01-04', blockedBy: [{ id: id(11), title: 'Task 11' }] }),
    task(13, { completed: true, completedAt: at })],
  backlog: [id(11)],
  objectives: [{ id: id(31), projectId: id(1), kind: 'objective', text: 'Observable job processing', metAt: null, sortOrder: 1, createdAt: at, updatedAt: at, revision: 0 },
    { id: id(32), projectId: id(1), kind: 'criterion', text: 'No duplicate commits', metAt: at, sortOrder: 1, createdAt: at, updatedAt: at, revision: 1 }],
  phases: [phase(41, { startDate: '2027-01-01', endDate: '2027-02-15', status: 'active' })],
  decisions: [{ id: id(51), projectId: id(1), title: 'Lease token validation', context: 'Workers can stall.', decision: 'Only the current attempt commits.',
    status: 'accepted', decidedOn: '2027-01-10', createdAt: at, updatedAt: at, revision: 0 }],
  notes: [{ id: id(61), title: 'Dispatcher idea', excerpt: 'Use fencing tokens.', private: false, updatedAt: at }],
  resources: [{ id: id(71), kind: 'link', title: 'Database internals', url: 'https://example.com/db' }],
  activity: [{ id: id(81), eventType: 'project.milestone_completed', occurredAt: at, entityType: 'milestone', entityId: id(22),
    title: 'Milestone 22', projectId: id(1), projectName: 'Project 1' }],
  ...patch,
})


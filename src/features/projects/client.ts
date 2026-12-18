import { isId } from '../../lib/contracts'
import { command, isNull } from '../../lib/native'
import {
  isActivityItems, isCalendarMilestones, isCaptureResult, isDecision, isMilestone, isObjective, isPhase, isProjectDetail,
  isProjectSummary, isProjectTask, isProjectsOverview, isTaskProject,
  type ActivityItem, type ActivityQuery, type CalendarMilestone, type CaptureResult, type Decision, type DecisionEdit,
  type ItemDelete, type Milestone, type MilestoneArchive, type MilestoneEdit, type MilestoneRange,
  type MilestoneStatusChange, type NewDecision, type NewMilestone, type NewObjective, type NewPhase, type NewProject,
  type NewProjectTask, type Objective, type ObjectiveEdit, type Phase, type PhaseEdit, type ProjectArchive,
  type ProjectCapture, type ProjectDetail, type ProjectEdit, type ProjectSummary, type ProjectTask, type ProjectsOverview,
  type TaskProject, type TaskProjectChange,
} from './contracts'

/** Project commands (owner: Agent H). Task completion goes through `taskClient`. */
export const projectClient = {
  overview: () => command<ProjectsOverview>('get_projects', undefined, isProjectsOverview),
  detail: (id: string) => command<ProjectDetail>('get_project', { id }, isProjectDetail),
  milestoneProject: (id: string) => command<string>('get_milestone_project', { id }, isId),
  taskProject: (id: string) => command<TaskProject>('get_task_project', { id }, isTaskProject),
  activity: (query: ActivityQuery) => command<ActivityItem[]>('get_project_activity', { query }, isActivityItems),
  milestonesInRange: (range: MilestoneRange) =>
    command<CalendarMilestone[]>('get_milestones_in_range', { range }, isCalendarMilestones),
  create: (project: NewProject) => command<ProjectSummary>('create_project', { project }, isProjectSummary),
  edit: (edit: ProjectEdit) => command<ProjectSummary>('edit_project', { edit }, isProjectSummary),
  setArchived: (change: ProjectArchive) => command<ProjectSummary>('set_project_archived', { change }, isProjectSummary),
  createMilestone: (milestone: NewMilestone) => command<Milestone>('create_milestone', { milestone }, isMilestone),
  editMilestone: (edit: MilestoneEdit) => command<Milestone>('edit_milestone', { edit }, isMilestone),
  setMilestoneStatus: (change: MilestoneStatusChange) => command<Milestone>('set_milestone_status', { change }, isMilestone),
  setMilestoneArchived: (change: MilestoneArchive) => command<Milestone>('set_milestone_archived', { change }, isMilestone),
  createTask: (request: NewProjectTask) => command<ProjectTask>('create_project_task', { request }, isProjectTask),
  setTaskProject: (change: TaskProjectChange) => command<null>('set_task_project', { change }, isNull),
  capture: (capture: ProjectCapture) => command<CaptureResult>('capture_to_project', { capture }, isCaptureResult),
  createObjective: (objective: NewObjective) => command<Objective>('create_project_objective', { objective }, isObjective),
  editObjective: (edit: ObjectiveEdit) => command<Objective>('edit_project_objective', { edit }, isObjective),
  deleteObjective: (request: ItemDelete) => command<null>('delete_project_objective', { request }, isNull),
  createPhase: (phase: NewPhase) => command<Phase>('create_project_phase', { phase }, isPhase),
  editPhase: (edit: PhaseEdit) => command<Phase>('edit_project_phase', { edit }, isPhase),
  deletePhase: (request: ItemDelete) => command<null>('delete_project_phase', { request }, isNull),
  createDecision: (decision: NewDecision) => command<Decision>('create_project_decision', { decision }, isDecision),
  editDecision: (edit: DecisionEdit) => command<Decision>('edit_project_decision', { edit }, isDecision),
}

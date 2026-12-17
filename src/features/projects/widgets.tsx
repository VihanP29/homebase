// Home widgets for projects (owner: Agent H, M3). Each reads the same project
// queries as the Projects workspace; completing here completes everywhere.
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { addDays } from '../../lib/time'
import { decodeLimitWidget, type LimitConfig, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { NumberField, TitleField } from '../../widgets/common'
import { useToday } from '../tasks/query'
import { projectClient } from './client'
import type { CalendarMilestone } from './contracts'
import { ActivityList } from './OverviewTab'
import { ProjectCover } from './ProjectCover'
import { useMilestonesInRange, useProjectActivity, useProjects, useProjectTaskStatus, useProjectWrite } from './query'
import { dueLabel, lastWorkedLabel, nextActions, progressLabel } from './rules'
import './projects.css'

function Failed({ error, retry }: { error: CommandError; retry: () => void }) {
  return <ErrorNotice error={error}><Button onClick={retry}>Retry</Button></ErrorNotice>
}

function More({ hidden }: { hidden: number }) {
  return hidden > 0 ? <a className="small" href={href('projects')}>{hidden} more in Projects</a> : null
}

function ItemsSettings({ config, onChange }: WidgetSettingsProps<LimitConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Items shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
  </>
}

/** Home `active-projects`: active projects with progress and what's next. */
function ActiveProjectsWidget({ config }: { config: LimitConfig }) {
  const query = useProjects()
  if (!query.data) return query.error
    ? <Failed error={query.error} retry={() => void query.refetch()} />
    : <p role="status" className="muted">Loading projects…</p>
  const active = query.data.projects.filter(project => project.archivedAt === null && project.status === 'active')
  if (active.length === 0) return <div className="w-projects">
    <p className="muted">No active projects.</p>
    <a className="small" href={href('projects')}>Start a project</a>
  </div>
  const now = Date.now()
  return <div className="w-projects">
    <ul>{active.slice(0, config.limit).map(project => <li key={project.id} className="w-project">
      <ProjectCover projectId={project.id} attachmentId={project.coverAttachmentId} />
      <div>
        <a href={href('projects', project.id)}>{project.name}</a>
        <p className="small muted">{project.nextAction ? `Next: ${project.nextAction.title}` : lastWorkedLabel(project.lastWorkedAt, now)}</p>
        <div className="project-progress" title={progressLabel(project)}>
          <span className="bar" role="progressbar" aria-label={`${project.name} progress`} aria-valuemin={0} aria-valuemax={100}
            aria-valuenow={project.progress.percent}><span style={{ width: `${project.progress.percent}%` }} /></span>
          <span className="percent">{project.progress.percent}%</span>
        </div>
      </div>
    </li>)}</ul>
    <More hidden={active.length - config.limit} />
  </div>
}

/** Home `next-actions`: each active project's next action, checkable in place. */
function NextActionsWidget({ config }: { config: LimitConfig }) {
  const query = useProjects()
  const status = useProjectTaskStatus()
  if (!query.data) return query.error
    ? <Failed error={query.error} retry={() => void query.refetch()} />
    : <p role="status" className="muted">Loading next actions…</p>
  const actions = nextActions(query.data.projects)
  if (actions.length === 0) return <p className="muted">No next actions. Add tasks to an active project to see them here.</p>
  return <div className="w-projects">
    <ul>{actions.slice(0, config.limit).map(({ project, action }) => <li key={action.taskId} className="w-action">
      <input type="checkbox" checked={false} disabled={status.isPending} aria-label={`Complete ${action.title}`}
        onChange={() => status.mutate({ id: action.taskId, completed: true })} />
      <span>
        <a href={href('tasks', action.taskId)}>{action.title}</a>
        <a className="small muted" href={href('projects', project.id)}>{project.name}{action.pinned ? ' · pinned' : ''}</a>
      </span>
    </li>)}</ul>
    {status.error && <p role="alert" className="small danger-text">That task couldn’t be completed. Try again.</p>}
    <More hidden={actions.length - config.limit} />
  </div>
}

/** Open milestones due within the next 30 days, plus overdue ones. */
export const milestoneWindow = (today: string) => ({ from: addDays(today, -365), to: addDays(today, 31) })

/** Home `milestones`: upcoming and overdue open milestones across projects. */
function MilestonesWidget({ config }: { config: LimitConfig }) {
  const today = useToday()
  const span = milestoneWindow(today)
  const query = useMilestonesInRange(span.from, span.to)
  const status = useProjectWrite(projectClient.setMilestoneStatus)
  if (!query.data) return query.error
    ? <Failed error={query.error} retry={() => void query.refetch()} />
    : <p role="status" className="muted">Loading milestones…</p>
  const open = query.data.filter(item => item.status === 'open')
  if (open.length === 0) return <p className="muted">No milestones due in the next 30 days.</p>
  const complete = (item: CalendarMilestone) =>
    status.mutate({ id: item.id, expectedRevision: item.revision, status: 'done' })
  return <div className="w-projects">
    <ul>{open.slice(0, config.limit).map(item => <li key={item.id} className="w-milestone">
      <input type="checkbox" checked={false} disabled={status.isPending} aria-label={`Complete milestone ${item.title}`}
        onChange={() => complete(item)} />
      <span>
        <a href={href('projects', `${item.projectId}/milestones`)}>{item.title}</a>
        <span className="small muted">{item.projectName} · <span className={item.dueDate < today ? 'danger-text' : ''}>{dueLabel(item.dueDate, today)}</span></span>
      </span>
    </li>)}</ul>
    {status.error && <p role="alert" className="small danger-text">That milestone couldn’t be completed. It may have changed elsewhere.</p>}
    <More hidden={open.length - config.limit} />
  </div>
}

/** Home `project-activity`: recent recorded activity across projects. */
function ProjectActivityWidget({ config }: { config: LimitConfig }) {
  const query = useProjectActivity(config.limit)
  if (!query.data) return query.error
    ? <Failed error={query.error} retry={() => void query.refetch()} />
    : <p role="status" className="muted">Loading activity…</p>
  return <div className="w-projects"><ActivityList items={query.data} showProject /></div>
}

const size = { minColumns: 3, defaultColumns: 4, maxColumns: 12, minRows: 4, defaultRows: 8, maxRows: 20 }

export const activeProjectsWidget: WidgetDefinition<LimitConfig> = {
  id: 'active-projects', title: 'Active projects', description: 'Progress and next step of your active projects',
  category: 'projects', glyph: '◈', workspace: 'projects', version: 1, privacy: 'local', size,
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Active projects', limit: 4 }),
  View: ActiveProjectsWidget, Settings: ItemsSettings,
}

export const nextActionsWidget: WidgetDefinition<LimitConfig> = {
  id: 'next-actions', title: 'Next actions', description: 'The next action of each active project',
  category: 'projects', glyph: '→', workspace: 'projects', version: 1, privacy: 'local', size,
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Next actions', limit: 6 }),
  View: NextActionsWidget, Settings: ItemsSettings,
}

export const milestonesWidget: WidgetDefinition<LimitConfig> = {
  id: 'milestones', title: 'Project milestones', description: 'Open milestones due soon or overdue',
  category: 'projects', glyph: '◇', workspace: 'projects', version: 1, privacy: 'local', size,
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Milestones', limit: 6 }),
  View: MilestonesWidget, Settings: ItemsSettings,
}

export const projectActivityWidget: WidgetDefinition<LimitConfig> = {
  id: 'project-activity', title: 'Project activity', description: 'Recently completed tasks, milestones and decisions',
  category: 'projects', glyph: '≋', workspace: 'projects', version: 1, privacy: 'local', size,
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Project activity', limit: 8 }),
  View: ProjectActivityWidget, Settings: ItemsSettings,
}

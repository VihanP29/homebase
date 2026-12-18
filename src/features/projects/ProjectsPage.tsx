// Owner: Agent H (M3). Projects overview (status tabs and cards) and, for
// `#projects/<id>`, the project page.
import { useQuery } from '@tanstack/react-query'
import { useEffect, useState, type FormEvent } from 'react'
import { href, navigate, useLocation } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { Dialog } from '../home/Dialog'
import { localReadOptions } from '../settings/query'
import { useTasks } from '../tasks/query'
import { projectClient } from './client'
import { limits, type ProjectStatus, type ProjectSummary } from './contracts'
import { ProjectCover } from './ProjectCover'
import { ProjectView } from './ProjectView'
import { projectsKey, useProjects, useProjectWrite } from './query'
import {
  dueLabel, lastWorkedLabel, overviewTabs, parseProjectParam, progressLabel, projectsInTab, statusLabels, tabCounts,
  type OverviewTab,
} from './rules'
import { useToday } from '../tasks/query'
import './projects.css'

export default function ProjectsPage() {
  const { param } = useLocation()
  if (param?.startsWith('milestone/')) return <MilestoneRedirect milestoneId={param.slice('milestone/'.length)} />
  const target = parseProjectParam(param)
  if (target) return <ProjectView key={target.projectId} projectId={target.projectId} initialTab={target.tab} />
  return <ProjectsOverview />
}

/** Opens a milestone's project on its Milestones tab (search results link here). */
function MilestoneRedirect({ milestoneId }: { milestoneId: string }) {
  const query = useQuery<string, CommandError>({
    ...localReadOptions, queryKey: [...projectsKey, 'milestone', milestoneId], queryFn: () => projectClient.milestoneProject(milestoneId),
  })
  useEffect(() => {
    if (query.data) location.replace(`${href('projects', query.data)}/milestones`)
  }, [query.data])
  return <section aria-labelledby="projects-title">
    <h1 id="projects-title" tabIndex={-1}>Projects</h1>
    {query.error
      ? <ErrorNotice error={query.error}><a className="button" href={href('projects')}>All projects</a></ErrorNotice>
      : <p role="status">Opening milestone…</p>}
  </section>
}

function ProjectsOverview() {
  const query = useProjects()
  const [tab, setTab] = useState<OverviewTab>('active')
  const [creating, setCreating] = useState(false)
  const projects = query.data?.projects ?? []
  const counts = tabCounts(projects)
  const shown = projectsInTab(projects, tab)
  const now = Date.now()
  const today = useToday()
  const defaultStatus: ProjectStatus = tab === 'archived' ? 'active' : tab

  return <section className="projects-page" aria-labelledby="projects-title">
    <header className="projects-header">
      <h1 id="projects-title" tabIndex={-1}>Projects</h1>
      <Button className="primary" onClick={() => setCreating(true)}>+ Project</Button>
    </header>
    <div className="filter-bar" role="group" aria-label="Project status">
      {overviewTabs.map(item => <Button key={item.id} aria-pressed={tab === item.id} onClick={() => setTab(item.id)}>
        {item.label}{query.data ? <span className="tab-count"> {counts[item.id]}</span> : null}
      </Button>)}
    </div>
    {query.error && !query.data
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : !query.data
        ? <div className="project-grid" aria-busy="true"><p role="status" className="muted">Loading projects…</p></div>
        : <ul className="project-grid" aria-label={`${overviewTabs.find(item => item.id === tab)!.label} projects`}>
          {shown.map(project => <li key={project.id}><ProjectCard project={project} now={now} today={today} /></li>)}
          {tab !== 'archived' && <li>
            <button type="button" className="project-card new-project" onClick={() => setCreating(true)}>
              <span aria-hidden="true" className="new-mark">+</span>
              <span>New project</span>
            </button>
          </li>}
          {tab === 'archived' && shown.length === 0 && <li className="empty-state muted">
            No archived projects. Archive a project from its page to keep it out of the way.
          </li>}
        </ul>}
    {creating && <NewProjectDialog status={defaultStatus} onClose={() => setCreating(false)} />}
  </section>
}

function ProjectCard({ project, now, today }: { project: ProjectSummary; now: number; today: string }) {
  const milestone = project.currentMilestone
  return <a className="project-card" href={href('projects', project.id)}
    aria-label={`${project.name}, ${statusLabels[project.status]}, ${project.progress.percent}% complete`}>
    <ProjectCover projectId={project.id} attachmentId={project.coverAttachmentId} />
    <div className="project-card-body">
      <div className="project-card-title">
        <h2>{project.name}</h2>
        <span className="chip">{project.archivedAt !== null ? 'Archived' : statusLabels[project.status]}</span>
      </div>
      {project.description && <p className="project-description">{project.description}</p>}
      <div className="project-progress" aria-hidden="true">
        <span className="bar"><span style={{ width: `${project.progress.percent}%` }} /></span>
        <span className="percent">{project.progress.percent}%</span>
      </div>
      <dl className="project-facts">
        <div><dt>Progress</dt><dd>{progressLabel(project)}</dd></div>
        {milestone && <div><dt>Milestone</dt><dd>{milestone.title}
          {milestone.dueDate && <span className="muted"> · {dueLabel(milestone.dueDate, today)}</span>}</dd></div>}
        <div><dt>Next</dt><dd>{project.nextAction
          ? <>{project.nextAction.pinned && <span aria-label="Pinned">⚲ </span>}{project.nextAction.title}</>
          : <span className="muted">No open actions</span>}</dd></div>
      </dl>
      <p className="project-meta small muted">
        <span>{lastWorkedLabel(project.lastWorkedAt, now)}</span>
        {project.resourceCount > 0 && <span> · {project.resourceCount} resource{project.resourceCount === 1 ? '' : 's'}</span>}
      </p>
    </div>
  </a>
}

function NewProjectDialog({ status, onClose }: { status: ProjectStatus; onClose: () => void }) {
  const tasks = useTasks()
  const create = useProjectWrite(projectClient.create)
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [areaId, setAreaId] = useState('')
  const [chosen, setChosen] = useState<ProjectStatus>(status)
  // Stable ids across retries of the same draft: a lost reply never makes two projects.
  const [ids] = useState(() => ({ id: crypto.randomUUID(), boardId: crypto.randomUUID() }))
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!name.trim() || create.isPending) return
    create.mutate({ ...ids, name: name.trim(), description, status: chosen, areaId: areaId || null }, {
      onSuccess: project => { onClose(); navigate('projects', project.id) },
    })
  }
  return <Dialog title="New project" onClose={onClose}>
    <form className="project-form" onSubmit={submit}>
      <label>Name
        <input value={name} maxLength={limits.name} required autoFocus onChange={event => setName(event.target.value)} />
      </label>
      <label>Description <span className="muted small">(optional)</span>
        <textarea value={description} maxLength={limits.description} rows={3}
          onChange={event => setDescription(event.target.value)} />
      </label>
      <div className="date-pair">
        <label>Status
          <select value={chosen} onChange={event => setChosen(event.target.value as ProjectStatus)}>
            {Object.entries(statusLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
        <label>Area <span className="muted small">(optional)</span>
          <select value={areaId} onChange={event => setAreaId(event.target.value)}>
            <option value="">None</option>
            {tasks.data?.areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
          </select>
        </label>
      </div>
      <p className="small muted">A board for this project is created with it.</p>
      {create.error && <ErrorNotice error={create.error} />}
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={!name.trim() || create.isPending}>
          {create.isPending ? 'Creating…' : 'Create project'}
        </button>
      </div>
    </form>
  </Dialog>
}

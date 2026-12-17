import { useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { href, navigate } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { captureClient } from '../capture/client'
import { ConfirmDialog, Dialog } from '../home/Dialog'
import { useTasks } from '../tasks/query'
import { projectClient } from './client'
import { limits, progressModes, type ProgressMode, type ProjectDetail, type ProjectStatus } from './contracts'
import { MilestonesTab } from './MilestonesTab'
import { OverviewTab } from './OverviewTab'
import { DecisionsTab, ResourcesTab, RoadmapTab } from './PlanningTabs'
import { ProjectCover } from './ProjectCover'
import { ProjectTasksTab } from './ProjectTasks'
import { useProject, useProjectWrite } from './query'
import { editFrom, lastWorkedLabel, projectTabs, statusLabels, type ProjectTab } from './rules'
import '../home/home.css'

const panels = projectTabs.filter(tab => tab.id !== 'board')

export function ProjectView({ projectId, initialTab }: { projectId: string; initialTab: ProjectTab }) {
  const query = useProject(projectId)
  const [tab, setTab] = useState<ProjectTab>(initialTab)
  const tabs = useRef<HTMLDivElement>(null)

  if (!query.data) {
    return <section aria-labelledby="project-title">
      <p className="small"><a href={href('projects')}>Projects</a></p>
      <h1 id="project-title" tabIndex={-1}>Project</h1>
      {query.error
        ? <ErrorNotice error={query.error}>
          <Button onClick={() => void query.refetch()}>Retry</Button> <a className="button" href={href('projects')}>All projects</a>
        </ErrorNotice>
        : <p role="status" className="muted">Loading project…</p>}
    </section>
  }
  const detail = query.data
  const project = detail.summary
  const archived = project.archivedAt !== null
  const select = (next: ProjectTab) => {
    setTab(next)
    history.replaceState(null, '', href('projects', next === 'overview' ? project.id : `${project.id}/${next}`))
  }
  // Arrow keys move between tabs (WAI-ARIA tabs pattern, automatic activation).
  const onTabKey = (event: KeyboardEvent) => {
    const index = panels.findIndex(item => item.id === tab)
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    const edge = event.key === 'Home' ? 0 : event.key === 'End' ? panels.length - 1 : null
    if (!step && edge === null) return
    event.preventDefault()
    const next = panels[edge ?? (index + step + panels.length) % panels.length].id
    select(next)
    tabs.current?.querySelector<HTMLElement>(`[data-tab="${next}"]`)?.focus()
  }

  return <section className="project-page" aria-labelledby="project-title">
    <header className="project-header">
      <ProjectCover projectId={project.id} attachmentId={project.coverAttachmentId} className="project-header-cover" />
      <div className="project-heading">
        <h1 id="project-title" tabIndex={-1}><a href={href('projects')}>Projects</a> <span aria-hidden="true">/</span> {project.name}</h1>
        <p className="muted">
          {archived ? 'Archived project' : `${statusLabels[project.status]} project`} · {lastWorkedLabel(project.lastWorkedAt, Date.now())}
        </p>
      </div>
      <ProjectActions detail={detail} />
    </header>
    {archived && <p className="notice" role="note">This project is archived and read-only. Restore it to make changes.</p>}
    <div className="project-tabs">
      <div role="tablist" aria-label="Project sections" ref={tabs} onKeyDown={onTabKey}>
        {panels.map(item => <button key={item.id} type="button" role="tab" id={`project-tab-${item.id}`} data-tab={item.id}
          aria-selected={tab === item.id} aria-controls="project-panel" tabIndex={tab === item.id ? 0 : -1}
          onClick={() => select(item.id)}>{item.label}</button>)}
      </div>
      <a className="project-board-link" href={href('boards', project.boardId)}>Board ↗</a>
    </div>
    <div id="project-panel" role="tabpanel" aria-labelledby={`project-tab-${tab}`} className="project-panel">
      {tab === 'overview' && <OverviewTab detail={detail} onShow={select} />}
      {tab === 'tasks' && <ProjectTasksTab detail={detail} />}
      {tab === 'milestones' && <MilestonesTab detail={detail} />}
      {tab === 'roadmap' && <RoadmapTab detail={detail} />}
      {tab === 'decisions' && <DecisionsTab detail={detail} />}
      {tab === 'resources' && <ResourcesTab detail={detail} />}
    </div>
  </section>
}

function ProjectActions({ detail }: { detail: ProjectDetail }) {
  const project = detail.summary
  const [editing, setEditing] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const archive = useProjectWrite(projectClient.setArchived)
  const archived = project.archivedAt !== null
  const toggle = () => archive.mutate({ id: project.id, expectedRevision: project.revision, archived: !archived }, {
    onSuccess: () => setConfirming(false),
  })
  return <div className="project-actions">
    {!archived && <Button onClick={() => setEditing(true)}>Edit project</Button>}
    {archived
      ? <Button className="primary" disabled={archive.isPending} onClick={toggle}>Restore</Button>
      : <Button onClick={() => setConfirming(true)}>Archive</Button>}
    {archive.error && !confirming && <ErrorNotice error={archive.error} />}
    {editing && <EditProjectDialog detail={detail} onClose={() => setEditing(false)} />}
    {confirming && <ConfirmDialog title={`Archive ${project.name}?`} confirm="Archive project" cancel="Cancel"
      message={<>
        <p>The project and its board leave the active views and search. Its tasks, milestones and decisions are kept, and you can restore it from the Archived tab.</p>
        {archive.error && <ErrorNotice error={archive.error} />}
      </>}
      onConfirm={toggle} onClose={() => { setConfirming(false); archive.reset() }} />}
  </div>
}

const modeLabels: Record<ProgressMode, string> = {
  tasks: 'From completed tasks', milestones: 'From completed milestones', manual: 'Set manually',
}

function EditProjectDialog({ detail, onClose }: { detail: ProjectDetail; onClose: () => void }) {
  const tasks = useTasks()
  const edit = useProjectWrite(projectClient.edit)
  const [draft, setDraft] = useState(() => editFrom(detail.summary))
  const [upload, setUpload] = useState<{ pending: boolean; failed: boolean }>({ pending: false, failed: false })
  const change = (patch: Partial<typeof draft>) => setDraft(current => ({ ...current, ...patch }))
  const pickCover = async (file: File | undefined) => {
    if (!file) return
    if (!file.type.startsWith('image/')) { setUpload({ pending: false, failed: true }); return }
    setUpload({ pending: true, failed: false })
    try {
      const attachment = await captureClient.upload(file, file.name, crypto.randomUUID())
      change({ coverAttachmentId: attachment.id })
      setUpload({ pending: false, failed: false })
    } catch {
      setUpload({ pending: false, failed: true })
    }
  }
  const submit = (event: FormEvent) => {
    event.preventDefault()
    edit.mutate(draft, { onSuccess: onClose })
  }
  return <Dialog title="Edit project" onClose={onClose}>
    <form className="project-form" onSubmit={submit}>
      <label>Name
        <input value={draft.name} maxLength={limits.name} required onChange={event => change({ name: event.target.value })} />
      </label>
      <label>Description
        <textarea value={draft.description} maxLength={limits.description} rows={3}
          onChange={event => change({ description: event.target.value })} />
      </label>
      <div className="date-pair">
        <label>Status
          <select value={draft.status} onChange={event => change({ status: event.target.value as ProjectStatus })}>
            {Object.entries(statusLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
        <label>Area
          <select value={draft.areaId ?? ''} onChange={event => change({ areaId: event.target.value || null })}>
            <option value="">None</option>
            {tasks.data?.areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
            {draft.areaId && tasks.data && !tasks.data.areas.some(area => area.id === draft.areaId)
              && <option value={draft.areaId}>Archived area</option>}
          </select>
        </label>
      </div>
      <fieldset className="project-fieldset">
        <legend>Progress</legend>
        {progressModes.map(mode => <label key={mode} className="check-row">
          <span>{modeLabels[mode]}</span>
          <input type="radio" name="progress-mode" checked={draft.progressMode === mode}
            onChange={() => change({ progressMode: mode })} />
        </label>)}
        {draft.progressMode === 'manual' && <label>Percent complete
          <input type="number" min={0} max={100} step={5} value={draft.manualProgress ?? 0}
            onChange={event => change({ manualProgress: Math.max(0, Math.min(100, Math.round(Number(event.target.value) || 0))) })} />
        </label>}
      </fieldset>
      <fieldset className="project-fieldset">
        <legend>Cover image</legend>
        <p className="small muted">{draft.coverAttachmentId ? 'A cover image is set.' : 'Abstract artwork is shown until you choose an image.'}</p>
        <div className="form-actions">
          <label className="button">
            {upload.pending ? 'Uploading…' : 'Choose image…'}
            <input type="file" accept="image/*" className="visually-hidden" disabled={upload.pending}
              onChange={event => void pickCover(event.target.files?.[0])} />
          </label>
          {draft.coverAttachmentId && <Button onClick={() => change({ coverAttachmentId: null })}>Use artwork</Button>}
        </div>
        {upload.failed && <p role="alert" className="small danger-text">That image couldn’t be stored. Choose a PNG, JPEG, GIF or WebP up to 25 MB.</p>}
      </fieldset>
      {edit.error && <ErrorNotice error={edit.error} />}
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={!draft.name.trim() || edit.isPending || upload.pending}>
          {edit.isPending ? 'Saving…' : 'Save'}
        </button>
      </div>
    </form>
  </Dialog>
}

/** Navigate to a project's tab (used by widgets and cross-links). */
export const openProject = (projectId: string, tab: ProjectTab = 'overview') =>
  navigate('projects', tab === 'overview' ? projectId : `${projectId}/${tab}`)

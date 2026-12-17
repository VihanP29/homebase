// Project and milestone picker for the task inspector (owner: Agent H). The
// lead mounts it in `TaskInspector` with `<TaskProjectPicker taskId={task.id} />`.
import { useQuery } from '@tanstack/react-query'
import { href } from '../../app/routes'
import { ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { localReadOptions } from '../settings/query'
import { projectClient } from './client'
import type { TaskProject } from './contracts'
import { projectsKey, useProject, useProjects, useProjectWrite } from './query'

export const taskProjectKey = (taskId: string) => [...projectsKey, 'task', taskId] as const

export function TaskProjectPicker({ taskId }: { taskId: string }) {
  const link = useQuery<TaskProject, CommandError>({
    ...localReadOptions, queryKey: taskProjectKey(taskId), queryFn: () => projectClient.taskProject(taskId),
  })
  const projects = useProjects()
  const current = link.data?.projectId ?? null
  const detail = useProject(current ?? '')
  const change = useProjectWrite(projectClient.setTaskProject, { tasks: true })
  if (!link.data || !projects.data) return link.error ?? projects.error
    ? <ErrorNotice error={(link.error ?? projects.error)!} />
    : <p role="status" className="small muted">Loading project…</p>
  const { revision, milestoneId } = link.data
  const choices = projects.data.projects.filter(project => project.archivedAt === null || project.id === current)
  const milestones = current && detail.data?.summary.id === current
    ? detail.data.milestones.filter(item => item.archivedAt === null || item.id === milestoneId) : []
  const save = (projectId: string | null, nextMilestone: string | null) =>
    change.mutate({ taskId, expectedRevision: revision, projectId, milestoneId: nextMilestone })
  return <div className="date-pair">
    <label>Project
      <select value={current ?? ''} disabled={change.isPending} onChange={event => save(event.target.value || null, null)}>
        <option value="">No project</option>
        {choices.map(project => <option key={project.id} value={project.id}>{project.name}</option>)}
      </select>
    </label>
    <label>Milestone
      <select value={milestoneId ?? ''} disabled={!current || change.isPending || milestones.length === 0}
        onChange={event => save(current, event.target.value || null)}>
        <option value="">{current ? 'No milestone' : '—'}</option>
        {milestones.map(item => <option key={item.id} value={item.id}>{item.title}</option>)}
      </select>
    </label>
    {current && <a className="small" href={href('projects', current)}>Open project</a>}
    {change.error && <ErrorNotice error={change.error} />}
  </div>
}

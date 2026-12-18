import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import resourceFixtures from '../../contracts/fixtures/resources.json'
import type { Library, Resource } from '../features/resources/contracts'
import { libraryKey } from '../features/resources/query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { activityKey, detailKey, overviewKey, rangeKey } from '../features/projects/query'
import ProjectsPage from '../features/projects/ProjectsPage'
import { ProjectView } from '../features/projects/ProjectView'
import { activeProjectsWidget, milestonesWidget, milestoneWindow, nextActionsWidget, projectActivityWidget } from '../features/projects/widgets'
import { localDate } from '../features/tasks/views'
import { at, detail, id, summary } from './project-fixtures'

// Render smoke tests: every project surface renders synthetic data and the
// interactive controls it promises, plus its empty and loading states.
function render(node: ReactNode, seed?: (client: QueryClient) => void) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed?.(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const project = detail()
// The Resources tab reads the Library (Agent J), shared by every project.
const libraryWith = (projectIds: string[]): Library => ({
  resources: [{ ...(resourceFixtures.resource as Resource), title: 'Database internals', projectIds }],
  projects: [], tags: [], inboxConversions: [],
})

const seeded = (client: QueryClient) => {
  client.setQueryData(overviewKey, { projects: [project.summary, summary(2, { status: 'on_hold' }), summary(3, { archivedAt: at })] })
  client.setQueryData(detailKey(project.summary.id), project)
  client.setQueryData<Library>(libraryKey, libraryWith([project.summary.id]))
}

describe('project surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: '#projects' } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders the overview with status tabs, cards and the new project tile', () => {
    const html = render(<ProjectsPage />, seeded)
    for (const text of ['Active<span class="tab-count"> 1', 'On hold<span class="tab-count"> 1', 'Archived<span class="tab-count"> 1', 'Project 1', 'Durable dispatch', 'New project', 'Lifecycle', '1 / 2 tasks', '2 resources']) {
      expect(html).toContain(text)
    }
    expect(html).toContain(`href="#projects/${id(1)}"`)
    expect(html).not.toContain('Project 3')
  })

  it('shows loading on the overview before data arrives', () => {
    expect(render(<ProjectsPage />)).toContain('Loading projects…')
  })

  it('renders each project tab with its controls', () => {
    const tab = (initial: Parameters<typeof ProjectView>[0]['initialTab']) =>
      render(<ProjectView projectId={project.summary.id} initialTab={initial} />, seeded)
    const overview = tab('overview')
    for (const text of ['Projects', 'Edit project', 'Archive', 'Board ↗', 'role="tablist"', 'Observable job processing',
      'No duplicate commits', 'Add a success criterion', 'Complete Task 11', 'Next', 'Reached milestone', 'Dispatcher idea',
      'Capture into this project', 'Complete milestone Milestone 21']) {
      expect(overview).toContain(text)
    }
    expect(overview).toContain(`href="#boards/${project.summary.boardId}"`)
    const tasks = tab('tasks')
    expect(tasks).toContain('Planned')
    expect(tasks).toContain('Backlog')
    expect(tasks).toContain('Blocked by Task 11')
    expect(tasks).toContain('Actions for Task 11')
    expect(tasks).toContain('Add a task to this project')
    const milestones = tab('milestones')
    expect(milestones).toContain('Add a milestone')
    expect(milestones).toContain('Actions for milestone Milestone 21')
    expect(milestones).toContain('0 / 1 tasks')
    expect(tab('roadmap')).toContain('Phase 41')
    expect(tab('decisions')).toContain('Lease token validation')
    const resources = tab('resources')
    expect(resources).toContain('Database internals')
    expect(resources).toContain('Link resource')
  })

  it('renders an archived project read-only', () => {
    const archived = detail({ summary: { ...project.summary, archivedAt: at } })
    const html = render(<ProjectView projectId={project.summary.id} initialTab="overview" />,
      client => client.setQueryData(detailKey(project.summary.id), archived))
    expect(html).toContain('archived and read-only')
    expect(html).toContain('Restore')
    expect(html).not.toContain('Edit project')
    expect(html).not.toContain('Add a success criterion')
  })

  it('renders empty project tabs with next steps', () => {
    const empty = detail({ milestones: [], tasks: [], backlog: [], objectives: [], phases: [], decisions: [], notes: [], resources: [], activity: [],
      summary: { ...project.summary, nextAction: null, currentMilestone: null } })
    const seed = (client: QueryClient) => {
      client.setQueryData(detailKey(project.summary.id), empty)
      client.setQueryData<Library>(libraryKey, libraryWith([]))
    }
    const tab = (initial: 'tasks' | 'milestones' | 'roadmap' | 'decisions' | 'resources' | 'overview') =>
      render(<ProjectView projectId={project.summary.id} initialTab={initial} />, seed)
    expect(tab('tasks')).toContain('No tasks yet')
    expect(tab('milestones')).toContain('No milestones yet')
    expect(tab('roadmap')).toContain('No phases yet')
    expect(tab('decisions')).toContain('No decisions recorded')
    expect(tab('resources')).toContain('No resources linked yet')
    expect(tab('overview')).toContain('activity recording is on')
  })

  it('renders the Home widgets from shared project data', () => {
    const today = localDate()
    const span = milestoneWindow(today)
    const seed = (client: QueryClient) => {
      seeded(client)
      client.setQueryData(rangeKey(span.from, span.to), [{ id: id(21), projectId: id(1), projectName: 'Project 1', title: 'Milestone 21',
        dueDate: today, status: 'open', revision: 0 }])
      client.setQueryData(activityKey(null, 8), project.activity)
    }
    const view = (widget: typeof activeProjectsWidget) => render(<widget.View config={widget.defaultConfig()} />, seed)
    expect(view(activeProjectsWidget)).toContain('Project 1 progress')
    const next = view(nextActionsWidget)
    expect(next).toContain('Complete Task 11')
    expect(next).toContain('Project 1')
    expect(view(milestonesWidget)).toContain('Complete milestone Milestone 21')
    expect(view(projectActivityWidget)).toContain('Reached milestone')
    for (const widget of [activeProjectsWidget, nextActionsWidget, milestonesWidget, projectActivityWidget]) {
      expect(widget.decode(1, widget.defaultConfig())).toEqual(widget.defaultConfig())
      expect(widget.decode(1, { title: 'x' })).toBeUndefined()
      expect(render(<widget.View config={widget.defaultConfig()} />)).toContain('Loading')
    }
  })
})

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/tasks.json'
import type { ArchivedTasks, Area, Task, TaskList, TaskOverview } from '../lib/contracts'
import { AreaCard } from '../features/tasks/AreaBoard'
import { ArchivedView } from '../features/tasks/ArchivedView'
import { KanbanBoard } from '../features/tasks/KanbanBoard'
import { archivedKey, historyKey, tasksKey } from '../features/tasks/query'
import { TaskInspector } from '../features/tasks/TaskInspector'
import { TaskRows, type RowContext } from '../features/tasks/TaskRows'
import TasksPage from '../features/tasks/TasksPage'
import { areaGroups } from '../features/tasks/views'

// Render smoke tests: every task surface renders realistic synthetic data
// without throwing, and shows the interactive controls it promises.
const today = '2026-12-15'
const area: Area = { id: '00000000-0000-4000-8000-0000000000a1', name: 'School', color: 'classes', sortOrder: 0, revision: 0 }
const list: TaskList = { id: '00000000-0000-4000-8000-0000000000b1', areaId: area.id, areaName: 'School', name: 'COMP 301', sortOrder: 0, revision: 0 }
const base = fixtures.task as Task
const hw: Task = { ...base, id: '00000000-0000-4000-8000-0000000000c1', listId: list.id, title: 'Finish HW6', tags: ['Deep work'],
  estimateMinutes: 90, plannedDate: today }
const step: Task = { ...base, id: '00000000-0000-4000-8000-0000000000c2', listId: list.id, title: 'Design classes',
  parentTaskId: hw.id, plannedDate: null, dueDate: null, priority: null }
const exam: Task = { ...base, id: '00000000-0000-4000-8000-0000000000c3', listId: list.id, title: 'Review for final', stage: 'doing',
  plannedDate: null, priority: 2 }
const done: Task = { ...base, id: '00000000-0000-4000-8000-0000000000c4', listId: list.id, title: 'Office hours',
  status: 'completed', completedAt: new Date(2026, 11, 15, 10).getTime(), plannedDate: null }
const overview: TaskOverview = {
  areas: [area], lists: [list], tasks: [hw, step, exam, done],
  tags: [{ id: '00000000-0000-4000-8000-0000000000d1', name: 'Deep work' }],
  dependencies: [{ taskId: hw.id, dependsOnTaskId: exam.id }],
}

function render(node: ReactNode, seed?: (client: QueryClient) => void) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  client.setQueryData(tasksKey, overview)
  seed?.(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const context: RowContext = {
  overview, today, onOpen: () => {}, openId: hw.id, focusId: hw.id, selection: new Set([exam.id]),
  toggleSelection: () => {}, onMove: () => {},
}

describe('task surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: `#tasks/${hw.id}` } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders rows with nested subtasks, selection, drag handles and detail chips', () => {
    const html = render(<TaskRows tasks={[hw, step, exam]} context={context} />)
    expect(html).toContain('data-task-row="00000000-0000-4000-8000-0000000000c1"')
    expect(html).toContain('task-row subtask')
    expect(html).toContain('Select Review for final')
    expect(html).toContain('drag-handle')
    expect(html).toContain('Blocked · 1')
    expect(html).toContain('☑ 0/1')
    expect(html).toContain('#Deep work')
    expect(html).toContain('1h 30m')
  })

  it('renders an area card with list sections, progress and actions', () => {
    const [group] = areaGroups(overview, overview.tasks, today)
    const html = render(<AreaCard group={group} areas={[area]} context={context} onView={() => {}} />)
    expect(html).toContain('School actions')
    expect(html).toContain('COMP 301 actions')
    expect(html).toContain('1 / 3')
    expect(html).toContain('Add to COMP 301')
  })

  it('renders the board with three columns and keyboard move controls', () => {
    const html = render(<KanbanBoard overview={overview} tasks={overview.tasks} today={today} openId={null} onOpen={() => {}} />)
    for (const label of ['To do column', 'In progress column', 'Done column', 'Done (complete)', 'Add to In progress']) {
      expect(html).toContain(label)
    }
  })

  it('renders the inspector with every task detail section', () => {
    const html = render(<TaskInspector task={hw} overview={overview} today={today} onClose={() => {}} onOpen={() => {}} />,
      client => client.setQueryData(historyKey(hw.id), [{ id: '00000000-0000-4000-8000-0000000000e1',
        fromStatus: 'open', toStatus: 'completed', changedAt: 1800000000000 }]))
    for (const label of ['Subtask of', 'Board column', 'Someday', 'Estimate', 'Tags', 'Postpone', 'Duplicate',
      'Add a subtask', 'Blocked by', 'Review for final', 'Completion history', 'Completed']) {
      expect(html).toContain(label)
    }
  })

  it('renders the archive with restore and confirmed delete', () => {
    const archived: ArchivedTasks = { areas: [], lists: [], tasks: [{ task: { ...done, id: '00000000-0000-4000-8000-0000000000f1' }, archivedAt: 1 }] }
    const html = render(<ArchivedView overview={overview} focusId={null} />, client => client.setQueryData(archivedKey, archived))
    expect(html).toContain('Restore')
    expect(html).toContain('Delete…')
    const emptyHtml = render(<ArchivedView overview={overview} focusId={null} />,
      client => client.setQueryData(archivedKey, { areas: [], lists: [], tasks: [] }))
    expect(emptyHtml).toContain('Nothing archived')
  })

  it('renders the workspace with a deep-linked inspector open', () => {
    const html = render(<TasksPage />)
    expect(html).toContain('Task views')
    expect(html).toContain('aria-label="Task details"')
    expect(html).toContain('Keyboard')
  })
})

import { QueryClient, QueryObserver, onlineManager } from '@tanstack/react-query'
import { afterEach, describe, expect, it, vi } from 'vitest'
import fixtures from '../../contracts/fixtures/tasks.json'
import {
  isArchivedTasks, isArea, isLocalDate, isTask, isTaskList, isTaskOverview, isTransition,
  type Area, type Task, type TaskList, type TaskOverview,
} from '../lib/contracts'
import { mergeTask, stageOptions, statusOptions, tasksKey, tasksReadOptions } from '../features/tasks/query'
import {
  applyFilters, areaGroups, createDefaults, estimateLabel, kanban, localDate, nest, noFilters, parseEstimate, parseTags,
  postpone, priorityTasks, sections, subtaskProgress, taskIdFromParam, todayFocus, usedTags, viewContains, viewForTask,
} from '../features/tasks/views'
import { parseHash } from '../app/routes'
import { decodeTaskWidget } from '../widgets/registry'

afterEach(() => onlineManager.setOnline(true))

const overviewOf = (tasks: Task[], lists: TaskList[] = [], areas: Area[] = []): TaskOverview =>
  ({ areas, lists, tasks, tags: [], dependencies: [] })

const base = fixtures.task as Task
let counter = 0
function task(patch: Partial<Task>): Task {
  counter += 1
  return { ...base, id: `00000000-0000-4000-8000-${String(counter).padStart(12, '0')}`, priority: null,
    dueDate: null, plannedDate: null, ...patch }
}

describe('task wire contract', () => {
  it('accepts the shared fixture and rejects invalid shapes', () => {
    expect(isTask(fixtures.task)).toBe(true)
    for (const patch of fixtures.invalidTasks) expect(isTask({ ...fixtures.task, ...patch })).toBe(false)
    expect(isTaskOverview(overviewOf([base]))).toBe(true)
    expect(isTaskOverview({ ...overviewOf([]), tasks: [{ ...fixtures.task, revision: -1 }] })).toBe(false)
    // The pre-M1 two-key overview is no longer accepted.
    expect(isTaskOverview({ lists: [], tasks: [fixtures.task] })).toBe(false)
  })

  it('validates local calendar dates without time zone conversion', () => {
    expect(isLocalDate('2028-02-29')).toBe(true)
    expect(isLocalDate('2027-02-29')).toBe(false)
    expect(isLocalDate('2027-1-01')).toBe(false)
    expect(localDate(new Date(2026, 11, 31, 23, 59), 1)).toBe('2027-01-01')
  })
})

describe('task views', () => {
  const today = '2026-12-15'
  const dueFriday = task({ title: 'Report', dueDate: '2026-12-18', plannedDate: '2026-12-16' })
  const plannedToday = task({ title: 'Call', plannedDate: today, priority: 2 })
  const overdue = task({ title: 'Bill', dueDate: '2026-12-10' })
  const earlier = task({ title: 'Stretch', plannedDate: '2026-12-12' })
  const undated = task({ title: 'Someday', priority: 1 })
  const done = task({ title: 'Done', status: 'completed', completedAt: 1, plannedDate: today })
  const all = [dueFriday, plannedToday, overdue, earlier, undated, done]

  it('separates today, overdue and earlier plans without moving them', () => {
    const [od, er, td] = sections(all, 'today', today)
    expect(od.tasks).toEqual([overdue])
    expect(er.tasks).toEqual([earlier])
    expect(td.tasks).toEqual([plannedToday])
    expect(earlier.plannedDate).toBe('2026-12-12')
  })

  it('shows a task planned Wednesday on Tomorrow while its deadline stays Friday', () => {
    expect(sections(all, 'tomorrow', today)[0].tasks).toEqual([dueFriday])
    expect(sections(all, 'upcoming', today)[0].tasks).toEqual([dueFriday])
    expect(dueFriday.dueDate).toBe('2026-12-18')
  })

  it('builds widget and completed views from the same records', () => {
    expect(todayFocus(all, today)).toEqual([plannedToday, overdue])
    expect(priorityTasks(all)).toEqual([undated, plannedToday])
    expect(sections(all, 'completed', today)[0].tasks).toEqual([done])
    expect(createDefaults('today', today)).toEqual({ plannedDate: today })
    expect(createDefaults('tomorrow', today)).toEqual({ plannedDate: '2026-12-16' })
  })
})

describe('task synchronization', () => {
  it('never regresses a task to an older revision', () => {
    const newer = { ...base, revision: 2, title: 'New' }
    const overview = overviewOf([newer])
    expect(mergeTask(overview, { ...base, revision: 1 })).toBe(overview)
    expect(mergeTask(overview, { ...base, revision: 3 })?.tasks[0].revision).toBe(3)
  })

  it('updates two widget observers when one completes a task, offline', async () => {
    onlineManager.setOnline(false)
    const client = new QueryClient()
    const initial = overviewOf([base])
    const completed: Task = { ...base, status: 'completed', completedAt: 1800000000500, revision: 1 }
    let stored = initial
    const options = { ...tasksReadOptions(), queryFn: async () => stored }
    const today = new QueryObserver(client, options)
    const priority = new QueryObserver(client, options)
    const offToday = today.subscribe(() => {})
    const offPriority = priority.subscribe(() => {})
    await vi.waitFor(() => expect(priority.getCurrentResult().data).toEqual(initial))

    let release = () => {}
    const reply = new Promise<void>(resolve => { release = resolve })
    const setStatus = vi.fn(async () => { await reply; stored = overviewOf([completed]); return completed })
    const mutation = client.getMutationCache().build(client, { ...statusOptions(client), mutationFn: setStatus })
    const pending = mutation.execute({ id: base.id, status: 'completed', operationId: crypto.randomUUID() })
    // Optimistic state is visible to both observers before the reply.
    await vi.waitFor(() => expect(today.getCurrentResult().data?.tasks[0].status).toBe('completed'))
    expect(priority.getCurrentResult().data?.tasks[0].status).toBe('completed')
    release()
    await pending
    await vi.waitFor(() => expect(priority.getCurrentResult().data?.tasks[0]).toEqual(completed))
    expect(today.getCurrentResult().data?.tasks[0]).toEqual(completed)
    expect(setStatus).toHaveBeenCalledOnce()
    offToday(); offPriority(); client.clear()
  })

  it('rolls back the optimistic completion when the write fails', async () => {
    const client = new QueryClient()
    client.setQueryData(tasksKey, overviewOf([base]))
    const failing = vi.fn(async () => { throw { code: 'unavailable', retryable: false } })
    const mutation = client.getMutationCache().build(client, { ...statusOptions(client), mutationFn: failing })
    await expect(mutation.execute({ id: base.id, status: 'completed', operationId: crypto.randomUUID() })).rejects.toBeTruthy()
    expect(client.getQueryData<TaskOverview>(tasksKey)?.tasks[0].status).toBe('open')
    client.clear()
  })
})

describe('task widget configuration', () => {
  it('accepts known configs and rejects future or malformed ones', () => {
    expect(decodeTaskWidget(1, { title: 'Today', filter: 'today', limit: 8 })).toEqual({ title: 'Today', filter: 'today', limit: 8 })
    expect(decodeTaskWidget(2, { title: 'Today', filter: 'today', limit: 8 })).toBeUndefined()
    expect(decodeTaskWidget(1, { title: 'Today', filter: 'overdue', limit: 8 })).toBeUndefined()
    expect(decodeTaskWidget(1, { title: 'Today', filter: 'today', limit: 0 })).toBeUndefined()
  })
})

describe('M1 task details contract', () => {
  it('accepts the detailed fixtures shared with Rust and rejects invalid detail fields', () => {
    expect(isTask(fixtures.detailedTask)).toBe(true)
    expect(isArea(fixtures.area)).toBe(true)
    expect(isTaskList(fixtures.list)).toBe(true)
    expect(isTransition(fixtures.transition)).toBe(true)
    for (const patch of fixtures.invalidAreas) expect(isArea({ ...fixtures.area, ...patch })).toBe(false)
    expect(isArea({ ...fixtures.area, color: 'life_admin' })).toBe(true)
    expect(isTaskList({ ...fixtures.list, revision: undefined })).toBe(false)
    expect(isTransition({ ...fixtures.transition, toStatus: 'open' })).toBe(false)
    const overview = {
      areas: [fixtures.area], lists: [fixtures.list], tasks: [fixtures.task, fixtures.detailedTask],
      tags: [{ id: '9c4a5d7b-3f4e-4a0d-8d84-5f0a4e2b1c43', name: 'Learning' }],
      dependencies: [{ taskId: fixtures.task.id, dependsOnTaskId: fixtures.detailedTask.id }],
    }
    expect(isTaskOverview(overview)).toBe(true)
    expect(isTaskOverview({ ...overview, dependencies: [{ taskId: base.id, dependsOnTaskId: base.id }] })).toBe(false)
    expect(isArchivedTasks({ areas: [], lists: [{ list: fixtures.list, archivedAt: 1 }],
      tasks: [{ task: fixtures.task, archivedAt: 2 }] })).toBe(true)
    expect(isArchivedTasks({ areas: [], lists: [], tasks: [fixtures.task] })).toBe(false)
  })

  it('keeps the edit request in step with the task fields', () => {
    const { expectedRevision, ...edit } = fixtures.taskEdit
    expect(expectedRevision).toBe(0)
    for (const [key, value] of Object.entries(edit)) {
      expect(fixtures.detailedTask[key as keyof typeof fixtures.detailedTask]).toEqual(value)
    }
  })
})

describe('task view filters and grouping', () => {
  const today = '2026-12-15'
  const area: Area = { id: '00000000-0000-4000-8000-0000000000a1', name: 'School', color: 'classes', sortOrder: 0, revision: 0 }
  const comp: TaskList = { id: '00000000-0000-4000-8000-0000000000b1', areaId: area.id, areaName: 'School', name: 'COMP 301', sortOrder: 0, revision: 0 }
  const math: TaskList = { ...comp, id: '00000000-0000-4000-8000-0000000000b2', name: 'MATH 383', sortOrder: 1 }
  const hw = task({ title: 'HW6', listId: comp.id, priority: 1, tags: ['Deep work'] })
  const step = task({ title: 'Design', listId: comp.id, parentTaskId: hw.id })
  const exam = task({ title: 'Exam', listId: math.id, priority: 2, stage: 'doing', dueDate: today })
  const parked = task({ title: 'Read paper', listId: math.id, someday: true, tags: ['deep work', 'Reading'] })
  const finished = task({ title: 'Office hours', listId: comp.id, status: 'completed',
    completedAt: new Date(2026, 11, 15, 9).getTime() })
  const old = task({ title: 'Old', listId: comp.id, status: 'completed', completedAt: new Date(2026, 10, 1).getTime() })
  const all = [hw, step, exam, parked, finished, old]
  const lists = [comp, math]

  it('filters by priority, tag (case-insensitive) and area or list', () => {
    expect(applyFilters(all, { ...noFilters, priority: 1 }, lists)).toEqual([hw])
    expect(applyFilters(all, { ...noFilters, priority: 'none' }, lists)).not.toContain(hw)
    expect(applyFilters(all, { ...noFilters, tag: 'DEEP WORK' }, lists)).toEqual([hw, parked])
    expect(applyFilters(all, { ...noFilters, scope: `list:${math.id}` }, lists)).toEqual([exam, parked])
    expect(applyFilters(all, { ...noFilters, scope: `area:${area.id}` }, lists)).toHaveLength(all.length)
    expect(applyFilters(all, { ...noFilters, scope: 'area:00000000-0000-4000-8000-0000000000ff' }, lists)).toEqual([])
    expect(usedTags(all)).toEqual(['Deep work', 'Reading'])
  })

  it('builds Someday, list and area views, nesting subtasks under parents', () => {
    expect(sections(all, 'someday', today)[0].tasks).toEqual([parked])
    const [openSection, doneSection] = sections(all, `list:${comp.id}`, today)
    expect(openSection.tasks).toEqual([hw, step])
    expect(doneSection.tasks).toEqual([finished, old])
    expect(nest(openSection.tasks)).toEqual([{ task: hw, subtasks: [step] }])
    // A subtask whose parent isn't shown stands alone.
    expect(nest([step])).toEqual([{ task: step, subtasks: [] }])
    expect(subtaskProgress(all, hw.id)).toEqual({ done: 0, total: 1 })
    expect(sections(all, `area:${area.id}`, today, lists).map(s => s.label)).toEqual(['COMP 301', 'MATH 383'])
    expect(createDefaults('someday', today)).toEqual({ someday: true })
    expect(createDefaults(`list:${comp.id}`, today)).toEqual({ listId: comp.id })
  })

  it('groups area cards with progress over open and completed-today top-level tasks', () => {
    const [group] = areaGroups({ areas: [area], lists }, all, today)
    expect(group.lists.map(entry => entry.tasks.map(t => t.title))).toEqual([['HW6', 'Design', 'Office hours'], ['Exam', 'Read paper']])
    expect({ done: group.done, total: group.total }).toEqual({ done: 1, total: 4 })
  })

  it('groups the Kanban board by stage with completed tasks as Done', () => {
    const [todo, doing, done] = kanban(all)
    expect(todo.tasks).toEqual([hw, parked])
    expect(doing.tasks).toEqual([exam])
    expect(done.tasks).toEqual([finished, old])
    // Subtasks stay on their parent's card.
    expect(kanban(all).flatMap(column => column.tasks)).not.toContain(step)
  })
})

describe('quick postponement', () => {
  it('computes tomorrow, next Monday and Someday without touching deadlines', () => {
    expect(postpone('tomorrow', '2026-12-15')).toEqual({ plannedDate: '2026-12-16', someday: false })
    expect(postpone('tomorrow', '2026-12-31')).toEqual({ plannedDate: '2027-01-01', someday: false })
    expect(postpone('next_week', '2026-12-15')).toEqual({ plannedDate: '2026-12-21', someday: false }) // Tuesday
    expect(postpone('next_week', '2026-12-20').plannedDate).toBe('2026-12-21') // Sunday
    expect(postpone('next_week', '2026-12-21').plannedDate).toBe('2026-12-28') // Monday
    expect(postpone('next_week', '2026-12-31').plannedDate).toBe('2027-01-04')
    expect(postpone('next_week', '2027-03-26').plannedDate).toBe('2027-03-29') // across a DST change
    expect(postpone('someday', '2026-12-15')).toEqual({ plannedDate: null, someday: true })
    expect(Object.keys(postpone('tomorrow', '2026-12-15'))).not.toContain('dueDate')
  })

  it('parses estimates and tags for the inspector', () => {
    expect(parseEstimate('90')).toBe(90)
    expect(parseEstimate('1h 30m')).toBe(90)
    expect(parseEstimate('1.5h')).toBe(90)
    expect(parseEstimate('45m')).toBe(45)
    expect(parseEstimate('')).toBeNull()
    expect(parseEstimate('0')).toBeUndefined()
    expect(parseEstimate('soon')).toBeUndefined()
    expect(parseEstimate('200h')).toBeUndefined()
    expect(estimateLabel(90)).toBe('1h 30m')
    expect(estimateLabel(60)).toBe('1h')
    expect(parseTags(' a, ,b ,')).toEqual(['a', 'b'])
  })
})

describe('task deep links', () => {
  const id = '6f1d2a4e-0c1b-4d7a-9a51-2c7d1b9e8f10'
  it('parses #tasks/<id> and rejects malformed ids', () => {
    const location = parseHash(`#tasks/${id}`, false)
    expect(location).toEqual({ route: 'tasks', param: id })
    expect(taskIdFromParam(location.param)).toBe(id)
    expect(taskIdFromParam('not-an-id')).toBeNull()
    expect(taskIdFromParam(id.toUpperCase())).toBeNull()
    expect(taskIdFromParam(null)).toBeNull()
  })

  it('selects a view that contains the linked task, keeping the current one when it does', () => {
    const today = '2026-12-15'
    const planned = task({ plannedDate: today })
    const later = task({ plannedDate: '2027-02-01' })
    const done = task({ status: 'completed', completedAt: 1 })
    const parked = task({ someday: true })
    expect(viewForTask(planned, 'all', today)).toBe('all')
    expect(viewForTask(planned, 'someday', today)).toBe('today')
    expect(viewForTask(later, 'upcoming', today)).toBe('upcoming')
    expect(viewForTask(later, 'today', today)).toBe(`list:${later.listId}`)
    expect(viewForTask(done, 'today', today)).toBe('completed')
    expect(viewForTask(parked, 'today', today)).toBe('someday')
    expect(viewContains('board', planned, today)).toBe(true)
  })
})

describe('kanban stage synchronization', () => {
  it('moves a card optimistically and rolls back when the write fails', async () => {
    const client = new QueryClient()
    client.setQueryData(tasksKey, overviewOf([base]))
    let seen: string | undefined
    const failing = vi.fn(async () => {
      seen = client.getQueryData<TaskOverview>(tasksKey)?.tasks[0].stage
      throw { code: 'unavailable', retryable: false }
    })
    const mutation = client.getMutationCache().build(client, { ...stageOptions(client), mutationFn: failing })
    await expect(mutation.execute({ id: base.id, stage: 'doing' })).rejects.toBeTruthy()
    expect(seen).toBe('doing')
    expect(client.getQueryData<TaskOverview>(tasksKey)?.tasks[0].stage).toBe('todo')
    client.clear()
  })
})

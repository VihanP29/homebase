import { QueryClient, QueryObserver, onlineManager } from '@tanstack/react-query'
import { afterEach, describe, expect, it, vi } from 'vitest'
import fixtures from '../../contracts/fixtures/tasks.json'
import { isLocalDate, isTask, isTaskOverview, type Task, type TaskOverview } from '../lib/contracts'
import { mergeTask, statusOptions, tasksKey, tasksReadOptions } from '../features/tasks/query'
import { createDefaults, localDate, priorityTasks, sections, todayFocus } from '../features/tasks/views'
import { decodeTaskWidget } from '../widgets/registry'

afterEach(() => onlineManager.setOnline(true))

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
    expect(isTaskOverview({ lists: [], tasks: [fixtures.task] })).toBe(true)
    expect(isTaskOverview({ lists: [], tasks: [{ ...fixtures.task, revision: -1 }] })).toBe(false)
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
    const overview: TaskOverview = { lists: [], tasks: [newer] }
    expect(mergeTask(overview, { ...base, revision: 1 })).toBe(overview)
    expect(mergeTask(overview, { ...base, revision: 3 })?.tasks[0].revision).toBe(3)
  })

  it('updates two widget observers when one completes a task, offline', async () => {
    onlineManager.setOnline(false)
    const client = new QueryClient()
    const initial: TaskOverview = { lists: [], tasks: [base] }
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
    const setStatus = vi.fn(async () => { await reply; stored = { lists: [], tasks: [completed] }; return completed })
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
    client.setQueryData(tasksKey, { lists: [], tasks: [base] })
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

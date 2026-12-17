import { describe, expect, it } from 'vitest'
import {
  isActivityItem, isCalendarMilestone, isMilestone, isPhase, isProjectDetail, isProjectSummary, isProjectTask,
  isProjectsOverview, isTaskProject,
} from '../features/projects/contracts'
import { markTask } from '../features/projects/query'
import {
  activityLabel, artFor, artPalette, dueLabel, editFrom, lastWorkedLabel, nextActions, parseProjectParam, progressLabel,
  projectsInTab, roadmap, tabCounts,
} from '../features/projects/rules'
import { milestoneWindow } from '../features/projects/widgets'
import { at, detail, id, milestone, phase, summary, task } from './project-fixtures'

describe('project contracts', () => {
  it('accepts valid records and rejects drift', () => {
    expect(isProjectSummary(summary(1))).toBe(true)
    expect(isProjectsOverview({ projects: [summary(1), summary(2, { archivedAt: at })] })).toBe(true)
    expect(isProjectSummary({ ...summary(1), extra: 1 })).toBe(false)
    expect(isProjectSummary({ ...summary(1), status: 'paused' })).toBe(false)
    expect(isProjectSummary({ ...summary(1), progress: { mode: 'tasks', done: 3, total: 2, percent: 100 } })).toBe(false)
    expect(isProjectSummary({ ...summary(1), manualProgress: 101 })).toBe(false)
    expect(isProjectSummary({ ...summary(1), name: ' ' })).toBe(false)
    expect(isMilestone(milestone(1, { status: 'done', completedAt: at }))).toBe(true)
    expect(isMilestone(milestone(1, { status: 'done' }))).toBe(false)
    expect(isMilestone(milestone(1, { dueDate: '2027-02-30' }))).toBe(false)
    expect(isProjectTask(task(1, { completed: true }))).toBe(false)
    expect(isProjectTask(task(1, { blockedBy: [{ id: 'x', title: 'y' }] }))).toBe(false)
    expect(isPhase(phase(1, { startDate: '2027-03-01', endDate: '2027-02-01' }))).toBe(false)
    expect(isProjectDetail(detail())).toBe(true)
    expect(isProjectDetail(detail({ tasks: [task(1, { projectId: id(2) })] }))).toBe(false)
    expect(isProjectDetail(detail({ resources: [{ id: id(71), kind: 'link', title: 'x', url: null }] }))).toBe(false)
    expect(isActivityItem(detail().activity[0])).toBe(true)
    expect(isCalendarMilestone({ id: id(1), projectId: id(2), projectName: 'Siamux', title: 'Lifecycle', dueDate: '2027-02-01', status: 'open', revision: 0 })).toBe(true)
    expect(isCalendarMilestone({ id: id(1), projectId: id(2), projectName: 'Siamux', title: 'Lifecycle', dueDate: null, status: 'open', revision: 0 })).toBe(false)
    expect(isTaskProject({ taskId: id(1), projectId: null, milestoneId: null, revision: 3 })).toBe(true)
    expect(isTaskProject({ taskId: id(1), projectId: null, milestoneId: id(2), revision: 3 })).toBe(false)
  })
})

describe('project rules', () => {
  const projects = [summary(1), summary(2, { status: 'on_hold' }), summary(3, { status: 'active', archivedAt: at }), summary(4)]

  it('filters status tabs and keeps archived projects in Archived only', () => {
    expect(projectsInTab(projects, 'active').map(p => p.id)).toEqual([id(1), id(4)])
    expect(projectsInTab(projects, 'archived').map(p => p.id)).toEqual([id(3)])
    expect(tabCounts(projects)).toEqual({ active: 2, planned: 0, on_hold: 1, someday: 0, completed: 0, archived: 1 })
  })

  it('parses project deep links', () => {
    expect(parseProjectParam(null)).toBeNull()
    expect(parseProjectParam('nope')).toBeNull()
    expect(parseProjectParam(id(1))).toEqual({ projectId: id(1), tab: 'overview' })
    expect(parseProjectParam(`${id(1)}/milestones`)).toEqual({ projectId: id(1), tab: 'milestones' })
    expect(parseProjectParam(`${id(1)}/board`)).toEqual({ projectId: id(1), tab: 'overview' })
    expect(parseProjectParam(`${id(1)}/unknown`)).toEqual({ projectId: id(1), tab: 'overview' })
  })

  it('labels last worked by local calendar day', () => {
    const now = new Date(2027, 0, 10, 9).getTime()
    expect(lastWorkedLabel(null, now)).toBe('Not worked on yet')
    expect(lastWorkedLabel(new Date(2027, 0, 10, 1).getTime(), now)).toBe('Last worked on today')
    expect(lastWorkedLabel(new Date(2027, 0, 9, 23).getTime(), now)).toBe('Last worked on yesterday')
    expect(lastWorkedLabel(new Date(2027, 0, 8, 12).getTime(), now)).toBe('Last worked on 2 days ago')
    expect(lastWorkedLabel(new Date(2026, 10, 1).getTime(), now)).toMatch(/^Last worked on .*2026/)
  })

  it('places milestones into phases by due date', () => {
    const phases = [phase(1, { startDate: '2027-01-01', endDate: '2027-01-31' }), phase(2, { startDate: '2027-02-01' }), phase(3)]
    const groups = roadmap(phases, [
      milestone(11, { dueDate: '2027-01-15' }), milestone(12, { dueDate: '2027-03-01' }), milestone(13),
      milestone(14, { dueDate: '2026-12-01' }), milestone(15, { dueDate: '2027-01-20', archivedAt: at }),
    ])
    expect(groups.map(group => [group.phase?.id ?? null, group.milestones.map(m => m.id)])).toEqual([
      [id(1), [id(11)]], [id(2), [id(12)]], [id(3), []], [null, [id(13), id(14)]],
    ])
    expect(roadmap([], [])).toEqual([{ phase: null, milestones: [] }])
    expect(roadmap([phase(1)], [])).toHaveLength(1)
  })

  it('orders next actions: pinned, then priority, then deadline', () => {
    const list = nextActions([
      summary(1, { nextAction: { taskId: id(11), title: 'Low', priority: 3, dueDate: null, pinned: false } }),
      summary(2, { nextAction: { taskId: id(12), title: 'High late', priority: 1, dueDate: '2027-03-01', pinned: false } }),
      summary(3, { nextAction: { taskId: id(13), title: 'High soon', priority: 1, dueDate: '2027-02-01', pinned: false } }),
      summary(4, { nextAction: { taskId: id(14), title: 'Pinned', priority: null, dueDate: null, pinned: true } }),
      summary(5, { status: 'on_hold' }), summary(6, { archivedAt: at }), summary(7, { nextAction: null }),
    ])
    expect(list.map(item => item.action.title)).toEqual(['Pinned', 'High soon', 'High late', 'Low'])
  })

  it('formats progress, due dates, activity and cover art', () => {
    expect(progressLabel(summary(1))).toBe('1 / 2 tasks')
    expect(progressLabel(summary(1, { progress: { mode: 'milestones', done: 0, total: 0, percent: 0 } }))).toBe('No milestones yet')
    expect(progressLabel(summary(1, { progress: { mode: 'manual', done: 40, total: 100, percent: 40 } }))).toBe('40%')
    expect(dueLabel('2027-01-10', '2027-01-10')).toBe('Due today')
    expect(dueLabel('2027-01-09', '2027-01-10')).toMatch(/^Overdue/)
    expect(activityLabel({ eventType: 'project.milestone_completed' })).toBe('Reached milestone')
    expect(activityLabel({ eventType: 'something.new' })).toBe('Updated')
    expect(artFor(id(1))).toBe(artFor(id(1)))
    expect(artPalette).toContain(artFor(id(2)))
    expect(editFrom(summary(1))).toEqual({
      id: id(1), expectedRevision: 0, name: 'Project 1', description: 'Durable dispatch', status: 'active', areaId: null,
      progressMode: 'tasks', manualProgress: null, pinnedTaskId: null, coverAttachmentId: null,
    })
  })

  it('marks a task optimistically only in the project that has it', () => {
    const before = detail()
    const after = markTask(before, { id: id(11), completed: true })!
    expect(after.tasks[0].completed).toBe(true)
    expect(after.tasks[0].completedAt).not.toBeNull()
    expect(markTask(before, { id: id(99), completed: true })).toBe(before)
    expect(markTask(undefined, { id: id(11), completed: true })).toBeUndefined()
  })

  it('covers overdue and the next 30 days in the milestones widget', () => {
    expect(milestoneWindow('2027-01-10')).toEqual({ from: '2026-01-10', to: '2027-02-10' })
  })
})

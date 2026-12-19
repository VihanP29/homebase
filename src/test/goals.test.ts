import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/goals.json'
import {
  isGoal, isGoalCreateResult, isGoalsOverview, isHabit, isHabitHistory, isHabitResult, type Goal, type Habit, type HabitHistory,
} from '../features/goals/contracts'
import { goalFields, habitFields, emptyGoal, emptyHabit } from '../features/goals/forms'
import {
  dailyTarget, daysOf, frequencyText, goalsMessage, habitsForToday, heatColumns, heatLevel, historyRange, maskOf,
  mergeGoal, mergeHabit, nextCount, progressText, sortGoals, statusLabels, streakText, weekSummary,
} from '../features/goals/logic'
import { decodeGoalsWidget, decodeHabitsToday } from '../features/goals/widgets'

// Synthetic data only.
const goal = fixtures.goal as Goal
const target = fixtures.targetGoal as Goal
const habit = fixtures.habit as Habit
const paused = fixtures.pausedHabit as Habit
const weekly = fixtures.weeklyHabit as Habit
const history = fixtures.history as HabitHistory

describe('goal and habit contracts', () => {
  it('accepts the shared fixtures and rejects invalid shapes', () => {
    for (const entry of [goal, target]) expect(isGoal(entry)).toBe(true)
    for (const entry of [habit, paused, weekly]) expect(isHabit(entry), entry.name).toBe(true)
    expect(isHabitHistory(history)).toBe(true)
    expect(isGoalsOverview({ goals: [goal, target], habits: [habit, paused] })).toBe(true)
    expect(isGoalsOverview({ goals: [goal] })).toBe(false)
    for (const patch of fixtures.invalidGoals) expect(isGoal({ ...goal, ...patch }), JSON.stringify(patch)).toBe(false)
    for (const patch of fixtures.invalidHabits) expect(isHabit({ ...habit, ...patch }), JSON.stringify(patch)).toBe(false)
    const { revision: _revision, ...missing } = goal
    expect(isGoal(missing)).toBe(false)
    expect(isGoalCreateResult({ goal, created: true })).toBe(true)
    expect(isHabitResult({ habit, changed: true, remindersChanged: false })).toBe(true)
    expect(isHabitResult({ habit, changed: true })).toBe(false)
  })
})

describe('goal and habit logic', () => {
  it('describes frequencies and weekday masks', () => {
    expect(maskOf(daysOf(21))).toBe(21)
    expect(daysOf(21)).toEqual([true, false, true, false, true, false, false])
    expect(frequencyText(habit)).toBe('Mon, Wed, Fri')
    expect(frequencyText(paused)).toBe('Every day')
    expect(frequencyText(weekly)).toBe('3 times a week')
    expect(frequencyText({ frequency: 'daily', targetCount: 2, weekdays: 127 })).toBe('Twice a day')
  })

  it('counts check-offs up to the day target, then unlogs', () => {
    expect(nextCount(habit, 0)).toBe(1)
    expect(nextCount(habit, 1)).toBeNull()
    const water = { frequency: 'daily' as const, targetCount: 3 }
    expect([0, 1, 2, 3].map(count => nextCount(water, count))).toEqual([1, 2, 3, null])
    // A weekly habit's day is done with one log.
    expect(dailyTarget(weekly)).toBe(1)
    expect(nextCount(weekly, 1)).toBeNull()
  })

  it('shows streaks only when enabled and never uses failure words', () => {
    expect(streakText(habit)).toBe('1 day in a row')
    expect(streakText(paused)).toBeNull()
    expect(streakText({ ...weekly, showStreak: true, streak: 2 })).toBe('2 weeks in a row')
    expect(weekSummary(weekly)).toBe('2 of 3 this week')
    expect(weekSummary(habit)).toBe('1 day done this week')
    for (const label of Object.values(statusLabels)) expect(label).not.toMatch(/miss|fail|broke|overdue/i)
  })

  it('lists today’s habits without paused or archived ones', () => {
    const archived = { ...habit, id: '5a1b2c3d-4e5f-4a60-8b1c-2d3e4f5a6b99', archivedAt: 1 }
    expect(habitsForToday([paused, habit, archived, weekly]).map(entry => entry.name)).toEqual(['Morning run', 'Gym'])
  })

  it('formats progress for every mode', () => {
    expect(progressText(goal)).toBe('1 of 2 linked done')
    expect(progressText(target)).toBe('4 of 12 chapters')
    expect(progressText({ ...goal, progressMode: 'manual', progress: { percent: 40, done: null, total: null } })).toBe('40%')
    expect(progressText({ ...goal, progressMode: 'none' })).toBe('No progress measure')
    expect(progressText({ ...goal, progress: { percent: null, done: 0, total: 0 } })).toContain('Link tasks')
  })

  it('merges by revision and keeps reached goals after active ones', () => {
    const overview = { goals: [goal, target], habits: [habit] }
    const reached = { ...target, state: 'achieved' as const, achievedAt: 5, revision: 1 }
    expect(mergeGoal(overview, reached)!.goals.map(entry => entry.id)).toEqual([goal.id, target.id])
    expect(sortGoals([{ ...goal, state: 'achieved', achievedAt: 1 }, target])[0].id).toBe(target.id)
    expect(mergeGoal(overview, { ...goal, title: 'Old', revision: 1 })!.goals[0].title).toBe(goal.title)
    // Logs never bump a habit's revision: the same revision takes the new derived fields.
    expect(mergeHabit(overview, { ...habit, todayCount: 1 })!.habits[0].todayCount).toBe(1)
    expect(mergeGoal(undefined, goal)).toBeUndefined()
  })

  it('lays out the heatmap Monday first with levels', () => {
    const columns = heatColumns(history.days, 1)
    expect(columns).toHaveLength(2)
    expect(columns[0]).toHaveLength(7)
    expect(columns[1][0].date).toBe('2027-01-04')
    expect(columns[1][0].level).toBe(4)
    expect(heatLevel({ date: '2027-01-04', count: 1, status: 'partial' }, 3)).toBe(1)
    expect(heatLevel({ date: '2027-01-04', count: 2, status: 'partial' }, 3)).toBe(2)
    expect(historyRange('2027-01-06')).toEqual({ from: '2026-07-13', to: '2027-01-10' })
  })

  it('names the refused field', () => {
    expect(goalsMessage({ code: 'validation', field: 'weekdays', retryable: false })).toBe('Choose at least one weekday.')
    expect(goalsMessage({ code: 'validation', field: 'state', retryable: false })).toContain('Resume')
    expect(goalsMessage({ code: 'validation', field: 'targetValue', retryable: false })).toContain('target value')
    expect(goalsMessage({ code: 'conflict', retryable: false })).toContain('changed elsewhere')
  })

  it('builds wire fields from drafts', () => {
    const fields = goalFields({ ...emptyGoal('health'), title: 'Run', progressMode: 'target', targetValue: '21', unit: ' km ' }, null)
    expect(fields).toMatchObject({ title: 'Run', category: 'health', targetValue: 21, currentValue: null, unit: 'km', targetDate: null })
    expect(goalFields({ ...emptyGoal(), manualProgress: 'abc' }, null).manualProgress).toBe(-1)
    const draft = { ...emptyHabit(), name: 'Gym', frequency: 'days' as const, weekdays: daysOf(9) }
    expect(habitFields(draft, null)).toMatchObject({ weekdays: 9, targetCount: 1, reminderTime: null, showStreak: false })
    expect(habitFields({ ...draft, frequency: 'daily' }, null).weekdays).toBe(127)
    expect(emptyHabit().showStreak).toBe(false)
  })

  it('decodes widget configs strictly', () => {
    expect(decodeHabitsToday(1, { title: 'Habits today', limit: 6 })).toEqual({ title: 'Habits today', limit: 6 })
    expect(decodeHabitsToday(2, { title: 'Habits today', limit: 6 })).toBeUndefined()
    expect(decodeHabitsToday(1, { title: 'Habits', limit: 0 })).toBeUndefined()
    expect(decodeGoalsWidget(1, { title: 'Goals', limit: 4, includePaused: false })).toBeDefined()
    expect(decodeGoalsWidget(1, { title: 'Goals', limit: 4 })).toBeUndefined()
  })
})

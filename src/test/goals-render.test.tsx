import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/goals.json'
import type { Goal, GoalsOverview, Habit, HabitHistory } from '../features/goals/contracts'
import { AddGoal, AddHabit } from '../features/goals/forms'
import { GoalDetail } from '../features/goals/GoalDetail'
import GoalsPage from '../features/goals/GoalsPage'
import { HabitDetail } from '../features/goals/HabitDetail'
import { historyRange } from '../features/goals/logic'
import { historyKey, overviewKey } from '../features/goals/query'
import { GoalsWidget, HabitsTodayWidget } from '../features/goals/widgets'

// Render smoke tests with synthetic data: every goals surface renders its
// controls and its empty and loading states, without failure language.
const goal = fixtures.goal as Goal
const target = fixtures.targetGoal as Goal
const habit = fixtures.habit as Habit
const paused = fixtures.pausedHabit as Habit
const history = fixtures.history as HabitHistory
const overview: GoalsOverview = { goals: [goal, target], habits: [habit, paused] }

function render(node: ReactNode, data: GoalsOverview | null = overview) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  if (data) client.setQueryData(overviewKey, data)
  const range = historyRange(habit.today)
  client.setQueryData(historyKey(habit.id, range.from, range.to), history)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const gentle = (html: string) => {
  for (const word of ['Missed', 'missed', 'Failed', 'failed', 'Overdue', 'overdue', 'Broken', 'broke']) {
    expect(html, word).not.toContain(word)
  }
}

describe('goals surfaces render', () => {
  const saved = globalThis.location
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  describe('with a goal open', () => {
    beforeAll(() => { Object.assign(globalThis, { location: { hash: `#goals/${goal.id}` } }) })
    it('renders the workspace with tabs, goals, the habit week and the open goal', () => {
      const html = render(<GoalsPage />)
      for (const text of ['Goals &amp; Habits', '+ Add', 'Goals', 'Habits', 'This week', 'Run a half marathon',
        'Improve system design', '4 of 12 chapters', 'Morning run', 'Read', 'Mark reached', 'Pause', 'Set aside',
        'Archive', 'Linked', 'Buy running shoes', 'Unlink Marathon plan', 'Link', 'Save']) {
        expect(html, text).toContain(text)
      }
      expect(html).toContain('aria-current="true"')
      expect(html).toContain('role="progressbar"')
      gentle(html)
    })
  })

  describe('with a habit open', () => {
    beforeAll(() => { Object.assign(globalThis, { location: { hash: `#goals/habit/${habit.id}` } }) })
    it('renders the habit list, the heatmap, pauses and the streak', () => {
      const html = render(<GoalsPage />)
      for (const text of ['Mon, Wed, Fri', '1 day in a row', 'Reminder at 07:30', 'History', 'Pauses', 'Pause',
        'last 26 weeks', 'Run a half marathon', 'Show a streak']) {
        expect(html, text).toContain(text)
      }
      gentle(html)
    })
  })

  it('renders details for paused, archived and reached records', () => {
    const pausedHtml = render(<HabitDetail habit={paused} goals={[goal]} onClose={() => {}} />)
    expect(pausedHtml).toContain('Resume')
    expect(pausedHtml).toContain('Paused days never count')
    expect(pausedHtml).not.toContain('in a row')
    const archived = render(<HabitDetail habit={{ ...habit, archivedAt: 1 }} goals={[]} onClose={() => {}} />)
    expect(archived).toContain('Restore')
    expect(archived).toContain('Not linked to a goal')
    const reached = render(<GoalDetail goal={{ ...goal, state: 'achieved', achievedAt: 1798000000000 }} habits={[habit]} onClose={() => {}} />)
    expect(reached).toContain('Make active again')
    expect(reached).not.toContain('Mark reached')
    gentle(pausedHtml + archived + reached)
  })

  it('shows loading and empty states', () => {
    Object.assign(globalThis, { location: { hash: '#goals' } })
    expect(render(<GoalsPage />, null)).toContain('Loading goals and habits…')
    const empty = render(<GoalsPage />, { goals: [], habits: [] })
    expect(empty).toContain('No goals yet')
    expect(empty).toContain('No habits yet')
  })

  it('renders the create forms', () => {
    const goalForm = render(<AddGoal />)
    for (const text of ['Category', 'Target date (optional)', 'Progress', 'Add goal']) expect(goalForm).toContain(text)
    const habitForm = render(<AddHabit />)
    for (const text of ['How often', 'Reminder (optional)', 'Time zone', 'Show a streak', 'Add habit']) expect(habitForm).toContain(text)
    expect(habitForm).not.toContain('checked=""')
  })

  it('renders the Home widgets with data, empty and loading states', () => {
    const today = render(<HabitsTodayWidget config={{ title: 'Habits today', limit: 5 }} />)
    expect(today).toContain('Mark Morning run done today')
    expect(today).toContain('1 day in a row')
    expect(today).not.toContain('>Read<')
    expect(render(<HabitsTodayWidget config={{ title: 'x', limit: 5 }} />, { goals: [], habits: [] })).toContain('No habits yet')
    expect(render(<HabitsTodayWidget config={{ title: 'x', limit: 5 }} />, null)).toContain('Loading habits…')
    const goals = render(<GoalsWidget config={{ title: 'Goals', limit: 4, includePaused: false }} />)
    expect(goals).toContain('Run a half marathon')
    expect(goals).toContain('1 of 2 linked done')
    expect(render(<GoalsWidget config={{ title: 'x', limit: 4, includePaused: false }} />, { goals: [], habits: [] }))
      .toContain('No active goals')
    gentle(today + goals)
  })
})

import { describe, expect, it } from 'vitest'
import { isDayOverview, isFocusSession, isReviewResult, type DayOverview, type FocusSession, type ReviewCandidate } from '../features/planner/contracts'
import { elapsedMs, focusTotals, formatClock, isDue, remainingMs } from '../features/planner/focus'
import { formatMinutes } from '../features/planner/geometry'
import { mergeSession } from '../features/planner/query'
import { checkDraft, initialDraft, isReady } from '../features/planner/review'
import { exactTitle } from '../features/planner/widgets'

const id = (n: number) => `6f1c2a40-0000-4000-8000-${String(n).padStart(12, '0')}`
const session: FocusSession = {
  id: id(1), taskId: null, blockId: null, title: 'Focus', mode: 'pomodoro', plannedMinutes: 25, state: 'running',
  startedAt: 1_000_000, pausedAt: null, pausedMs: 0, endedAt: null, localDate: '2027-01-13', timeZone: 'UTC', note: '', revision: 0, actualMinutes: 0,
}
const day: DayOverview = {
  date: '2027-01-13', timeZone: 'UTC',
  plan: { date: '2027-01-13', availableStartMinute: 540, availableEndMinute: 1080, notes: '', priorities: [id(9)], revision: 0 },
  tray: [{ areaId: id(2), name: 'Classes', color: 'classes', tasks: [{
    id: id(3), title: 'HW6', listId: id(4), areaId: id(2), priority: 1, dueDate: '2027-01-15', plannedDate: '2027-01-13',
    estimateMinutes: 90, revision: 2, reason: 'planned',
  }] }],
  totals: { dayMinutes: 1440, availableMinutes: 540, plannedMinutes: 120, unscheduledMinutes: 90, unestimatedTasks: 0, committedMinutes: 210, freeMinutes: 330, overloaded: false, actualMinutes: 25 },
  suggestions: [], breakdown: [{ areaId: null, name: 'Other', color: null, plannedMinutes: 120, actualMinutes: 25 }],
  focus: { active: session, sessions: [session] },
  review: { unfinished: [], completed: [], reviews: [] },
}

describe('planner contract', () => {
  it('accepts a valid day and rejects malformed parts', () => {
    expect(isDayOverview(day)).toBe(true)
    expect(isDayOverview({ ...day, totals: { ...day.totals, overloaded: 'no' } })).toBe(false)
    expect(isDayOverview({ ...day, plan: { ...day.plan, availableEndMinute: 500 } })).toBe(false)
    expect(isFocusSession({ ...session, state: 'paused' })).toBe(false)
    expect(isFocusSession({ ...session, state: 'paused', pausedAt: 2_000_000 })).toBe(true)
    expect(isFocusSession({ ...session, mode: 'nap' })).toBe(false)
    const review = { id: id(5), date: '2027-01-13', timeZone: 'UTC', reflection: '', plannedMinutes: 0, actualMinutes: 0, createdAt: 1, items: [
      { taskId: null, taskTitle: 'HW6', outcome: 'rolled', rolledTo: '2027-01-14', previousPlannedDate: '2027-01-13' },
    ] }
    expect(isReviewResult({ review, changed: true, tasksChanged: true })).toBe(true)
    expect(isReviewResult({ review: { ...review, items: [{ ...review.items[0], rolledTo: null }] }, changed: true, tasksChanged: true })).toBe(false)
  })

  it('merges focus results without regressing and clears a finished active session', () => {
    const paused = { ...session, state: 'paused' as const, pausedAt: 2_000_000, revision: 1 }
    expect(mergeSession(day, { session: paused, changed: true })?.focus.active).toEqual(paused)
    const stale = mergeSession({ ...day, focus: { active: paused, sessions: [paused] } }, { session, changed: false })
    expect(stale?.focus.active).toEqual(paused)
    const done = { ...session, state: 'completed' as const, endedAt: 3_000_000, revision: 2 }
    const merged = mergeSession(day, { session: done, changed: true })
    expect(merged?.focus.active).toBeNull()
    expect(merged?.focus.sessions[0]).toEqual(done)
  })
})

describe('focus timer math', () => {
  it('counts focused time without pauses and formats the clock', () => {
    const now = session.startedAt + 10 * 60_000
    expect(elapsedMs(session, now)).toBe(600_000)
    expect(remainingMs(session, now)).toBe(15 * 60_000)
    const paused = { ...session, state: 'paused' as const, pausedAt: session.startedAt + 5 * 60_000, pausedMs: 60_000 }
    expect(elapsedMs(paused, now)).toBe(4 * 60_000)
    expect(isDue(session, session.startedAt + 25 * 60_000)).toBe(true)
    expect(isDue(paused, session.startedAt + 99 * 60_000)).toBe(false)
    expect(formatClock(25 * 60_000)).toBe('25:00')
    expect(formatClock(1)).toBe('00:01')
    expect(formatClock(65 * 60_000)).toBe('1:05:00')
    const totals = focusTotals([{ ...session, actualMinutes: 20 }, { ...session, id: id(7), mode: 'short_break', plannedMinutes: 5, actualMinutes: 5 },
      { ...session, id: id(8), state: 'skipped', actualMinutes: 3 }])
    expect(totals).toEqual({ sessions: 1, plannedMinutes: 25, actualMinutes: 20 })
    expect(formatMinutes(45)).toBe('45 min')
    expect(formatMinutes(390)).toBe('6.5 h')
  })
})

describe('end-of-day review draft', () => {
  const candidates: ReviewCandidate[] = [
    { taskId: id(3), title: 'HW6', areaId: id(2), plannedDate: '2027-01-13', dueDate: null, revision: 4, plannedMinutes: 60 },
    { taskId: id(6), title: 'Notes', areaId: id(2), plannedDate: '2027-01-13', dueDate: null, revision: 1, plannedMinutes: 0 },
  ]
  it('requires an explicit choice for every unfinished task and a later roll date', () => {
    const draft = initialDraft(candidates, '2027-01-13')
    expect(draft[id(3)]).toEqual({ choice: null, rollTo: '2027-01-14' })
    expect(isReady(checkDraft(draft, candidates, '2027-01-13'))).toBe(false)
    draft[id(3)] = { choice: 'roll', rollTo: '2027-01-13' }
    draft[id(6)] = { choice: 'keep', rollTo: '2027-01-14' }
    const invalid = checkDraft(draft, candidates, '2027-01-13')
    expect(invalid.invalidDates).toEqual([id(3)])
    draft[id(3)] = { choice: 'roll', rollTo: '2027-01-20' }
    const check = checkDraft(draft, candidates, '2027-01-13')
    expect(isReady(check)).toBe(true)
    expect(check.decisions).toEqual([
      { taskId: id(3), expectedRevision: 4, choice: 'roll', rollTo: '2027-01-20' },
      { taskId: id(6), expectedRevision: 1, choice: 'keep' },
    ])
    expect(initialDraft(candidates.slice(1), '2027-01-13', draft)).toEqual({ [id(6)]: draft[id(6)] })
  })
})

describe('planner widgets', () => {
  it('decodes focus timer configs strictly', () => {
    expect(exactTitle(1, { title: 'Focus' })).toEqual({ title: 'Focus' })
    expect(exactTitle(1, { title: '' })).toBeUndefined()
    expect(exactTitle(2, { title: 'Focus' })).toBeUndefined()
    expect(exactTitle(1, { title: 'Focus', extra: 1 })).toBeUndefined()
  })
})

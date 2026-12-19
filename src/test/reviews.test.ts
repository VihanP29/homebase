import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/reviews.json'
import {
  isComparison, isDailyExtras, isObjectives, isOverview, isPriority, isReview, isReviewView, isSnapshot,
  type Candidate, type Comparison, type Priority, type ReviewView, type Snapshot,
} from '../features/reviews/contracts'
import { focusLine } from '../features/reviews/DailyReviewExtras'
import {
  addPriority, addWrittenHighlight, availableCandidates, compareRows, hoursLabel, isDone, movePriority, nextMonday,
  priorityInputs, removePriority, reviewMessage, toggleSection, toggleSuggestion, weekLabel,
} from '../features/reviews/logic'
import { parseResetParam } from '../features/reviews/WeeklyResetPage'
import { decodeObjectives } from '../features/reviews/widgets'

// Synthetic data only (generated from the Rust module, see reviews/tests.rs).
const draft = fixtures.draft as unknown as ReviewView
const completed = fixtures.completed as unknown as ReviewView
const id = (n: number) => `9a1b2c3d-4e5f-4a60-8b1c-2d3e4f5a6b${String(n).padStart(2, '0')}`

describe('weekly reset contracts', () => {
  it('accepts the shared fixtures', () => {
    expect(isReviewView(draft)).toBe(true)
    expect(isReviewView(completed)).toBe(true)
    expect(isSnapshot(completed.snapshot)).toBe(true)
    expect(isOverview(fixtures.overview)).toBe(true)
    expect(isObjectives(fixtures.objectives)).toBe(true)
    expect(isDailyExtras(fixtures.daily)).toBe(true)
  })

  it('rejects drifted or inconsistent shapes', () => {
    expect(isReviewView({ ...draft, snapshot: completed.snapshot })).toBe(false)
    expect(isReviewView({ ...completed, snapshot: null })).toBe(false)
    expect(isReview({ ...draft.review, state: 'completed' })).toBe(false)
    expect(isReview({ ...draft.review, skippedSections: ['weather'] })).toBe(false)
    const { revision: _revision, ...missing } = draft.review
    expect(isReview(missing)).toBe(false)
    const priority = draft.review.priorities[0]
    expect(isPriority(priority)).toBe(true)
    expect(isPriority({ ...priority, targetType: 'note' })).toBe(false)
    expect(isPriority({ ...priority, extra: 1 })).toBe(false)
    // A private capture never carries its text.
    const inbox = draft.week.inbox!
    const leaked = { ...draft, week: { ...draft.week, inbox: { ...inbox, open: { ...inbox.open,
      items: inbox.open.items.map(item => ({ ...item, private: true, title: 'my secret' })) } } } }
    expect(isReviewView(leaked)).toBe(false)
    // The reflection key is allowed in a snapshot only as text.
    const snapshot = completed.snapshot!
    const { reflection: _reflection, ...withoutReflection } = snapshot
    expect(isSnapshot(withoutReflection)).toBe(true)
    expect(isSnapshot({ ...snapshot, reflection: 4 })).toBe(false)
  })

  it('accepts a comparison of two snapshots', () => {
    const summary = fixtures.overview.history[0]
    const comparison = {
      earlier: summary, later: summary, earlierSnapshot: completed.snapshot, laterSnapshot: completed.snapshot,
      deltas: [{ key: 'tasksCompleted', earlier: 1, later: 0, change: -1 }], repeatedPriorities: ['Write design doc'],
    }
    expect(isComparison(comparison)).toBe(true)
    expect(isComparison({ ...comparison, deltas: [{ key: 'spending', earlier: 1, later: 0, change: -1 }] })).toBe(false)
  })
})

describe('weekly reset logic', () => {
  it('formats weeks and hours like the mock', () => {
    expect(weekLabel('2026-12-07', '2026-12-13', 2026)).toBe('Dec 7 – Dec 13')
    expect(weekLabel('2026-12-28', '2027-01-03', 2026)).toBe('Dec 28 – Jan 3, 2027')
    expect(hoursLabel(324)).toBe('5.4 h')
    expect(hoursLabel(0)).toBe('0.0 h')
    expect(nextMonday('2027-01-15')).toBe('2027-01-18')
    expect(nextMonday('2027-01-18')).toBe('2027-01-25')
    expect(nextMonday('2027-01-17')).toBe('2027-01-18')
  })

  it('toggles sections in a stable order', () => {
    expect(toggleSection([], 'inbox')).toEqual(['inbox'])
    expect(toggleSection(['inbox'], 'projects')).toEqual(['projects', 'inbox'])
    expect(toggleSection(['projects', 'inbox'], 'projects')).toEqual(['inbox'])
  })

  it('edits priorities without duplicates and caps them at ten', () => {
    const candidate = (n: number): Candidate => ({ targetType: 'goal', id: id(n), title: `Goal ${n}`, detail: null })
    let list = addPriority([], candidate(1), id(50))
    list = addPriority(list, candidate(1), id(51))
    expect(list).toHaveLength(1)
    for (let n = 2; n <= 12; n++) list = addPriority(list, candidate(n), id(50 + n))
    expect(list).toHaveLength(10)
    const moved = movePriority(list, list[1].id, -1)
    expect(moved[0].targetId).toBe(id(2))
    expect(movePriority(list, list[0].id, -1)).toEqual(list)
    expect(removePriority(list, list[0].id)).toHaveLength(9)
    const pool = [candidate(1), candidate(20), { ...candidate(21), title: 'Run a 10k', detail: 'health' }]
    expect(availableCandidates(pool, list, '').map(c => c.id)).toEqual([id(20), id(21)])
    expect(availableCandidates(pool, list, 'HEALTH').map(c => c.id)).toEqual([id(21)])
    expect(availableCandidates(pool, list, '', 'task')).toEqual([])
    expect(priorityInputs(draft.review.priorities)[0]).toEqual({
      id: draft.review.priorities[0].id, targetType: 'task', targetId: draft.review.priorities[0].targetId, note: 'Monday',
    })
  })

  it('treats a checked-off or finished target as done', () => {
    const base = draft.review.priorities[0] as Priority
    expect(isDone(base)).toBe(false)
    expect(isDone({ ...base, doneAt: 1 })).toBe(true)
    expect(isDone({ ...base, targetDone: true })).toBe(true)
  })

  it('keeps and drops suggested and written highlights', () => {
    const suggestion = { key: 'milestone:x', text: 'Reached a milestone' }
    const kept = toggleSuggestion([], suggestion, id(1))
    expect(kept).toEqual([{ id: id(1), text: 'Reached a milestone', sourceKey: 'milestone:x' }])
    expect(toggleSuggestion(kept, suggestion, id(2))).toEqual([])
    expect(addWrittenHighlight(kept, '  Gym  ', id(3))[1]).toEqual({ id: id(3), text: 'Gym', sourceKey: null })
    expect(addWrittenHighlight(kept, '   ', id(3))).toEqual(kept)
    expect(addWrittenHighlight(kept, 'x'.repeat(201), id(3))).toEqual(kept)
  })

  it('builds comparison rows with signed changes', () => {
    const comparison = {
      deltas: [
        { key: 'tasksCompleted', earlier: 3, later: 5, change: 2 },
        { key: 'learningMinutes', earlier: 120, later: 60, change: -60 },
        { key: 'journalEntries', earlier: 1, later: 1, change: 0 },
      ],
    } as Comparison
    expect(compareRows(comparison).map(row => [row.label, row.earlier, row.later, row.change, row.trend])).toEqual([
      ['Tasks completed', '3', '5', '+2', 'up'],
      ['Learning time', '2.0 h', '1.0 h', '−1.0 h', 'down'],
      ['Journal entries', '1', '1', '±0', 'same'],
    ])
  })

  it('explains each refused field specifically', () => {
    expect(reviewMessage({ code: 'conflict', field: 'state', retryable: false })).toContain('completed')
    expect(reviewMessage({ code: 'validation', field: 'priorityTarget', retryable: false })).toContain('can’t be a priority')
    expect(reviewMessage({ code: 'conflict', field: 'journalEntry', retryable: false })).toContain('Journal')
    expect(reviewMessage({ code: 'validation', field: 'highlightText', retryable: false })).toContain('200')
    expect(reviewMessage({ code: 'conflict', retryable: false })).toContain('changed elsewhere')
  })

  it('parses routes and decodes the widget config', () => {
    expect(parseResetParam(null)).toEqual({ kind: 'current' })
    expect(parseResetParam('history')).toEqual({ kind: 'history' })
    expect(parseResetParam(`compare/${id(1)}/${id(2)}`)).toEqual({ kind: 'compare', id: id(1), otherId: id(2) })
    expect(parseResetParam(id(3))).toEqual({ kind: 'review', id: id(3) })
    expect(decodeObjectives(1, { title: 'Weekly objectives', showDone: true })).toEqual({ title: 'Weekly objectives', showDone: true })
    expect(decodeObjectives(2, { title: 'Weekly objectives', showDone: true })).toBeUndefined()
    expect(decodeObjectives(1, { title: 'Weekly objectives' })).toBeUndefined()
    expect(focusLine(0, 0)).toBe('No focus sessions finished today.')
    expect(focusLine(50, 45)).toBe('45 min focused of 50 min planned · 5 min under plan')
  })

  it('never exposes private text in fixture summaries', () => {
    const text = JSON.stringify([fixtures.overview, fixtures.objectives, fixtures.daily, draft.week])
    expect(text).not.toContain('Synthetic reflection')
    const snapshot = completed.snapshot as Snapshot
    expect(snapshot.reflection).toBe('Synthetic reflection')
  })
})

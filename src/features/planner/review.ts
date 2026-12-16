/** End-of-day review draft (pure; tested in src/test/planner.test.ts). */
import { addDays } from '../../lib/time'
import type { ReviewCandidate, ReviewChoice, ReviewDecision } from './contracts'

export type DraftItem = { choice: ReviewChoice | null; rollTo: string }
export type ReviewDraft = Record<string, DraftItem>

/** No choice is preselected: every unfinished task needs an explicit decision. */
export function initialDraft(candidates: ReviewCandidate[], date: string, previous: ReviewDraft = {}): ReviewDraft {
  const draft: ReviewDraft = {}
  for (const candidate of candidates) {
    draft[candidate.taskId] = previous[candidate.taskId] ?? { choice: null, rollTo: addDays(date, 1) }
  }
  return draft
}

export type DraftCheck = { decisions: ReviewDecision[]; missing: string[]; invalidDates: string[] }

/** Decisions for submission, plus the tasks still missing a valid choice. */
export function checkDraft(draft: ReviewDraft, candidates: ReviewCandidate[], date: string): DraftCheck {
  const decisions: ReviewDecision[] = []
  const missing: string[] = []
  const invalidDates: string[] = []
  for (const candidate of candidates) {
    const item = draft[candidate.taskId]
    if (!item?.choice) {
      missing.push(candidate.taskId)
      continue
    }
    if (item.choice === 'roll') {
      if (!/^\d{4}-\d{2}-\d{2}$/.test(item.rollTo) || item.rollTo <= date) {
        invalidDates.push(candidate.taskId)
        continue
      }
      decisions.push({ taskId: candidate.taskId, expectedRevision: candidate.revision, choice: 'roll', rollTo: item.rollTo })
    } else {
      decisions.push({ taskId: candidate.taskId, expectedRevision: candidate.revision, choice: item.choice })
    }
  }
  return { decisions, missing, invalidDates }
}

export const isReady = (check: DraftCheck) => check.missing.length === 0 && check.invalidDates.length === 0

export const outcomeLabels = { done: 'Done', rolled: 'Moved', unplanned: 'Back to backlog', kept: 'Kept on this day' } as const

// Owner: Agent Q (M5). Pure Weekly Reset logic: labels, week formatting,
// section toggles, priority and highlight edits, comparison rows and
// field-specific error messages. Tested in src/test/reviews.test.ts.
import { errorMessage } from '../../components/ui'
import { addDays, parseDate } from '../../lib/time'
import type { ReviewError } from './client'
import type {
  Candidate, Comparison, Highlight, HighlightInput, Priority, PriorityInput, Section, StatKey, Stats,
  SuggestedHighlight, TargetType,
} from './contracts'
import { reviewLimits, sections } from './contracts'

export const sectionLabels: Record<Section, string> = {
  responsibilities: 'Responsibilities', projects: 'Projects', learning: 'Learning', personal: 'Personal life',
  inbox: 'Inbox', finances: 'Finances & shopping',
}
export const sectionHints: Record<Section, string> = {
  responsibilities: 'Completed, unfinished, overdue and upcoming tasks',
  projects: 'Milestones reached, recent work, inactive projects and next actions',
  learning: 'Sessions, topics explored, resources consumed and topics to continue',
  personal: 'Saved activities, reminders and upcoming appointments',
  inbox: 'Uncategorized captures and forgotten saved items',
  finances: 'Weekly spending, bills and budget',
}
export const targetLabels: Record<TargetType, string> = {
  task: 'Task', project: 'Project', learning_topic: 'Learning topic', goal: 'Goal',
}
export const statLabels: Record<StatKey, string> = {
  tasksCompleted: 'Tasks completed', projectsWorkedOn: 'Projects worked on', milestonesReached: 'Milestones reached',
  learningSessions: 'Learning sessions', learningMinutes: 'Learning time', journalEntries: 'Journal entries',
}

const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
export function shortDate(value: string): string {
  const date = parseDate(value)
  return `${months[date.getMonth()]} ${date.getDate()}`
}
/** "Dec 8 – Dec 14", with the year when it differs from `thisYear`. */
export function weekLabel(weekStart: string, weekEnd: string, thisYear?: number): string {
  const year = Number(weekEnd.slice(0, 4))
  return `${shortDate(weekStart)} – ${shortDate(weekEnd)}${thisYear !== undefined && year !== thisYear ? `, ${year}` : ''}`
}

/** One decimal hour, as on the mock ("5.4 h"). */
export function hoursLabel(minutes: number): string {
  return `${(Math.round(minutes / 6) / 10).toFixed(1)} h`
}

export const statValue = (key: StatKey, stats: Stats) =>
  key === 'learningMinutes' ? hoursLabel(stats.learningMinutes) : String(stats[key])

/** The four header cards, as on the mock. */
export const headerStats: readonly StatKey[] = ['tasksCompleted', 'projectsWorkedOn', 'learningMinutes', 'journalEntries']

export function toggleSection(skipped: readonly Section[], section: Section): Section[] {
  const next = skipped.includes(section) ? skipped.filter(entry => entry !== section) : [...skipped, section]
  return sections.filter(entry => next.includes(entry))
}

/** A priority counts as done when checked off or its target is finished. */
export const isDone = (priority: Priority) => priority.doneAt !== null || priority.targetDone

export const priorityInputs = (priorities: readonly Priority[]): PriorityInput[] =>
  priorities.map(priority => ({
    id: priority.id, targetType: priority.targetType, targetId: priority.targetId, note: priority.note,
  }))

export function addPriority(current: readonly PriorityInput[], candidate: Candidate, id: string): PriorityInput[] {
  if (current.length >= reviewLimits.priorities) return [...current]
  if (current.some(entry => entry.targetType === candidate.targetType && entry.targetId === candidate.id)) return [...current]
  return [...current, { id, targetType: candidate.targetType, targetId: candidate.id, note: '' }]
}

export const removePriority = (current: readonly PriorityInput[], id: string) => current.filter(entry => entry.id !== id)

export function movePriority(current: readonly PriorityInput[], id: string, offset: -1 | 1): PriorityInput[] {
  const index = current.findIndex(entry => entry.id === id)
  const target = index + offset
  if (index < 0 || target < 0 || target >= current.length) return [...current]
  const next = [...current]
  ;[next[index], next[target]] = [next[target], next[index]]
  return next
}

/** Candidates not chosen yet, filtered by a case-insensitive query. */
export function availableCandidates(candidates: readonly Candidate[], chosen: readonly PriorityInput[], query: string,
  type: TargetType | 'all' = 'all'): Candidate[] {
  const needle = query.trim().toLowerCase()
  return candidates.filter(candidate =>
    (type === 'all' || candidate.targetType === type)
    && !chosen.some(entry => entry.targetType === candidate.targetType && entry.targetId === candidate.id)
    && (needle === '' || candidate.title.toLowerCase().includes(needle)
      || (candidate.detail ?? '').toLowerCase().includes(needle)))
}

export const highlightInputs = (highlights: readonly Highlight[]): HighlightInput[] =>
  highlights.map(highlight => ({ id: highlight.id, text: highlight.text, sourceKey: highlight.sourceKey }))

/** Checks or unchecks a suggested highlight (the mock's Highlights list). */
export function toggleSuggestion(current: readonly HighlightInput[], suggestion: SuggestedHighlight, id: string): HighlightInput[] {
  if (current.some(entry => entry.sourceKey === suggestion.key)) return current.filter(entry => entry.sourceKey !== suggestion.key)
  if (current.length >= reviewLimits.highlights) return [...current]
  return [...current, { id, text: suggestion.text, sourceKey: suggestion.key }]
}

export function addWrittenHighlight(current: readonly HighlightInput[], text: string, id: string): HighlightInput[] {
  const trimmed = text.trim()
  if (!trimmed || trimmed.length > reviewLimits.highlightChars || current.length >= reviewLimits.highlights) return [...current]
  return [...current, { id, text: trimmed, sourceKey: null }]
}

/** Next Monday after the reference date: the default reschedule target. */
export function nextMonday(referenceDate: string): string {
  const day = parseDate(referenceDate).getDay()
  return addDays(referenceDate, ((8 - day) % 7) || 7)
}

export type CompareRow = { key: StatKey; label: string; earlier: string; later: string; change: string; trend: 'up' | 'down' | 'same' }
export function compareRows(comparison: Comparison): CompareRow[] {
  return comparison.deltas.map(delta => {
    const format = (value: number) => delta.key === 'learningMinutes' ? hoursLabel(value) : String(value)
    const sign = delta.change > 0 ? '+' : delta.change < 0 ? '−' : '±'
    const magnitude = delta.key === 'learningMinutes' ? hoursLabel(Math.abs(delta.change)) : String(Math.abs(delta.change))
    return {
      key: delta.key, label: statLabels[delta.key], earlier: format(delta.earlier), later: format(delta.later),
      change: `${sign}${magnitude}`, trend: delta.change > 0 ? 'up' : delta.change < 0 ? 'down' : 'same',
    }
  })
}

const fieldMessages: Record<string, string> = {
  state: 'This review is completed. Its summary is kept exactly as it was saved.',
  weekStart: 'Choose a Monday in the past year, up to this week.',
  timeZone: 'Homebase couldn’t read this computer’s time zone.',
  reflection: 'Write a reflection first (up to 20,000 characters).',
  priorities: `Choose up to ${reviewLimits.priorities} priorities.`,
  priorityTarget: 'That item can’t be a priority. It may be finished, archived or already chosen.',
  priorityNote: `Keep priority notes under ${reviewLimits.noteChars} characters.`,
  priorityId: 'That priority couldn’t be saved. Reload and try again.',
  highlights: `Keep up to ${reviewLimits.highlights} highlights.`,
  highlightText: `A highlight needs text, up to ${reviewLimits.highlightChars} characters.`,
  highlightId: 'That highlight couldn’t be saved. Reload and try again.',
  journalEntry: 'The journal entry changed in the Journal. Reload before updating it.',
  entryId: 'That journal entry already exists. Reload and try again.',
  plannedDate: 'Choose a valid date.',
  taskId: 'That task is already completed.',
  snapshot: 'This week is too large to save as one summary.',
  otherId: 'Choose two different completed reviews to compare.',
  id: 'This review can’t be found. Reload and try again.',
}

export function reviewMessage(error: ReviewError): string {
  if (error.field && fieldMessages[error.field]) return fieldMessages[error.field]
  return errorMessage(error)
}

// Owner: Agent O (M5). Pure Journal logic: labels, daily prompts, route and
// month helpers, editor drafts, Markdown toolbar edits and error messages.
import { href, type RouteId } from '../../app/routes'
import { errorMessage } from '../../components/ui'
import { addDays, parseDate } from '../../lib/time'
import type { JournalError } from './client'
import type {
  Entry, EntryEdit, EntryFields, EntryType, JournalPrivacy, LinkInput, NewEntry, Scale, TargetType,
} from './contracts'
import { journalLimits } from './contracts'

export const entryTypeLabels: Record<EntryType, string> = {
  daily: 'Daily entry', quick: 'Quick thought', reflection: 'Reflection', weekly: 'Weekly review',
  memory: 'Memory', project: 'Project reflection', learning: 'Learning reflection',
}
export const moodLabels: Record<Scale, string> = { 1: 'Rough', 2: 'Low', 3: 'Steady', 4: 'Good', 5: 'Great' }
export const energyLabels: Record<Scale, string> = { 1: 'Drained', 2: 'Low', 3: 'Moderate', 4: 'High', 5: 'Energized' }
export const privacyLabels: Record<JournalPrivacy, string> = { private: 'Private', standard: 'Standard' }
export const targetLabels: Record<TargetType, string> = {
  task: 'Task', project: 'Project', milestone: 'Milestone', learning_topic: 'Learning topic',
  resource: 'Resource', calendar_event: 'Event', goal: 'Goal',
}

/** Gentle prompts, one per day, the same everywhere for a given date. */
export const prompts = [
  'What made today feel like today?',
  'What are you grateful for right now?',
  'What took more energy than expected, and what gave some back?',
  'What did you learn today, even something small?',
  'What would make tomorrow a little easier?',
  'Which moment would you like to remember?',
  'What is on your mind that you have not said out loud?',
  'Where did you make progress, however slight?',
  'What are you looking forward to?',
  'What would you tell yourself from a week ago?',
] as const

export function promptFor(date: string): string {
  const day = Math.round(parseDate(date).getTime() / 86_400_000)
  return prompts[((day % prompts.length) + prompts.length) % prompts.length]
}

// ---- Routes: `#journal/<entryId>` or `#journal/day/<YYYY-MM-DD>` ----

export type JournalRoute =
  | { kind: 'none' }
  | { kind: 'entry'; id: string }
  | { kind: 'day'; date: string }
  | { kind: 'invalid' }

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/
const datePattern = /^\d{4}-\d{2}-\d{2}$/

export function parseJournalParam(param: string | null): JournalRoute {
  if (param === null) return { kind: 'none' }
  if (uuid.test(param)) return { kind: 'entry', id: param }
  const day = param.startsWith('day/') ? param.slice(4) : null
  if (day && datePattern.test(day) && isRealDate(day)) return { kind: 'day', date: day }
  return { kind: 'invalid' }
}

function isRealDate(value: string): boolean {
  const [year, month, day] = value.split('-').map(Number)
  const date = new Date(year, month - 1, day, 12)
  return date.getFullYear() === year && date.getMonth() === month - 1 && date.getDate() === day
}

export const dayParam = (date: string) => `day/${date}`
/** `#journal/day/<date>`, unencoded as in the route contract. */
export const dayHref = (date: string) => `${href('journal')}/${dayParam(date)}`
export const monthOf = (date: string) => date.slice(0, 7)

export function shiftMonth(month: string, delta: number): string {
  const [year, value] = month.split('-').map(Number)
  const date = new Date(year, value - 1 + delta, 1, 12)
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}`
}

export function monthLabel(month: string): string {
  const [year, value] = month.split('-').map(Number)
  return new Date(year, value - 1, 1, 12).toLocaleDateString(undefined, { month: 'long', year: 'numeric' })
}

/** "Mon, Dec 15". */
export function dayLabel(date: string): string {
  return parseDate(date).toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' })
}

/** "Today", "Yesterday" or the day label. */
export function relativeDay(date: string, today: string): string {
  if (date === today) return 'Today'
  if (date === addDays(today, -1)) return 'Yesterday'
  return dayLabel(date)
}

/** Weeks of a month (Monday first), `null` for days outside it. */
export function monthGrid(month: string): (string | null)[][] {
  const first = `${month}-01`
  const start = (parseDate(first).getDay() + 6) % 7
  const days: (string | null)[] = Array.from({ length: start }, () => null)
  for (let date = first; monthOf(date) === month; date = addDays(date, 1)) days.push(date)
  while (days.length % 7 !== 0) days.push(null)
  const weeks: (string | null)[][] = []
  for (let index = 0; index < days.length; index += 7) weeks.push(days.slice(index, index + 7))
  return weeks
}

/** Where a link opens. Milestones open their project; events their day. */
export function linkHref(targetType: TargetType, targetId: string, context: string | null): string {
  const route: Record<TargetType, RouteId> = {
    task: 'tasks', project: 'projects', milestone: 'projects', learning_topic: 'learning', resource: 'library',
    calendar_event: 'calendar', goal: 'goals',
  }
  const param = targetType === 'milestone' ? context
    : targetType === 'calendar_event' ? context
      : targetId
  return href(route[targetType], param)
}

// ---- Drafts ----

export type Draft = {
  localDate: string; entryType: EntryType; title: string; body: string
  mood: Scale | null; energy: Scale | null; privacy: JournalPrivacy; allowRediscovery: boolean
  tags: string
  attachments: Entry['attachments']
  links: { targetType: TargetType; targetId: string; title: string; archived: boolean; context: string | null }[]
}

export const blankDraft = (localDate: string, entryType: EntryType = 'daily', body = ''): Draft => ({
  localDate, entryType, title: '', body, mood: null, energy: null, privacy: 'private', allowRediscovery: false,
  tags: '', attachments: [], links: [],
})

export const draftOf = (entry: Entry): Draft => ({
  localDate: entry.localDate, entryType: entry.entryType, title: entry.title ?? '', body: entry.body,
  mood: entry.mood, energy: entry.energy, privacy: entry.privacy, allowRediscovery: entry.allowRediscovery,
  tags: entry.tags.map(tag => tag.name).join(', '), attachments: entry.attachments,
  links: entry.links.map(({ targetType, targetId, title, archived, context }) => ({ targetType, targetId, title, archived, context })),
})

export function parseTags(value: string): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const raw of value.split(',')) {
    const name = raw.split(/\s+/).filter(Boolean).join(' ')
    if (name && !seen.has(name.toLowerCase())) { seen.add(name.toLowerCase()); out.push(name) }
  }
  return out
}

function fieldsOf(draft: Draft): EntryFields {
  const title = draft.title.trim()
  return {
    localDate: draft.localDate, entryType: draft.entryType, title: title === '' ? null : title, body: draft.body,
    mood: draft.mood, energy: draft.energy, privacy: draft.privacy, allowRediscovery: draft.allowRediscovery,
    tags: parseTags(draft.tags), attachmentIds: draft.attachments.map(attachment => attachment.id),
    links: draft.links.map(({ targetType, targetId }): LinkInput => ({ targetType, targetId })),
  }
}

export const newEntryOf = (id: string, draft: Draft): NewEntry => ({ id, ...fieldsOf(draft) })
export const editOf = (entry: Entry, draft: Draft): EntryEdit => ({ id: entry.id, expectedRevision: entry.revision, ...fieldsOf(draft) })

export function sameDraft(left: Draft, right: Draft): boolean {
  return JSON.stringify(fieldsOf(left)) === JSON.stringify(fieldsOf(right))
}

/** A draft problem the user can fix before saving, or undefined. */
export function draftProblem(draft: Draft): string | undefined {
  if (draft.title.trim().length > journalLimits.titleChars) return `Keep the title under ${journalLimits.titleChars} characters.`
  if (draft.body.length > journalLimits.bodyChars) return 'This entry is too long to save. Split it into two entries.'
  const tags = parseTags(draft.tags)
  if (tags.length > journalLimits.tags) return `Use at most ${journalLimits.tags} tags.`
  if (tags.some(tag => tag.length > 60)) return 'Keep each tag under 60 characters.'
  return undefined
}

// ---- Markdown toolbar ----

export type Selection = { start: number; end: number }
export type Edited = { text: string; selection: Selection }
export type MarkdownAction = 'bold' | 'italic' | 'heading' | 'bullet' | 'numbered' | 'quote' | 'link' | 'code'

/** Applies a toolbar action to the selected text; the result stays plain Markdown. */
export function applyMarkdown(text: string, selection: Selection, action: MarkdownAction): Edited {
  const { start, end } = selection
  const selected = text.slice(start, end)
  const wrap = (before: string, after: string, placeholder: string): Edited => {
    const inner = selected || placeholder
    return {
      text: text.slice(0, start) + before + inner + after + text.slice(end),
      selection: { start: start + before.length, end: start + before.length + inner.length },
    }
  }
  const prefixLines = (prefix: (index: number) => string): Edited => {
    const lineStart = text.lastIndexOf('\n', start - 1) + 1
    const block = text.slice(lineStart, end)
    const lines = block.split('\n').map((line, index) => prefix(index) + line)
    const replaced = lines.join('\n')
    return {
      text: text.slice(0, lineStart) + replaced + text.slice(end),
      selection: { start: lineStart, end: lineStart + replaced.length },
    }
  }
  switch (action) {
    case 'bold': return wrap('**', '**', 'bold text')
    case 'italic': return wrap('*', '*', 'italic text')
    case 'code': return wrap('`', '`', 'code')
    case 'link': return wrap('[', '](https://)', 'link text')
    case 'heading': return prefixLines(() => '## ')
    case 'bullet': return prefixLines(() => '- ')
    case 'numbered': return prefixLines(index => `${index + 1}. `)
    case 'quote': return prefixLines(() => '> ')
  }
}

/** Inserts a block (a template or an activity summary) at the cursor, on its own lines. */
export function insertBlock(text: string, at: number, block: string): Edited {
  const before = text.slice(0, at)
  const after = text.slice(at)
  const lead = before === '' || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n'
  const trail = after === '' || after.startsWith('\n') ? '' : '\n'
  const inserted = lead + block.replace(/\n+$/, '') + '\n' + trail
  return { text: before + inserted + after, selection: { start: at + inserted.length, end: at + inserted.length } }
}

// ---- Messages ----

const fieldMessages: Record<string, string> = {
  localDate: 'Choose a valid date for this entry.',
  title: `Keep the title under ${journalLimits.titleChars} characters.`,
  body: 'This entry is too long to save. Split it into two entries.',
  mood: 'Choose a mood from 1 to 5, or none.',
  energy: 'Choose an energy level from 1 to 5, or none.',
  tags: 'Tags must be under 60 characters each, without commas, and at most 20.',
  attachmentIds: 'An attachment is missing or listed twice. Remove it and attach the file again.',
  links: 'A link points at something archived, deleted or listed twice. Remove it and link again.',
  confirmed: 'Confirm the permanent delete first.',
  name: `Give the template a name under ${journalLimits.templateNameChars} characters.`,
  templates: 'You have reached the template limit. Delete one you no longer use.',
  query: `Search for 1 to ${journalLimits.queryChars} characters.`,
  date: 'Choose a valid date.',
  timeZone: 'Homebase couldn’t read this computer’s time zone.',
  file: 'Files must be between 1 byte and 25 MB.',
}

export function journalMessage(error: JournalError): string {
  if (error.code === 'validation' && error.field && fieldMessages[error.field]) return fieldMessages[error.field]
  if (error.code === 'conflict') return 'This entry changed elsewhere or is archived. Reload it before saving again.'
  if (error.code === 'not_found') return 'This entry no longer exists.'
  return errorMessage(error)
}

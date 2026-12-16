/** Pure helpers for reminders and recurrence (tested in src/test/reminders.test.ts). */
import { addDays, formatDate, isLocalDate, parseDate } from '../../lib/time'
import type { Reminder, Rule } from './contracts'

export const weekdayNames = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const
const monthNames = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const
export const WEEKDAYS_MON_FRI = 0b0011111
export const ALL_WEEKDAYS = 0b1111111

/** Monday-zero weekday of a local date. */
export const weekdayOf = (date: string) => (parseDate(date).getDay() + 6) % 7
export const weekdayBit = (date: string) => 1 << weekdayOf(date)
export const hasWeekday = (mask: number, day: number) => (mask & (1 << day)) !== 0
export const toggleWeekday = (mask: number, day: number) => mask ^ (1 << day)

function ordinal(day: number): string {
  const tens = day % 100
  if (tens >= 11 && tens <= 13) return `${day}th`
  return `${day}${({ 1: 'st', 2: 'nd', 3: 'rd' } as Record<number, string>)[day % 10] ?? 'th'}`
}

function shortDate(date: string): string {
  const [year, month, day] = date.split('-').map(Number)
  return `${monthNames[month - 1]} ${day}, ${year}`
}

function every(interval: number, one: string, many: string): string {
  return interval === 1 ? `Every ${one}` : `Every ${interval} ${many}`
}

/** "Every Mon, Wed", "Every 2 weeks on Fri", "Monthly on the 15th", … */
export function recurrenceSummary(rule: Rule): string {
  let text: string
  switch (rule.frequency) {
    case 'daily':
      text = every(rule.interval, 'day', 'days')
      break
    case 'weekly': {
      const days = weekdayNames.filter((_, day) => hasWeekday(rule.weekdays, day))
      const named = rule.weekdays === WEEKDAYS_MON_FRI ? 'weekday'
        : rule.weekdays === ALL_WEEKDAYS ? 'day of the week' : days.join(', ')
      text = rule.interval === 1 ? `Every ${named}` : `Every ${rule.interval} weeks on ${days.join(', ')}`
      break
    }
    case 'monthly': {
      const day = rule.monthDay ?? 1
      const base = rule.interval === 1 ? 'Monthly' : `Every ${rule.interval} months`
      text = `${base} on the ${ordinal(day)}${day > 28 ? ' (or the last day)' : ''}`
      break
    }
    case 'yearly': {
      const base = rule.interval === 1 ? 'Every year' : `Every ${rule.interval} years`
      text = `${base} on ${monthNames[(rule.month ?? 1) - 1]} ${rule.monthDay ?? 1}`
      break
    }
  }
  if (rule.count !== null) text += rule.count === 1 ? ', once' : `, ${rule.count} times`
  else if (rule.untilDate !== null) text += `, until ${shortDate(rule.untilDate)}`
  return text
}

/** A sensible default rule for a task starting on `start`. */
export function defaultRule(start: string): Rule {
  return { frequency: 'weekly', interval: 1, weekdays: weekdayBit(start), monthDay: null, month: null, startDate: start, untilDate: null, count: null }
}

/** Adjusts frequency-specific fields when the frequency changes. */
export function withFrequency(rule: Rule, frequency: Rule['frequency']): Rule {
  const [, month, day] = rule.startDate.split('-').map(Number)
  return {
    ...rule, frequency,
    weekdays: frequency === 'weekly' ? (rule.weekdays || weekdayBit(rule.startDate)) : 0,
    monthDay: frequency === 'monthly' || frequency === 'yearly' ? (rule.monthDay ?? day) : null,
    month: frequency === 'yearly' ? (rule.month ?? month) : null,
  }
}

/** Client-side mirror of the Rust rule checks, for inline form errors. */
export function ruleProblem(rule: Rule): string | undefined {
  if (!Number.isInteger(rule.interval) || rule.interval < 1 || rule.interval > 365) return 'Repeat every 1 to 365 periods.'
  if (!isLocalDate(rule.startDate)) return 'Choose a start date.'
  if (rule.frequency === 'weekly' && rule.weekdays === 0) return 'Choose at least one weekday.'
  if (rule.untilDate !== null && (!isLocalDate(rule.untilDate) || rule.untilDate < rule.startDate)) return 'The end date must be on or after the start date.'
  if (rule.count !== null && (!Number.isInteger(rule.count) || rule.count < 1 || rule.count > 1000)) return 'Repeat 1 to 1000 times.'
  if (rule.frequency === 'yearly' && rule.month === 2 && (rule.monthDay ?? 1) > 29) return 'February has at most 29 days.'
  return undefined
}

// ---- Reminder presets ----

export type Preset = { id: 'hour' | 'evening' | 'morning'; label: string; date: string; time: string }

const pad = (value: number) => String(value).padStart(2, '0')
const wallOf = (date: Date) => `${pad(date.getHours())}:${pad(date.getMinutes())}`

/**
 * Natural presets in local wall time; Rust resolves them to instants.
 * "This evening" (18:00) is offered only while it is at least 15 minutes
 * away; "In 1 hour" rounds up to the next whole minute.
 */
export function reminderPresets(now: Date): Preset[] {
  const presets: Preset[] = []
  const hour = new Date(now.getTime() + 60 * 60_000)
  if (hour.getSeconds() > 0 || hour.getMilliseconds() > 0) {
    hour.setSeconds(0, 0)
    hour.setMinutes(hour.getMinutes() + 1)
  }
  presets.push({ id: 'hour', label: 'In 1 hour', date: formatDate(hour), time: wallOf(hour) })
  const evening = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 18, 0)
  if (evening.getTime() - now.getTime() >= 15 * 60_000) {
    presets.push({ id: 'evening', label: 'This evening', date: formatDate(evening), time: '18:00' })
  }
  presets.push({ id: 'morning', label: 'Tomorrow morning', date: addDays(formatDate(now), 1), time: '09:00' })
  return presets
}

export const snoozeChoices = [
  { minutes: 10, label: '10 min' },
  { minutes: 60, label: '1 hour' },
  { minutes: 24 * 60, label: 'Tomorrow' },
] as const

// ---- Panel grouping ----

export type ReminderGroups = { missed: Reminder[]; delivered: Reminder[]; snoozed: Reminder[]; upcoming: Reminder[] }

export function groupReminders(reminders: Reminder[]): ReminderGroups {
  const groups: ReminderGroups = { missed: [], delivered: [], snoozed: [], upcoming: [] }
  for (const reminder of reminders) {
    if (reminder.state === 'missed') groups.missed.push(reminder)
    else if (reminder.state === 'delivered') groups.delivered.push(reminder)
    else if (reminder.state === 'snoozed') groups.snoozed.push(reminder)
    else if (reminder.state === 'scheduled') groups.upcoming.push(reminder)
  }
  const byDue = (a: Reminder, b: Reminder) => (a.dueAt ?? a.fireAt) - (b.dueAt ?? b.fireAt) || a.id.localeCompare(b.id)
  groups.upcoming.sort(byDue)
  groups.snoozed.sort(byDue)
  return groups
}

/** Patch a confirmed reminder into a cached list, never regressing revision. */
export function mergeReminder(list: Reminder[] | undefined, reminder: Reminder): Reminder[] | undefined {
  if (!list) return list
  const index = list.findIndex(item => item.id === reminder.id)
  if (index !== -1 && list[index].revision > reminder.revision) return list
  const next = index === -1 ? [...list, reminder] : list.map(item => item.id === reminder.id ? reminder : item)
  return next.filter(item => item.state !== 'dismissed')
}

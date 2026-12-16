import { describe, expect, it } from 'vitest'
import {
  isNotificationPreferences, isReminder, isReminderResult, isSeriesResult, isTaskRecurrence,
  type Reminder, type Rule, type Series, type TaskRecurrence,
} from '../features/reminders/contracts'
import {
  ALL_WEEKDAYS, WEEKDAYS_MON_FRI, defaultRule, groupReminders, mergeReminder, recurrenceSummary, reminderPresets,
  ruleProblem, toggleWeekday, weekdayBit, withFrequency,
} from '../features/reminders/logic'
import { decodeLimitWidget } from '../widgets/registry'
import { widgetType } from '../widgets/catalog'

const id = (n: number) => `6f1c2a40-0000-4000-8000-${String(n).padStart(12, '0')}`

const reminder: Reminder = {
  id: id(1), title: 'Call the dentist', note: '', localDate: '2027-01-13', localTime: '09:00',
  timeZone: 'America/New_York', fireAt: 1_800_000_000_000, taskId: null, timeBlockId: null, calendarEventId: null,
  state: 'scheduled', dueAt: 1_800_000_000_000, snoozedUntil: null, deliveredAt: null, dismissedAt: null,
  createdAt: 1_799_000_000_000, updatedAt: 1_799_000_000_000, revision: 0,
}

const rule = (patch: Partial<Rule>): Rule => ({
  frequency: 'daily', interval: 1, weekdays: 0, monthDay: null, month: null,
  startDate: '2027-01-13', untilDate: null, count: null, ...patch,
})

const series: Series = {
  id: id(2), template: { title: 'Water plants', notes: '', listId: id(3), priority: null, estimateMinutes: 30, tags: ['Home'] },
  rule: rule({ frequency: 'weekly', weekdays: 0b101 }), anchor: 'due', timeZone: 'America/New_York',
  materializedThrough: '2027-01-20', state: 'active', createdAt: 1, updatedAt: 2, revision: 3,
}

describe('reminder contracts', () => {
  it('accepts reminders whose state and timestamps agree', () => {
    expect(isReminder(reminder)).toBe(true)
    expect(isReminder({ ...reminder, state: 'snoozed', dueAt: 5, snoozedUntil: 5 })).toBe(true)
    expect(isReminder({ ...reminder, state: 'delivered', dueAt: null, deliveredAt: 5 })).toBe(true)
    expect(isReminderResult({ reminder, changed: true })).toBe(true)
  })

  it('rejects inconsistent or malformed reminders', () => {
    expect(isReminder({ ...reminder, state: 'delivered' })).toBe(false) // still has dueAt
    expect(isReminder({ ...reminder, state: 'snoozed' })).toBe(false) // no snoozedUntil
    expect(isReminder({ ...reminder, state: 'dismissed', dueAt: null })).toBe(false) // no dismissedAt
    expect(isReminder({ ...reminder, taskId: id(4), timeBlockId: id(5) })).toBe(false) // two links
    expect(isReminder({ ...reminder, localTime: '24:00' })).toBe(false)
    expect(isReminder({ ...reminder, title: ' ' })).toBe(false)
    expect(isNotificationPreferences({ notificationsEnabled: true, revision: 0 })).toBe(true)
    expect(isNotificationPreferences({ notificationsEnabled: 'yes', revision: 0 })).toBe(false)
  })

  it('validates series and task recurrence payloads', () => {
    expect(isSeriesResult({ series, changed: true, tasksChanged: false })).toBe(true)
    const recurrence: TaskRecurrence = {
      series, diverged: false,
      occurrence: { seriesId: series.id, occurrenceDate: '2027-01-13', taskId: id(6), state: 'active', detached: false,
        taskTitle: 'Water plants', taskStatus: 'open', completedAt: null, archived: false },
      history: [],
    }
    expect(isTaskRecurrence(recurrence)).toBe(true)
    expect(isTaskRecurrence(null)).toBe(true)
    expect(isTaskRecurrence({ ...recurrence, series: { ...series, rule: { ...series.rule, interval: 0 } } })).toBe(false)
    expect(isTaskRecurrence({ ...recurrence, occurrence: { ...recurrence.occurrence, state: 'gone' } })).toBe(false)
  })
})

describe('recurrence summary text', () => {
  it('describes each frequency', () => {
    expect(recurrenceSummary(rule({}))).toBe('Every day')
    expect(recurrenceSummary(rule({ interval: 3 }))).toBe('Every 3 days')
    expect(recurrenceSummary(rule({ frequency: 'weekly', weekdays: 0b101 }))).toBe('Every Mon, Wed')
    expect(recurrenceSummary(rule({ frequency: 'weekly', weekdays: WEEKDAYS_MON_FRI }))).toBe('Every weekday')
    expect(recurrenceSummary(rule({ frequency: 'weekly', weekdays: ALL_WEEKDAYS }))).toBe('Every day of the week')
    expect(recurrenceSummary(rule({ frequency: 'weekly', interval: 2, weekdays: 0b10000 }))).toBe('Every 2 weeks on Fri')
    expect(recurrenceSummary(rule({ frequency: 'monthly', monthDay: 15 }))).toBe('Monthly on the 15th')
    expect(recurrenceSummary(rule({ frequency: 'monthly', interval: 3, monthDay: 31 }))).toBe('Every 3 months on the 31st (or the last day)')
    expect(recurrenceSummary(rule({ frequency: 'monthly', monthDay: 22 }))).toBe('Monthly on the 22nd')
    expect(recurrenceSummary(rule({ frequency: 'monthly', monthDay: 11 }))).toBe('Monthly on the 11th')
    expect(recurrenceSummary(rule({ frequency: 'yearly', month: 3, monthDay: 14 }))).toBe('Every year on Mar 14')
  })

  it('adds end conditions', () => {
    expect(recurrenceSummary(rule({ count: 10 }))).toBe('Every day, 10 times')
    expect(recurrenceSummary(rule({ count: 1 }))).toBe('Every day, once')
    expect(recurrenceSummary(rule({ untilDate: '2027-01-30' }))).toBe('Every day, until Jan 30, 2027')
  })

  it('builds and checks rules like the native validator', () => {
    // 2027-01-13 is a Wednesday (bit 2).
    expect(weekdayBit('2027-01-13')).toBe(0b100)
    expect(defaultRule('2027-01-13')).toMatchObject({ frequency: 'weekly', weekdays: 0b100 })
    expect(withFrequency(defaultRule('2027-01-13'), 'yearly')).toMatchObject({ weekdays: 0, month: 1, monthDay: 13 })
    expect(withFrequency(defaultRule('2027-01-13'), 'daily')).toMatchObject({ weekdays: 0, month: null, monthDay: null })
    expect(toggleWeekday(0b100, 2)).toBe(0)
    expect(ruleProblem(rule({ frequency: 'weekly', weekdays: 0 }))).toMatch(/weekday/)
    expect(ruleProblem(rule({ interval: 0 }))).toBeDefined()
    expect(ruleProblem(rule({ untilDate: '2027-01-12' }))).toBeDefined()
    expect(ruleProblem(rule({ frequency: 'yearly', month: 2, monthDay: 30 }))).toBeDefined()
    expect(ruleProblem(rule({}))).toBeUndefined()
  })
})

describe('reminder presets', () => {
  it('offers in an hour, this evening and tomorrow morning in local time', () => {
    const presets = reminderPresets(new Date(2027, 0, 13, 9, 15, 30))
    expect(presets).toEqual([
      { id: 'hour', label: 'In 1 hour', date: '2027-01-13', time: '10:16' },
      { id: 'evening', label: 'This evening', date: '2027-01-13', time: '18:00' },
      { id: 'morning', label: 'Tomorrow morning', date: '2027-01-14', time: '09:00' },
    ])
  })

  it('drops this evening once it is close and rolls the hour over midnight', () => {
    const late = reminderPresets(new Date(2027, 0, 13, 23, 30, 0))
    expect(late.map(preset => preset.id)).toEqual(['hour', 'morning'])
    expect(late[0]).toMatchObject({ date: '2027-01-14', time: '00:30' })
    expect(reminderPresets(new Date(2027, 0, 13, 17, 50)).some(preset => preset.id === 'evening')).toBe(false)
    // Month end.
    expect(reminderPresets(new Date(2027, 0, 31, 8, 0)).at(-1)).toMatchObject({ date: '2027-02-01' })
  })
})

describe('reminder lists', () => {
  it('groups by state and orders upcoming by due time', () => {
    const later = { ...reminder, id: id(7), fireAt: reminder.fireAt + 10, dueAt: reminder.fireAt + 10 }
    const missed = { ...reminder, id: id(8), state: 'missed' as const, dueAt: null }
    const groups = groupReminders([later, missed, reminder])
    expect(groups.missed.map(item => item.id)).toEqual([id(8)])
    expect(groups.upcoming.map(item => item.id)).toEqual([id(1), id(7)])
  })

  it('merges confirmed reminders without regressing and drops dismissed ones', () => {
    const list = [{ ...reminder, revision: 2 }]
    expect(mergeReminder(list, { ...reminder, revision: 1, title: 'old' })).toBe(list)
    expect(mergeReminder(list, { ...reminder, revision: 3, title: 'new' })?.[0].title).toBe('new')
    expect(mergeReminder(list, { ...reminder, revision: 3, state: 'dismissed', dueAt: null, dismissedAt: 1 })).toEqual([])
    expect(mergeReminder(undefined, reminder)).toBeUndefined()
  })

  it('registers the reminders widget with a limit config', () => {
    const type = widgetType('reminders')
    expect(type?.category).toBe('personal')
    expect(type?.decode(1, type.defaultConfig())).toEqual({ title: 'Reminders', limit: 5 })
    expect(decodeLimitWidget(1, { title: 'Reminders', limit: 0 })).toBeUndefined()
  })
})

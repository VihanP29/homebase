import { command, isNull } from '../../lib/native'
import {
  isNotificationPreferences, isReminderResult, isReminders, isSeriesResult, isTaskRecurrence,
  type NewReminder, type NewSeries, type NotificationPreferences, type NotificationUpdate, type Reminder,
  type ReminderDismiss, type ReminderEdit, type ReminderResult, type ReminderSnooze, type SeriesEdit,
  type SeriesResult, type SeriesStateChange, type TaskRecurrence,
} from './contracts'

const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'
const isCount = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0

/** Reminder commands (Agent G). Main window only. */
export const reminderClient = {
  list: () => command<Reminder[]>('get_reminders', undefined, isReminders),
  forTask: (taskId: string) => command<Reminder[]>('get_task_reminders', { taskId }, isReminders),
  create: (reminder: NewReminder) => command<ReminderResult>('create_reminder', { reminder }, isReminderResult),
  edit: (edit: ReminderEdit) => command<ReminderResult>('edit_reminder', { edit }, isReminderResult),
  snooze: (change: ReminderSnooze) => command<ReminderResult>('snooze_reminder', { change }, isReminderResult),
  dismiss: (change: ReminderDismiss) => command<ReminderResult>('dismiss_reminder', { change }, isReminderResult),
  acknowledgeMissed: () => command<number>('acknowledge_missed_reminders', undefined, isCount),
  remove: (id: string) => command<boolean>('delete_reminder', { id }, isBoolean),
  preferences: () => command<NotificationPreferences>('get_notification_settings', undefined, isNotificationPreferences),
  updatePreferences: (update: NotificationUpdate) =>
    command<NotificationPreferences>('update_notification_settings', { update }, isNotificationPreferences),
  testNotification: () => command<null>('send_test_notification', undefined, isNull),
}

/** Recurring task commands (Agent G). */
export const recurrenceClient = {
  forTask: (taskId: string) => command<TaskRecurrence | null>('get_task_recurrence', { taskId }, isTaskRecurrence),
  create: (series: NewSeries) => command<SeriesResult>('create_task_series', { series }, isSeriesResult),
  edit: (edit: SeriesEdit) => command<SeriesResult>('edit_task_series', { edit }, isSeriesResult),
  setState: (change: SeriesStateChange) => command<SeriesResult>('set_task_series_state', { change }, isSeriesResult),
  detach: (taskId: string) => command<boolean>('detach_task_occurrence', { taskId }, isBoolean),
  skip: (taskId: string) => command<boolean>('skip_task_occurrence', { taskId }, isBoolean),
}

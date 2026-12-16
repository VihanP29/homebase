// Owner: Agent G. Reminder capture, rows, the Reminders panel and a task's
// reminders. Every surface reads the same `reminders` queries.
import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError, Task } from '../../lib/contracts'
import { isLocalDate, isWallTime, systemZone } from '../../lib/time'
import { reminderClient } from './client'
import type { Reminder } from './contracts'
import { groupReminders, reminderPresets, snoozeChoices } from './logic'
import { useReminders, useReminderWrite, useRemindersMutation, useTaskReminders } from './query'
import './reminders.css'

const whenFormat = new Intl.DateTimeFormat(undefined, { weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })
export const formatWhen = (instant: number) => whenFormat.format(new Date(instant))

function reminderMessage(error: CommandError & { field?: string }): string | undefined {
  if (error.code !== 'validation') return undefined
  switch (error.field) {
    case 'time': return 'Choose a time in the future.'
    case 'title': return 'Enter what to be reminded about (up to 200 characters).'
    case 'taskId': return 'That task is no longer available.'
    case 'state': return 'A dismissed reminder can’t be snoozed. Set a new time instead.'
    default: return undefined
  }
}

function Problem({ error }: { error: CommandError }) {
  const detail = reminderMessage(error)
  return <ErrorNotice error={error}>{detail && <p className="muted small">{detail}</p>}</ErrorNotice>
}

/**
 * Quick "Remind me" control: natural presets or a custom date and time.
 * Standalone when `taskId` is absent (a title is required), otherwise linked
 * to the task and titled after it. The client id is kept until success so a
 * retry cannot create a duplicate.
 */
export function RemindMe({ taskId, label = 'Remind me' }: { taskId?: string; label?: string }) {
  const [title, setTitle] = useState('')
  const [custom, setCustom] = useState(false)
  const [date, setDate] = useState('')
  const [time, setTime] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const [status, setStatus] = useState('')
  const create = useReminderWrite(reminderClient.create)
  const needsTitle = taskId === undefined
  const ready = (!needsTitle || title.trim() !== '') && !create.isPending
  const presets = reminderPresets(new Date())

  const submit = (when: { date: string; time: string }) => {
    if (!ready) return
    create.mutate({
      id, date: when.date, time: when.time, timeZone: systemZone(),
      ...(taskId ? { taskId } : { title: title.trim() }),
    }, {
      onSuccess: result => {
        setId(crypto.randomUUID()); setTitle(''); setCustom(false); setDate(''); setTime('')
        setStatus(`Reminder set for ${formatWhen(result.reminder.fireAt)}.`)
      },
    })
  }
  const submitCustom = (event: FormEvent) => {
    event.preventDefault()
    if (isLocalDate(date) && isWallTime(time)) submit({ date, time })
  }

  return <div className="remind-me">
    {needsTitle && <input aria-label="Remind me about" placeholder="Remind me about…" value={title} maxLength={200}
      onChange={event => { setTitle(event.target.value); setStatus(''); create.reset() }} />}
    <div className="remind-presets" role="group" aria-label={label}>
      {presets.map(preset => <Button key={preset.id} disabled={!ready}
        onClick={() => submit(preset)}>{preset.label}</Button>)}
      <Button aria-expanded={custom} disabled={create.isPending} onClick={() => setCustom(open => !open)}>Custom…</Button>
    </div>
    {custom && <form className="remind-custom" onSubmit={submitCustom}>
      <label>Date<input type="date" value={date} required onChange={event => setDate(event.target.value)} /></label>
      <label>Time<input type="time" value={time} required onChange={event => setTime(event.target.value)} /></label>
      <Button type="submit" className="primary" disabled={!ready || !isLocalDate(date) || !isWallTime(time)}>
        {create.isPending ? 'Setting…' : 'Set reminder'}</Button>
    </form>}
    <span className="muted small" role="status">{status}</span>
    {create.error && <Problem error={create.error} />}
  </div>
}

function stateLabel(reminder: Reminder): string {
  switch (reminder.state) {
    case 'missed': return `Missed · was due ${formatWhen(reminder.fireAt)}`
    case 'delivered': return `Delivered ${formatWhen(reminder.deliveredAt ?? reminder.fireAt)}`
    case 'snoozed': return `Snoozed until ${formatWhen(reminder.snoozedUntil ?? reminder.fireAt)}`
    case 'dismissed': return `Dismissed · was set for ${formatWhen(reminder.fireAt)}`
    default: return formatWhen(reminder.fireAt)
  }
}

export function ReminderRow({ reminder, compact }: { reminder: Reminder; compact?: boolean }) {
  const snooze = useReminderWrite(reminderClient.snooze)
  const dismiss = useReminderWrite(reminderClient.dismiss)
  const remove = useRemindersMutation(reminderClient.remove)
  const [confirming, setConfirming] = useState(false)
  const busy = snooze.isPending || dismiss.isPending || remove.isPending
  const error = snooze.error ?? dismiss.error ?? remove.error
  const done = reminder.state === 'dismissed'
  return <li className={`reminder-row state-${reminder.state}`}>
    <div className="reminder-text">
      <span className="reminder-title">{reminder.title}</span>
      <span className="muted small">{stateLabel(reminder)}{reminder.taskId && !compact ? ' · task' : ''}</span>
      {reminder.note && !compact && <span className="muted small">{reminder.note}</span>}
    </div>
    {!done && <div className="reminder-actions">
      {(reminder.state !== 'scheduled' || !compact) && snoozeChoices.slice(0, compact ? 1 : 3).map(choice =>
        <Button key={choice.minutes} className="ghost" disabled={busy}
          aria-label={`Snooze ${reminder.title} for ${choice.label}`}
          onClick={() => snooze.mutate({ id: reminder.id, expectedRevision: reminder.revision, minutes: choice.minutes })}>
          {choice.label}</Button>)}
      <Button className={reminder.state === 'missed' ? 'primary' : 'ghost'} disabled={busy}
        aria-label={`${reminder.state === 'missed' ? 'Acknowledge' : 'Dismiss'} ${reminder.title}`}
        onClick={() => dismiss.mutate({ id: reminder.id, expectedRevision: reminder.revision })}>
        {reminder.state === 'missed' ? 'Acknowledge' : 'Dismiss'}</Button>
      {!compact && (confirming
        ? <><Button className="danger" disabled={busy} onClick={() => remove.mutate(reminder.id)}>Delete</Button>
          <Button className="ghost" onClick={() => setConfirming(false)}>Keep</Button></>
        : <Button className="ghost" aria-label={`Delete ${reminder.title}`} onClick={() => setConfirming(true)}>Delete…</Button>)}
    </div>}
    {error && <Problem error={error} />}
  </li>
}

function Group({ title, reminders, compact, children }: { title: string; reminders: Reminder[]; compact?: boolean; children?: ReactNode }) {
  if (reminders.length === 0) return null
  return <section className="reminder-group" aria-label={title}>
    <h3 className="section-label">{title} <span className="muted">{reminders.length}</span>{children}</h3>
    <ul className="reminder-list">{reminders.map(item => <ReminderRow key={item.id} reminder={item} compact={compact} />)}</ul>
  </section>
}

/**
 * Upcoming, missed (explicit acknowledge), delivered and snoozed reminders.
 * `limit` trims the upcoming list for compact surfaces.
 */
export function RemindersPanel({ compact, limit }: { compact?: boolean; limit?: number }) {
  const query = useReminders()
  const acknowledge = useRemindersMutation(reminderClient.acknowledgeMissed)
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p className="muted" role="status">Loading reminders…</p>
  const groups = groupReminders(query.data)
  const upcoming = limit ? groups.upcoming.slice(0, limit) : groups.upcoming
  const hidden = groups.upcoming.length - upcoming.length
  const empty = query.data.length === 0
  return <div className="reminders-panel">
    <RemindMe />
    {empty && <p className="muted empty-state">No reminders. Set one above; it fires while Homebase is running.</p>}
    <Group title="Missed" reminders={groups.missed} compact={compact}>
      {groups.missed.length > 1 && <Button className="ghost" disabled={acknowledge.isPending}
        onClick={() => acknowledge.mutate(undefined)}>Acknowledge all</Button>}
    </Group>
    {acknowledge.error && <Problem error={acknowledge.error} />}
    <Group title="Due now" reminders={groups.delivered} compact={compact} />
    <Group title="Snoozed" reminders={groups.snoozed} compact={compact} />
    <Group title="Upcoming" reminders={upcoming} compact={compact} />
    {hidden > 0 && <p className="muted small">{hidden} more upcoming</p>}
  </div>
}

/** Reminders linked to one task, for the task inspector. */
export function TaskReminders({ task }: { task: Task }) {
  const query = useTaskReminders(task.id)
  const active = query.data?.filter(item => item.state !== 'dismissed') ?? []
  return <section className="inspector-section" aria-label="Reminders">
    <h3 className="section-label">Reminders</h3>
    {!query.data ? query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading reminders…</p>
      : active.length === 0 ? <p className="muted small">No reminders for this task.</p>
        : <ul className="reminder-list">{active.map(item => <ReminderRow key={item.id} reminder={item} compact />)}</ul>}
    <RemindMe taskId={task.id} label={`Remind me about ${task.title}`} />
  </section>
}

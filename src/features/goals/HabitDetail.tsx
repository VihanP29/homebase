// Owner: Agent R (M5). Habit inspector at `#goals/habit/<habitId>`: this
// week's check-off, a heatmap calendar of the last 26 weeks, weekly history,
// pause and resume (history is always kept), the optional streak and
// reminder, linked goals, archive and restore, and the edit form.
import { useState, type FormEvent, type KeyboardEvent } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { daysOf, formatInstant, formatLocalDay, frequencyText, goalsMessage, historyRange, dailyTarget, streakText, weekSummary } from './logic'
import type { Goal, Habit } from './contracts'
import { habitFields, HabitFieldsEditor, type HabitDraft } from './forms'
import { HabitWeek, Heatmap } from './parts'
import { useArchiveHabit, useEditHabit, useHabitHistory, usePauseHabit } from './query'

const draftOf = (habit: Habit): HabitDraft => ({
  name: habit.name, description: habit.description, frequency: habit.frequency,
  targetCount: habit.targetCount.toString(), weekdays: daysOf(habit.weekdays), timezone: habit.timezone,
  showStreak: habit.showStreak, reminderTime: habit.reminderTime ?? '',
})
const same = (a: HabitDraft, b: HabitDraft) => JSON.stringify(a) === JSON.stringify(b)

export function HabitDetail({ habit, goals, onClose }: { habit: Habit; goals: Goal[]; onClose: () => void }) {
  const [draft, setDraft] = useState(() => draftOf(habit))
  const [base, setBase] = useState(() => draftOf(habit))
  const edit = useEditHabit()
  const pause = usePauseHabit()
  const archive = useArchiveHabit()
  const archived = habit.archivedAt !== null
  const paused = habit.state === 'paused'
  const dirty = !same(draft, base)
  const saved = draftOf(habit)
  if (!dirty && !same(saved, base)) { setBase(saved); setDraft(saved) }
  const linkedGoals = goals.filter(goal => habit.goalIds.includes(goal.id))
  const streak = streakText(habit)

  const save = (event: FormEvent) => {
    event.preventDefault()
    if (!dirty || edit.isPending) return
    edit.mutate({ id: habit.id, expectedRevision: habit.revision, ...habitFields(draft, habit.areaId) },
      { onSuccess: result => { const fresh = draftOf(result.habit); setBase(fresh); setDraft(fresh) } })
  }
  const failure = edit.error ?? pause.error ?? archive.error
  const keyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape' && !dirty) { event.stopPropagation(); onClose() }
  }

  return <aside className="card inspector habit-detail" aria-labelledby="habit-detail-title" onKeyDown={keyDown}>
    <div className="goals-detail-head">
      <h2 id="habit-detail-title">{habit.name}</h2>
      <Button aria-label="Close habit" onClick={onClose}>✕</Button>
    </div>
    <p className="muted small">{frequencyText(habit)} · {weekSummary(habit)}
      {streak && <> · {streak}</>}
      <br />{habit.loggedDays === 1 ? '1 day logged' : `${habit.loggedDays} days logged`} since {formatInstant(habit.createdAt)}
      {habit.reminderTime && <> · Reminder at {habit.reminderTime}
        {habit.nextReminderOn && !paused && <> (next {formatLocalDay(habit.nextReminderOn)})</>}</>}</p>
    {paused && <p className="notice" role="status">Paused since {formatInstant(habit.pausedAt!)}. Paused days never count
      against this habit, and everything you logged is kept.</p>}
    {archived && <p className="notice" role="status">Archived. Restore it to log again; its history is kept.</p>}

    <HabitWeek habit={habit} />

    <div className="form-actions">
      {!archived && <Button className={paused ? 'primary' : ''} disabled={pause.isPending}
        onClick={() => pause.mutate({ id: habit.id, expectedRevision: habit.revision, paused: !paused })}>
        {paused ? 'Resume' : 'Pause'}</Button>}
      <Button disabled={archive.isPending}
        onClick={() => archive.mutate({ id: habit.id, expectedRevision: habit.revision, archived: !archived })}>
        {archived ? 'Restore' : 'Archive'}</Button>
    </div>
    {failure && <p className="notice" role="alert">{goalsMessage(failure)}</p>}

    <HabitHistoryView habit={habit} />

    {habit.pauses.length > 0 && <section aria-labelledby="habit-pauses-title">
      <h3 id="habit-pauses-title">Pauses</h3>
      <ul className="goals-plain-list">{habit.pauses.map(entry => <li key={entry.id} className="small">
        {formatLocalDay(entry.pausedOn)} – {entry.resumedOn ? formatLocalDay(entry.resumedOn) : 'now'}
      </li>)}</ul>
    </section>}

    <section aria-labelledby="habit-goals-title">
      <h3 id="habit-goals-title">Goals</h3>
      {linkedGoals.length === 0
        ? <p className="muted small">Not linked to a goal. Link it from a goal’s page.</p>
        : <ul className="goals-plain-list">{linkedGoals.map(goal => <li key={goal.id}><a href={href('goals', goal.id)}>{goal.title}</a></li>)}</ul>}
    </section>

    <form className="goals-form" aria-label="Edit habit" onSubmit={save}>
      <fieldset disabled={archived}>
        <HabitFieldsEditor draft={draft} onChange={setDraft} idPrefix={`habit-${habit.id}`} />
      </fieldset>
      {!archived && <div className="form-actions">
        <Button type="submit" className="primary" disabled={!dirty || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
        {dirty && <Button onClick={() => setDraft(base)}>Discard changes</Button>}
      </div>}
    </form>
  </aside>
}

function HabitHistoryView({ habit }: { habit: Habit }) {
  const range = historyRange(habit.today)
  const query = useHabitHistory(habit.id, range.from, range.to)
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted small">Loading history…</p>
  const history = query.data
  const recent = [...history.weeks].reverse().filter(week => week.asked > 0 || week.count > 0 || week.pausedDays > 0).slice(0, 6)
  return <section aria-labelledby="habit-history-title" className="habit-history">
    <h3 id="habit-history-title">History</h3>
    <Heatmap days={history.days} target={dailyTarget(habit)} label={`${habit.name}, last 26 weeks`} />
    <p className="muted small">{history.loggedDays} days logged in these 26 weeks.</p>
    {recent.length > 0 && <ul className="goals-plain-list">{recent.map(week => <li key={week.weekStart} className="small">
      Week of {formatLocalDay(week.weekStart)}: {habit.frequency === 'weekly'
        ? `${week.count} of ${habit.targetCount}` : `${week.reached} of ${week.asked} days`}
      {week.pausedDays > 0 && <span className="muted"> · {week.pausedDays} paused</span>}
    </li>)}</ul>}
  </section>
}

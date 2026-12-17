// Owner: Agent G. Recurrence controls mounted in the task inspector: make a
// task repeat, edit the whole series or keep an edit to this occurrence only,
// skip, pause or end, and the occurrence history.
import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError, Task } from '../../lib/contracts'
import { formatDay, systemZone } from '../../lib/time'
import { recurrenceClient } from './client'
import { frequencies, type Anchor, type Occurrence, type Rule, type Series, type TaskRecurrence, type Template } from './contracts'
import { defaultRule, hasWeekday, recurrenceSummary, ruleProblem, toggleWeekday, weekdayNames, withFrequency } from './logic'
import { useRemindersMutation, useSeriesWrite, useTaskRecurrence } from './query'
import './reminders.css'

const frequencyLabels: Record<Rule['frequency'], string> = { daily: 'Day', weekly: 'Week', monthly: 'Month', yearly: 'Year' }
const monthLabels = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December']
const anchorLabels: Record<Anchor, string> = { due: 'Deadline', planned: 'Planned date' }

const fieldMessages: Record<string, string> = {
  weekdays: 'Choose at least one weekday.',
  monthDay: 'Choose a day that exists in that month.',
  untilDate: 'The end date must be on or after the start date.',
  count: 'Repeat 1 to 1000 times.',
  listId: 'The series’ list is archived. Move this task to an active list first.',
  taskId: 'Only open, top-level tasks that aren’t already repeating can repeat.',
  state: 'An ended series can’t restart. Make the task repeat again to start a new series.',
}

function Problem({ error }: { error: CommandError & { field?: string } }) {
  const detail = error.code === 'validation' && error.field ? fieldMessages[error.field] : undefined
  return <ErrorNotice error={error}>{detail && <p className="muted small">{detail}</p>}</ErrorNotice>
}

const templateOf = (task: Task): Template => ({
  title: task.title, notes: task.notes, listId: task.listId, priority: task.priority,
  estimateMinutes: task.estimateMinutes, tags: task.tags,
})

/** Rule fields. Controlled; the parent owns submit. */
export function RuleFields({ rule, anchor, onChange }: {
  rule: Rule; anchor: Anchor; onChange: (rule: Rule, anchor: Anchor) => void
}) {
  const set = (patch: Partial<Rule>) => onChange({ ...rule, ...patch }, anchor)
  const ends = rule.count !== null ? 'count' : rule.untilDate !== null ? 'until' : 'never'
  return <div className="rule-fields">
    <div className="date-pair">
      <label>Every<input type="number" min={1} max={365} value={Number.isFinite(rule.interval) ? rule.interval : ''}
        onChange={event => set({ interval: event.target.value === '' ? NaN : Number(event.target.value) })} /></label>
      <label>Period<select value={rule.frequency} onChange={event => onChange(withFrequency(rule, event.target.value as Rule['frequency']), anchor)}>
        {frequencies.map(value => <option key={value} value={value}>{frequencyLabels[value]}{rule.interval === 1 ? '' : 's'}</option>)}
      </select></label>
    </div>
    {rule.frequency === 'weekly' && <div className="weekday-picker" role="group" aria-label="Repeat on">
      {weekdayNames.map((name, day) => <button key={name} type="button" className="button chip-toggle"
        aria-pressed={hasWeekday(rule.weekdays, day)} onClick={() => set({ weekdays: toggleWeekday(rule.weekdays, day) })}>{name}</button>)}
    </div>}
    {(rule.frequency === 'monthly' || rule.frequency === 'yearly') && <div className="date-pair">
      {rule.frequency === 'yearly' && <label>Month<select value={rule.month ?? 1} onChange={event => set({ month: Number(event.target.value) })}>
        {monthLabels.map((name, index) => <option key={name} value={index + 1}>{name}</option>)}
      </select></label>}
      <label>Day<input type="number" min={1} max={31} value={rule.monthDay ?? 1}
        onChange={event => set({ monthDay: Number(event.target.value) })} /></label>
    </div>}
    <div className="date-pair">
      <label>Starts<input type="date" value={rule.startDate} required onChange={event => set({ startDate: event.target.value })} /></label>
      <label>Sets the<select value={anchor} onChange={event => onChange(rule, event.target.value as Anchor)}>
        <option value="due">{anchorLabels.due}</option><option value="planned">{anchorLabels.planned}</option>
      </select></label>
    </div>
    <div className="date-pair">
      <label>Ends<select value={ends} onChange={event => {
        const value = event.target.value
        set(value === 'count' ? { count: 10, untilDate: null } : value === 'until' ? { count: null, untilDate: rule.startDate } : { count: null, untilDate: null })
      }}>
        <option value="never">Never</option><option value="until">On a date</option><option value="count">After a number of times</option>
      </select></label>
      {ends === 'until' && <label>End date<input type="date" value={rule.untilDate ?? ''} min={rule.startDate}
        onChange={event => set({ untilDate: event.target.value || null })} /></label>}
      {ends === 'count' && <label>Times<input type="number" min={1} max={1000} value={rule.count ?? 1}
        onChange={event => set({ count: Number(event.target.value) })} /></label>}
    </div>
  </div>
}

function RuleForm({ initial, initialAnchor, submitLabel, pending, onSubmit, onCancel }: {
  initial: Rule; initialAnchor: Anchor; submitLabel: string; pending: boolean
  onSubmit: (rule: Rule, anchor: Anchor) => void; onCancel: () => void
}) {
  const [rule, setRule] = useState(initial)
  const [anchor, setAnchor] = useState(initialAnchor)
  const problem = ruleProblem(rule)
  const submit = (event: FormEvent) => { event.preventDefault(); if (!problem) onSubmit(rule, anchor) }
  return <form className="rule-form" onSubmit={submit}>
    <RuleFields rule={rule} anchor={anchor} onChange={(next, nextAnchor) => { setRule(next); setAnchor(nextAnchor) }} />
    <p className="muted small" aria-live="polite">{problem ?? `${recurrenceSummary(rule)} · sets the ${anchorLabels[anchor].toLowerCase()}`}</p>
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={pending || problem !== undefined}>{pending ? 'Saving…' : submitLabel}</Button>
      <Button onClick={onCancel} disabled={pending}>Cancel</Button>
    </div>
  </form>
}

function occurrenceLabel(occurrence: Occurrence): string {
  if (occurrence.state === 'skipped') return 'Skipped'
  if (occurrence.state === 'cancelled') return 'Removed by a series change'
  if (occurrence.taskId === null) return 'Deleted'
  if (occurrence.taskStatus === 'completed') return 'Completed'
  if (occurrence.archived) return 'Archived'
  return 'Open'
}

export function OccurrenceHistory({ history, current }: { history: Occurrence[]; current?: string }) {
  return <section aria-label="Occurrence history">
    <h4 className="section-label">Occurrences</h4>
    {history.length === 0 ? <p className="muted small">No occurrences yet.</p>
      : <ol className="plain-list occurrence-history">{history.map(item => <li key={item.occurrenceDate}
        aria-current={item.taskId !== null && item.taskId === current ? 'true' : undefined}>
        <time dateTime={item.occurrenceDate}>{formatDay(item.occurrenceDate)}</time>
        <span className={`muted small occurrence-${item.taskStatus ?? item.state}`}>{occurrenceLabel(item)}{item.detached ? ' · edited individually' : ''}</span>
      </li>)}</ol>}
  </section>
}

function SeriesControls({ task, recurrence }: { task: Task; recurrence: TaskRecurrence }) {
  const { series, occurrence, diverged, history } = recurrence
  const [editing, setEditing] = useState(false)
  const [ending, setEnding] = useState(false)
  const edit = useSeriesWrite(recurrenceClient.edit)
  const setState = useSeriesWrite(recurrenceClient.setState)
  const detach = useRemindersMutation(recurrenceClient.detach)
  const skip = useRemindersMutation(recurrenceClient.skip, true)
  const error = edit.error ?? setState.error ?? detach.error ?? skip.error
  const busy = edit.isPending || setState.isPending || detach.isPending || skip.isPending
  const ended = series.state === 'ended'
  const open = task.status === 'open' && occurrence.state === 'active'
  const saveSeries = (template: Template, rule: Rule = series.rule, anchor: Anchor = series.anchor) =>
    edit.mutate({ id: series.id, expectedRevision: series.revision, template, rule, anchor }, { onSuccess: () => setEditing(false) })
  const change = (state: Series['state']) => setState.mutate({ id: series.id, expectedRevision: series.revision, state }, { onSuccess: () => setEnding(false) })

  return <>
    <p className="series-summary"><strong>{recurrenceSummary(series.rule)}</strong>
      <span className="muted small"> · sets the {anchorLabels[series.anchor].toLowerCase()}
        {series.state !== 'active' && ` · ${series.state === 'paused' ? 'Paused' : 'Ended'}`}</span></p>
    <p className="muted small">This is the occurrence for {formatDay(occurrence.occurrenceDate)}. Completing it never changes other occurrences.</p>
    {diverged && !occurrence.detached && !ended && <div className="notice occurrence-choice" role="group" aria-label="Apply this change to">
      <p>This occurrence differs from its series. Apply your changes to:</p>
      <div className="form-actions">
        <Button disabled={busy} onClick={() => detach.mutate(task.id)}>This occurrence only</Button>
        <Button className="primary" disabled={busy} onClick={() => saveSeries(templateOf(task))}>The whole series</Button>
      </div>
      <p className="muted small">The whole series updates future open occurrences that haven’t been edited individually. Completed and past ones stay as they are.</p>
    </div>}
    {occurrence.detached && <p className="muted small">Edited individually: series changes leave this occurrence alone.</p>}
    {editing ? <RuleForm initial={series.rule} initialAnchor={series.anchor} submitLabel="Save series" pending={edit.isPending}
      onSubmit={(rule, anchor) => saveSeries(series.template, rule, anchor)} onCancel={() => { setEditing(false); edit.reset() }} />
      : <div className="form-actions">
        {!ended && <Button disabled={busy} onClick={() => setEditing(true)}>Edit series</Button>}
        {open && !ended && <Button disabled={busy} onClick={() => skip.mutate(task.id)}>Skip this occurrence</Button>}
        {series.state === 'active' && <Button disabled={busy} onClick={() => change('paused')}>Pause</Button>}
        {series.state === 'paused' && <Button disabled={busy} onClick={() => change('active')}>Resume</Button>}
        {!ended && (ending
          ? <><Button className="danger" disabled={busy} onClick={() => change('ended')}>End series</Button>
            <Button onClick={() => setEnding(false)}>Keep repeating</Button></>
          : <Button className="ghost" disabled={busy} onClick={() => setEnding(true)}>End series…</Button>)}
      </div>}
    {ending && <p className="muted small">Ending archives future occurrences after today that you haven’t edited. History and today’s occurrence stay.</p>}
    {error && <Problem error={error} />}
    <OccurrenceHistory history={history} current={task.id} />
  </>
}

function MakeRepeating({ task, today }: { task: Task; today: string }) {
  const [open, setOpen] = useState(false)
  const [id, setId] = useState(() => crypto.randomUUID())
  const create = useSeriesWrite(recurrenceClient.create)
  if (task.parentTaskId !== null) return <p className="muted small">Subtasks can’t repeat. Make the parent task repeat instead.</p>
  if (task.status !== 'open') return <p className="muted small">Reopen this task to make it repeat.</p>
  const start = task.dueDate ?? task.plannedDate ?? today
  const anchor: Anchor = task.dueDate !== null || task.plannedDate === null ? 'due' : 'planned'
  if (!open) return <div className="form-actions"><Button onClick={() => setOpen(true)}>Repeat…</Button>
    <span className="muted small">Doesn’t repeat.</span></div>
  return <>
    <RuleForm initial={defaultRule(start)} initialAnchor={anchor} submitLabel="Make repeating" pending={create.isPending}
      onSubmit={(rule, chosen) => create.mutate({ id, taskId: task.id, rule, anchor: chosen, timeZone: systemZone() }, {
        onSuccess: () => { setOpen(false); setId(crypto.randomUUID()) },
      })} onCancel={() => { setOpen(false); create.reset() }} />
    <p className="muted small">This task becomes the first occurrence. Homebase creates the next ones about a week ahead, each as its own task.</p>
    {create.error && <Problem error={create.error} />}
  </>
}

/** Recurrence section of the task inspector. */
export function RecurrenceEditor({ task, today }: { task: Task; today: string }) {
  const query = useTaskRecurrence(task.id)
  return <section className="inspector-section recurrence-editor" aria-label="Repeat">
    <h3 className="section-label">Repeat</h3>
    {query.data === undefined ? query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading repeat settings…</p>
      : query.data === null ? <MakeRepeating key={task.id} task={task} today={today} />
        : <SeriesControls key={query.data.series.id + query.data.series.revision} task={task} recurrence={query.data} />}
  </section>
}

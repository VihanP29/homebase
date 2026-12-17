import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Area, Task } from '../../lib/contracts'
import { addDays, systemZone } from '../../lib/time'
import { Dialog } from '../home/Dialog'
import {
  frequencies, weekdayCodes, type CalendarEvent, type Frequency, type Occurrence, type Recurrence, type Scope, type Timing, type WeekdayCode,
} from './contracts'
import { recurrenceSummary, weekdayCode } from './grid'
import { useCreateEvent, useEditEvent } from './query'

const frequencyLabels: Record<Frequency, string> = { daily: 'Daily', weekly: 'Weekly', monthly: 'Monthly', yearly: 'Yearly' }
const dayLetters: Record<WeekdayCode, string> = { MO: 'Mon', TU: 'Tue', WE: 'Wed', TH: 'Thu', FR: 'Fri', SA: 'Sat', SU: 'Sun' }
export const scopeLabels: Record<Scope, string> = { occurrence: 'This event', following: 'This and following events', series: 'All events' }

export type EventDraft = {
  title: string; notes: string; location: string; areaId: string; taskId: string
  allDay: boolean; startDate: string; startTime: string; endDate: string; endTime: string; timeZone: string
  repeat: 'none' | Frequency; interval: number; byDay: WeekdayCode[]; ends: 'never' | 'until' | 'count'; until: string; count: number
}

/** Form values from a timing and optional event (all-day end shown inclusive). */
export function draftOf(timing: Timing, event?: Pick<CalendarEvent, 'title' | 'notes' | 'location' | 'areaId' | 'taskId' | 'recurrence'>): EventDraft {
  const rule = event?.recurrence ?? null
  return {
    title: event?.title ?? '', notes: event?.notes ?? '', location: event?.location ?? '',
    areaId: event?.areaId ?? '', taskId: event?.taskId ?? '',
    allDay: timing.allDay, startDate: timing.startDate, startTime: timing.startTime ?? '09:00',
    endDate: timing.allDay ? addDays(timing.endDate, -1) : timing.endDate, endTime: timing.endTime ?? '10:00',
    timeZone: timing.timeZone,
    repeat: rule?.frequency ?? 'none', interval: rule?.interval ?? 1, byDay: rule?.byDay ?? [],
    ends: rule?.count != null ? 'count' : rule?.until != null ? 'until' : 'never',
    until: rule?.until ?? addDays(timing.startDate, 90), count: rule?.count ?? 10,
  }
}

export type DraftProblem = 'title' | 'end' | 'interval' | 'until' | 'count' | null

export function draftProblem(draft: EventDraft): DraftProblem {
  if (draft.title.trim() === '' || draft.title.trim().length > 200) return 'title'
  if (draft.allDay ? draft.endDate < draft.startDate : `${draft.endDate} ${draft.endTime}` <= `${draft.startDate} ${draft.startTime}`) return 'end'
  if (draft.repeat !== 'none') {
    if (!Number.isInteger(draft.interval) || draft.interval < 1 || draft.interval > 365) return 'interval'
    if (draft.ends === 'until' && (draft.until === '' || draft.until < draft.startDate)) return 'until'
    if (draft.ends === 'count' && (!Number.isInteger(draft.count) || draft.count < 1 || draft.count > 1000)) return 'count'
  }
  return null
}

export function timingOfDraft(draft: EventDraft): Timing {
  return draft.allDay
    ? { allDay: true, startDate: draft.startDate, startTime: null, endDate: addDays(draft.endDate, 1), endTime: null, timeZone: draft.timeZone }
    : { allDay: false, startDate: draft.startDate, startTime: draft.startTime, endDate: draft.endDate, endTime: draft.endTime, timeZone: draft.timeZone }
}

export function recurrenceOfDraft(draft: EventDraft): Recurrence | null {
  if (draft.repeat === 'none') return null
  return {
    frequency: draft.repeat, interval: draft.interval,
    byDay: draft.repeat === 'weekly' ? (draft.byDay.length > 0 ? draft.byDay : [weekdayCode(draft.startDate)]) : [],
    count: draft.ends === 'count' ? draft.count : null,
    until: draft.ends === 'until' ? draft.until : null,
  }
}

const problems: Record<Exclude<DraftProblem, null>, string> = {
  title: 'Enter a title of up to 200 characters.',
  end: 'The end must be after the start.',
  interval: 'Repeat every 1 to 365 periods.',
  until: 'The last date can’t be before the start.',
  count: 'Repeat 1 to 1000 times.',
}

export type EventDialogProps = {
  areas: Area[]
  tasks: Task[]
  onClose: () => void
  onSaved?: (eventId: string, date: string) => void
} & ({ mode: 'create'; timing: Timing; copyOf?: CalendarEvent } | { mode: 'edit'; occurrence: Occurrence; series: CalendarEvent })

/** Create or edit an event, including its repeat rule and edit scope. */
export function EventDialog(props: EventDialogProps) {
  const { areas, tasks, onClose, onSaved } = props
  const editing = props.mode === 'edit' ? props : null
  const [draft, setDraft] = useState<EventDraft>(() => editing
    ? draftOf(editing.occurrence, { ...editing.series, title: editing.occurrence.title, notes: editing.occurrence.notes, location: editing.occurrence.location })
    : draftOf(props.mode === 'create' ? props.timing : { allDay: false, startDate: '', startTime: null, endDate: '', endTime: null, timeZone: systemZone() },
      props.mode === 'create' && props.copyOf ? { ...props.copyOf, title: `${props.copyOf.title}` } : undefined))
  const recurring = editing?.occurrence.recurring ?? false
  const [scope, setScope] = useState<Scope>(recurring ? 'occurrence' : 'series')
  const [ids] = useState(() => ({ id: crypto.randomUUID(), split: crypto.randomUUID() }))
  const [touched, setTouched] = useState(false)
  const create = useCreateEvent()
  const edit = useEditEvent()
  const pending = create.isPending || edit.isPending
  const error = create.error ?? edit.error
  const problem = draftProblem(draft)
  const set = (patch: Partial<EventDraft>) => { setDraft(current => ({ ...current, ...patch })); create.reset(); edit.reset() }
  const ruleLocked = recurring && scope === 'occurrence'
  const scopes: Scope[] = editing?.occurrence.overridden ? ['occurrence'] : ['occurrence', 'following', 'series']

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setTouched(true)
    if (problem || pending) return
    const timing = timingOfDraft(draft)
    const fields = {
      title: draft.title.trim(), notes: draft.notes, location: draft.location.trim(),
      areaId: draft.areaId || null, taskId: draft.taskId || null,
    }
    const done = (eventId: string) => { onSaved?.(eventId, timing.startDate); onClose() }
    if (!editing) {
      create.mutate({ id: ids.id, ...fields, timing, recurrence: recurrenceOfDraft(draft) }, { onSuccess: result => done(result.event.id) })
      return
    }
    const { occurrence, series } = editing
    edit.mutate({
      id: series.id, expectedRevision: occurrence.revision, scope: recurring ? scope : 'series',
      occurrenceDate: recurring ? occurrence.occurrenceDate : null,
      newId: recurring && scope === 'following' ? ids.split : null,
      ...fields, timing,
      recurrence: ruleLocked ? series.recurrence : recurrenceOfDraft(draft),
    }, { onSuccess: result => done(result.event.id) })
  }

  const openTasks = tasks.filter(task => task.status === 'open' || task.id === draft.taskId)
    .sort((a, b) => a.title.localeCompare(b.title))
  const rule = recurrenceOfDraft(draft)
  return <Dialog title={editing ? 'Edit event' : props.mode === 'create' && props.copyOf ? 'Duplicate event' : 'New event'} onClose={onClose}
    className="calendar-dialog">
    <form className="calendar-form" onSubmit={submit} noValidate>
      <label>Title
        <input autoFocus value={draft.title} maxLength={200} required aria-invalid={touched && problem === 'title'}
          onChange={event => set({ title: event.target.value })} />
      </label>
      <label className="w-check"><input type="checkbox" checked={draft.allDay} onChange={event => set({ allDay: event.target.checked })} />All day</label>
      <div className="calendar-form-row">
        <label>Starts<input type="date" value={draft.startDate} required onChange={event => {
          const startDate = event.target.value
          if (!startDate) return
          const shift = draft.endDate >= draft.startDate ? Math.round((Date.parse(draft.endDate) - Date.parse(draft.startDate)) / 86_400_000) : 0
          set({ startDate, endDate: addDays(startDate, shift) })
        }} /></label>
        {!draft.allDay && <label>Start time<input type="time" step={300} value={draft.startTime} required
          onChange={event => event.target.value && set({ startTime: event.target.value })} /></label>}
      </div>
      <div className="calendar-form-row">
        <label>Ends<input type="date" value={draft.endDate} min={draft.startDate} required aria-invalid={touched && problem === 'end'}
          onChange={event => event.target.value && set({ endDate: event.target.value })} /></label>
        {!draft.allDay && <label>End time<input type="time" step={300} value={draft.endTime} required aria-invalid={touched && problem === 'end'}
          onChange={event => event.target.value && set({ endTime: event.target.value })} /></label>}
      </div>
      {!draft.allDay && draft.timeZone !== systemZone() && <p className="muted small">Times are in {draft.timeZone}.</p>}
      <label>Location<input value={draft.location} maxLength={500} onChange={event => set({ location: event.target.value })} /></label>
      <div className="calendar-form-row">
        <label>Category
          <select value={draft.areaId} disabled={ruleLocked} onChange={event => set({ areaId: event.target.value })}>
            <option value="">None</option>
            {areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
          </select>
        </label>
        <label>Related task
          <select value={draft.taskId} disabled={ruleLocked} onChange={event => set({ taskId: event.target.value })}>
            <option value="">None</option>
            {openTasks.map(task => <option key={task.id} value={task.id}>{task.title}</option>)}
          </select>
        </label>
      </div>
      <label>Notes<textarea rows={3} value={draft.notes} maxLength={10_000} onChange={event => set({ notes: event.target.value })} /></label>

      <fieldset className="calendar-repeat" disabled={ruleLocked}>
        <legend>Repeat</legend>
        <div className="calendar-form-row">
          <select aria-label="Repeat" value={draft.repeat} onChange={event => set({ repeat: event.target.value as EventDraft['repeat'] })}>
            <option value="none">Does not repeat</option>
            {frequencies.map(frequency => <option key={frequency} value={frequency}>{frequencyLabels[frequency]}</option>)}
          </select>
          {draft.repeat !== 'none' && <label className="inline-label">Every
            <input type="number" min={1} max={365} value={Number.isFinite(draft.interval) ? draft.interval : ''} aria-invalid={touched && problem === 'interval'}
              onChange={event => set({ interval: event.target.value === '' ? NaN : Number(event.target.value) })} />
          </label>}
        </div>
        {draft.repeat === 'weekly' && <div className="calendar-weekdays" role="group" aria-label="Repeat on">
          {weekdayCodes.map(code => {
            const on = (draft.byDay.length > 0 ? draft.byDay : [weekdayCode(draft.startDate)]).includes(code)
            return <Button key={code} aria-pressed={on} onClick={() => {
              const current = draft.byDay.length > 0 ? draft.byDay : [weekdayCode(draft.startDate)]
              const next = on ? current.filter(day => day !== code) : [...current, code]
              set({ byDay: weekdayCodes.filter(day => next.includes(day)) })
            }}>{dayLetters[code]}</Button>
          })}
        </div>}
        {draft.repeat !== 'none' && <div className="calendar-form-row">
          <select aria-label="Ends" value={draft.ends} onChange={event => set({ ends: event.target.value as EventDraft['ends'] })}>
            <option value="never">Never ends</option>
            <option value="until">Ends on date</option>
            <option value="count">Ends after</option>
          </select>
          {draft.ends === 'until' && <input type="date" aria-label="Last date" value={draft.until} min={draft.startDate}
            aria-invalid={touched && problem === 'until'} onChange={event => set({ until: event.target.value })} />}
          {draft.ends === 'count' && <label className="inline-label"><input type="number" min={1} max={1000} aria-label="Occurrences"
            value={Number.isFinite(draft.count) ? draft.count : ''} aria-invalid={touched && problem === 'count'}
            onChange={event => set({ count: event.target.value === '' ? NaN : Number(event.target.value) })} />times</label>}
        </div>}
        {rule && <p className="muted small">{recurrenceSummary(rule, draft.startDate)}</p>}
      </fieldset>

      {recurring && <fieldset className="calendar-scope">
        <legend>Apply changes to</legend>
        {scopes.map(value => <label key={value} className="w-check">
          <input type="radio" name="scope" value={value} checked={scope === value} onChange={() => setScope(value)} />{scopeLabels[value]}
        </label>)}
        {scope === 'series' && <p className="muted small">Changing the date or repeat of all events can reset edits to single occurrences.</p>}
      </fieldset>}

      {touched && problem && <p className="field-error" role="alert">{problems[problem]}</p>}
      {error && <ErrorNotice error={error} />}
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <Button type="submit" className="primary" disabled={pending}>{pending ? 'Saving…' : editing ? 'Save' : 'Create event'}</Button>
      </div>
    </form>
  </Dialog>
}

/** Asks which occurrences a drag or delete applies to. */
export function ScopeDialog({ title, scopes, onChoose, onClose }: {
  title: string; scopes: Scope[]; onChoose: (scope: Scope) => void; onClose: () => void
}) {
  return <Dialog title={title} onClose={onClose} actions={<Button onClick={onClose} autoFocus>Cancel</Button>}>
    <p>This is a repeating event.</p>
    <div className="calendar-scope-choices">
      {scopes.map(scope => <Button key={scope} onClick={() => onChoose(scope)}>{scopeLabels[scope]}</Button>)}
    </div>
  </Dialog>
}

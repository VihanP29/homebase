// Owner: Agent R (M5). Create forms for goals and habits, and the shared
// field groups the detail editors reuse. Client ids stay the same until a
// create succeeds, so a retry never duplicates.
import { useState, type FormEvent } from 'react'
import { Button } from '../../components/ui'
import { systemZone } from '../../lib/time'
import {
  frequencies, goalCategories, goalLimits, progressModes,
  type Frequency, type GoalCategory, type GoalFields, type Goal, type HabitFields, type ProgressMode,
} from './contracts'
import {
  categoryLabels, daysOf, frequencyLabels, goalsMessage, maskOf, progressModeLabels, weekdayLetters, weekdayNames,
} from './logic'
import { useCreateGoal, useCreateHabit } from './query'

const newId = () => crypto.randomUUID()

export type GoalDraft = {
  title: string; description: string; category: GoalCategory; targetDate: string; progressMode: ProgressMode
  manualProgress: string; targetValue: string; currentValue: string; unit: string
}

export const emptyGoal = (category: GoalCategory = 'personal'): GoalDraft => ({
  title: '', description: '', category, targetDate: '', progressMode: 'none', manualProgress: '',
  targetValue: '', currentValue: '', unit: '',
})

export const goalDraftOf = (goal: Goal): GoalDraft => ({
  title: goal.title, description: goal.description, category: goal.category, targetDate: goal.targetDate ?? '',
  progressMode: goal.progressMode, manualProgress: goal.manualProgress?.toString() ?? '',
  targetValue: goal.targetValue?.toString() ?? '', currentValue: goal.currentValue?.toString() ?? '', unit: goal.unit ?? '',
})

const int = (value: string) => {
  const trimmed = value.trim()
  if (trimmed === '') return null
  const parsed = Number(trimmed)
  // Unreadable input goes out as -1 so the server names the refused field.
  return Number.isFinite(parsed) ? Math.round(parsed) : -1
}

/** Draft to wire fields (the server validates every value again). */
export function goalFields(draft: GoalDraft, areaId: string | null): GoalFields {
  return {
    title: draft.title, description: draft.description, category: draft.category, areaId,
    targetDate: draft.targetDate || null, progressMode: draft.progressMode,
    manualProgress: int(draft.manualProgress), targetValue: int(draft.targetValue),
    currentValue: int(draft.currentValue), unit: draft.unit.trim() || null,
  }
}

export function GoalFieldsEditor({ draft, onChange, idPrefix }: {
  draft: GoalDraft; onChange: (draft: GoalDraft) => void; idPrefix: string
}) {
  const set = <K extends keyof GoalDraft>(key: K, value: GoalDraft[K]) => onChange({ ...draft, [key]: value })
  return <>
    <label htmlFor={`${idPrefix}-title`}>Goal</label>
    <input id={`${idPrefix}-title`} value={draft.title} maxLength={goalLimits.titleChars} required
      placeholder="Run a half marathon" onChange={event => set('title', event.target.value)} />
    <div className="goals-form-row">
      <label>Category
        <select value={draft.category} onChange={event => set('category', event.target.value as GoalCategory)}>
          {goalCategories.map(category => <option key={category} value={category}>{categoryLabels[category]}</option>)}
        </select>
      </label>
      <label>Target date (optional)
        <input type="date" value={draft.targetDate} onChange={event => set('targetDate', event.target.value)} />
      </label>
    </div>
    <label htmlFor={`${idPrefix}-description`}>Why it matters (optional)</label>
    <textarea id={`${idPrefix}-description`} rows={3} value={draft.description}
      maxLength={goalLimits.goalDescriptionChars} onChange={event => set('description', event.target.value)} />
    <label>Progress
      <select value={draft.progressMode} onChange={event => set('progressMode', event.target.value as ProgressMode)}>
        {progressModes.map(mode => <option key={mode} value={mode}>{progressModeLabels[mode]}</option>)}
      </select>
    </label>
    {draft.progressMode === 'manual' && <label>Progress so far (%)
      <input type="number" min={0} max={100} value={draft.manualProgress}
        onChange={event => set('manualProgress', event.target.value)} />
    </label>}
    {draft.progressMode === 'target' && <div className="goals-form-row">
      <label>Current
        <input type="number" min={0} value={draft.currentValue} onChange={event => set('currentValue', event.target.value)} />
      </label>
      <label>Target
        <input type="number" min={1} required value={draft.targetValue} onChange={event => set('targetValue', event.target.value)} />
      </label>
      <label>Unit (optional)
        <input value={draft.unit} maxLength={goalLimits.unitChars} placeholder="km"
          onChange={event => set('unit', event.target.value)} />
      </label>
    </div>}
    {draft.progressMode === 'linked' && <p className="muted small">
      Progress is the share of linked tasks and milestones that are done. Link them from the goal after saving.</p>}
  </>
}

export function AddGoal({ onCreated, autoFocus }: { onCreated?: (goal: Goal) => void; autoFocus?: boolean }) {
  const [draft, setDraft] = useState(() => emptyGoal())
  const [id, setId] = useState(newId)
  const create = useCreateGoal()
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (create.isPending || draft.title.trim() === '') return
    create.mutate({ id, ...goalFields(draft, null) }, {
      onSuccess: result => { setDraft(emptyGoal(draft.category)); setId(newId()); onCreated?.(result.goal) },
    })
  }
  return <form className="goals-form" aria-label="New goal" onSubmit={submit}>
    <GoalFieldsEditor draft={draft} onChange={setDraft} idPrefix="new-goal" />
    {create.error && <p className="notice" role="alert">{goalsMessage(create.error)}</p>}
    <div className="form-actions">
      <Button type="submit" className="primary" autoFocus={autoFocus} disabled={create.isPending || draft.title.trim() === ''}>
        {create.isPending ? 'Saving…' : 'Add goal'}</Button>
    </div>
  </form>
}

export type HabitDraft = {
  name: string; description: string; frequency: Frequency; targetCount: string; weekdays: boolean[]
  timezone: string; showStreak: boolean; reminderTime: string
}

export const emptyHabit = (): HabitDraft => ({
  name: '', description: '', frequency: 'daily', targetCount: '1', weekdays: daysOf(127), timezone: systemZone(),
  showStreak: false, reminderTime: '',
})

export function habitFields(draft: HabitDraft, areaId: string | null): HabitFields {
  const count = int(draft.targetCount)
  return {
    name: draft.name, description: draft.description, areaId, frequency: draft.frequency,
    targetCount: count === null ? 1 : count, weekdays: draft.frequency === 'days' ? maskOf(draft.weekdays) : 127,
    timezone: draft.timezone, showStreak: draft.showStreak, reminderTime: draft.reminderTime || null,
  }
}

export function HabitFieldsEditor({ draft, onChange, idPrefix }: {
  draft: HabitDraft; onChange: (draft: HabitDraft) => void; idPrefix: string
}) {
  const set = <K extends keyof HabitDraft>(key: K, value: HabitDraft[K]) => onChange({ ...draft, [key]: value })
  return <>
    <label htmlFor={`${idPrefix}-name`}>Habit</label>
    <input id={`${idPrefix}-name`} value={draft.name} maxLength={goalLimits.titleChars} required placeholder="Read"
      onChange={event => set('name', event.target.value)} />
    <div className="goals-form-row">
      <label>How often
        <select value={draft.frequency} onChange={event => set('frequency', event.target.value as Frequency)}>
          {frequencies.map(frequency => <option key={frequency} value={frequency}>{frequencyLabels[frequency]}</option>)}
        </select>
      </label>
      <label>{draft.frequency === 'weekly' ? 'Times per week' : 'Times per day'}
        <input type="number" min={1} max={goalLimits.targetCount} value={draft.targetCount}
          onChange={event => set('targetCount', event.target.value)} />
      </label>
    </div>
    {draft.frequency === 'days' && <fieldset className="goals-weekdays">
      <legend>On these days</legend>
      {weekdayNames.map((name, index) => <label key={name} title={name}>
        <input type="checkbox" checked={draft.weekdays[index]}
          onChange={event => set('weekdays', draft.weekdays.map((on, day) => (day === index ? event.target.checked : on)))} />
        <span aria-hidden="true">{weekdayLetters[index]}</span><span className="goals-hidden-label">{name}</span>
      </label>)}
    </fieldset>}
    <div className="goals-form-row">
      <label>Reminder (optional)
        <input type="time" value={draft.reminderTime} onChange={event => set('reminderTime', event.target.value)} />
      </label>
      <label>Time zone
        <input value={draft.timezone} maxLength={64} onChange={event => set('timezone', event.target.value)} />
      </label>
    </div>
    <label className="goals-check">
      <input type="checkbox" checked={draft.showStreak} onChange={event => set('showStreak', event.target.checked)} />
      Show a streak (optional; a day without a log never erases your history)
    </label>
    <label htmlFor={`${idPrefix}-description`}>Notes (optional)</label>
    <textarea id={`${idPrefix}-description`} rows={2} value={draft.description}
      maxLength={goalLimits.habitDescriptionChars} onChange={event => set('description', event.target.value)} />
  </>
}

export function AddHabit({ onCreated, autoFocus }: { onCreated?: (id: string) => void; autoFocus?: boolean }) {
  const [draft, setDraft] = useState(emptyHabit)
  const [id, setId] = useState(newId)
  const create = useCreateHabit()
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (create.isPending || draft.name.trim() === '') return
    create.mutate({ id, ...habitFields(draft, null) }, {
      onSuccess: result => { setDraft(emptyHabit()); setId(newId()); onCreated?.(result.habit.id) },
    })
  }
  return <form className="goals-form" aria-label="New habit" onSubmit={submit}>
    <HabitFieldsEditor draft={draft} onChange={setDraft} idPrefix="new-habit" />
    {create.error && <p className="notice" role="alert">{goalsMessage(create.error)}</p>}
    <div className="form-actions">
      <Button type="submit" className="primary" autoFocus={autoFocus} disabled={create.isPending || draft.name.trim() === ''}>
        {create.isPending ? 'Saving…' : 'Add habit'}</Button>
    </div>
  </form>
}

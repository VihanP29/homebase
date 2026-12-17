import { useMemo, useState, type FormEvent } from 'react'
import { navigate, useLocation } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { taskClient } from '../../lib/native'
import { addDays, formatDay, isLocalDate, minutesOf, snap, systemZone, timeOf, wallTimeOf } from '../../lib/time'
import type { TimeBlock } from '../schedule/contracts'
import { useTimeBlocks } from '../schedule/query'
import { useTasks, useTasksWrite, useToday } from '../tasks/query'
import { AddBlockForm, BlockPanel } from './BlockPanel'
import { useBusyIntervals } from './busy'
import type { DayOverview, Suggestion, TrayTask } from './contracts'
import { FocusTimer, FocusView, type FocusTarget } from './FocusTimer'
import { blockSpan, DAY_MINUTES, findConflicts, formatMinutes, nextFreeSlot, placementOf, taskDuration, type Span } from './geometry'
import { useAreaLookup, useNow } from './hooks'
import { Breakdown, TodaysPlan } from './PlanCards'
import { useBlockMutations, usePlannerDay, useSavePlan } from './query'
import { ReviewView } from './ReviewView'
import { Timeline } from './Timeline'
import { Tray } from './Tray'
import './planner.css'

type Tab = 'plan' | 'focus' | 'review'
const tabs: { id: Tab; label: string }[] = [{ id: 'plan', label: 'Plan' }, { id: 'focus', label: 'Focus' }, { id: 'review', label: 'Review' }]

export default function PlannerPage() {
  const { param } = useLocation()
  const today = useToday()
  const date = param && isLocalDate(param) ? param : today
  const [tab, setTab] = useState<Tab>('plan')
  const day = usePlannerDay(date)
  const blocks = useTimeBlocks(date, addDays(date, 1))
  const go = (next: string) => navigate('planner', next === today ? null : next)

  return <section className="planner" aria-labelledby="planner-title">
    <header className="pl-header">
      <h1 id="planner-title" tabIndex={-1}>Daily Planner</h1>
      <div className="pl-date-nav">
        <Button className="ghost icon" aria-label="Previous day" onClick={() => go(addDays(date, -1))}>‹</Button>
        <label className="pl-date"><span className="visually-hidden">Date</span>
          <input type="date" value={date} onChange={event => isLocalDate(event.target.value) && go(event.target.value)} />
        </label>
        <Button className="ghost icon" aria-label="Next day" onClick={() => go(addDays(date, 1))}>›</Button>
        {date !== today && <Button onClick={() => go(today)}>Today</Button>}
      </div>
      <div className="pl-tabs" role="tablist" aria-label="Planner views">
        {tabs.map(item => <button key={item.id} type="button" role="tab" id={`pl-tab-${item.id}`} aria-selected={tab === item.id}
          aria-controls={`pl-panel-${item.id}`} className={tab === item.id ? 'active' : ''} onClick={() => setTab(item.id)}>{item.label}</button>)}
      </div>
    </header>
    <div role="tabpanel" id={`pl-panel-${tab}`} aria-labelledby={`pl-tab-${tab}`}>
      {!day.data || !blocks.data
        ? (day.error ?? blocks.error)
          ? <ErrorNotice error={(day.error ?? blocks.error)!}>
            <Button onClick={() => { void day.refetch(); void blocks.refetch() }}>Retry</Button>
          </ErrorNotice>
          : <p role="status" className="muted">Loading {formatDay(date)}…</p>
        : <Loaded tab={tab} day={day.data} blocks={blocks.data} today={today} />}
    </div>
  </section>
}

function Loaded({ tab, day, blocks, today }: { tab: Tab; day: DayOverview; blocks: TimeBlock[]; today: string }) {
  const tasks = useTasks()
  const lookup = useAreaLookup(tasks.data)
  const busy = useBusyIntervals(day.date)
  const [focusPreset, setFocusPreset] = useState<FocusTarget | null>(null)
  const targets = useMemo<FocusTarget[]>(() => [
    ...blocks.filter(block => block.status === 'planned').map(block => ({ key: `block:${block.id}`, label: block.title, blockId: block.id, ...(block.taskId ? { taskId: block.taskId } : {}) })),
    ...day.tray.flatMap(group => group.tasks).map(task => ({ key: `task:${task.id}`, label: task.title, taskId: task.id })),
  ], [blocks, day.tray])

  if (tab === 'focus') return <FocusView active={day.focus.active} sessions={day.focus.sessions} targets={targets} preset={focusPreset} />
  if (tab === 'review') return <ReviewView key={day.date} day={day} />
  return <PlanView day={day} blocks={blocks} today={today} lookup={lookup} busy={busy.intervals} targets={targets}
    focusPreset={focusPreset} setFocusPreset={setFocusPreset} areas={tasks.data?.areas ?? []} tasks={tasks.data} />
}

function PlanView({ day, blocks, today, lookup, busy, targets, focusPreset, setFocusPreset, areas, tasks }: {
  day: DayOverview; blocks: TimeBlock[]; today: string; lookup: ReturnType<typeof useAreaLookup>
  busy: ReturnType<typeof useBusyIntervals>['intervals']; targets: FocusTarget[]
  focusPreset: FocusTarget | null; setFocusPreset: (target: FocusTarget | null) => void
  areas: NonNullable<ReturnType<typeof useTasks>['data']>['areas']; tasks: ReturnType<typeof useTasks>['data']
}) {
  const now = useNow(30_000)
  const mutations = useBlockMutations()
  const savePlan = useSavePlan()
  const moveTasks = useTasksWrite(taskClient.reschedule)
  const [selectedTask, setSelectedTask] = useState<string | null>(null)
  const [selectedBlock, setSelectedBlock] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const { plan, totals } = day
  const window: Span = { start: plan.availableStartMinute, end: plan.availableEndMinute }
  const conflicts = useMemo(() => findConflicts(blocks, busy), [blocks, busy])
  const trayTasks = day.tray.flatMap(group => group.tasks)
  const block = blocks.find(item => item.id === selectedBlock) ?? null

  const busySpans = () => [
    ...blocks.filter(item => item.status !== 'skipped').flatMap(item => blockSpan(item, day.date) ?? []),
    ...busy.flatMap(item => blockSpan({ ...item, durationMinutes: Math.round((item.endMs - item.startMs) / 60_000) }, day.date) ?? []),
  ]
  const earliest = () => day.date === today ? snap(minutesOf(wallTimeOf(Date.now())) + 7) : 0
  const freeStart = (duration: number) => nextFreeSlot(busySpans(), duration, earliest(), window)

  const create = (task: TrayTask, start: number) => {
    const duration = taskDuration(task.estimateMinutes)
    const span = { start, end: Math.min(DAY_MINUTES, start + duration) }
    mutations.create.mutate({ id: crypto.randomUUID(), taskId: task.id, kind: 'task', ...placementOf(span, day.date, systemZone()) }, {
      onSuccess: result => {
        setSelectedTask(null)
        setNotice(result.conflicts.length > 0 ? `${task.title} scheduled at ${timeOf(span.start)}. It overlaps another block.` : `${task.title} scheduled at ${timeOf(span.start)}.`)
      },
    })
  }
  const scheduleNext = (task: TrayTask) => {
    const start = freeStart(taskDuration(task.estimateMinutes))
    if (start === null) setNotice(`No free ${formatMinutes(taskDuration(task.estimateMinutes))} left on this day. Drag ${task.title} onto the timeline to overlap a block.`)
    else create(task, start)
  }
  const move = (target: TimeBlock, span: Span, date = day.date) => {
    const shift = (span.start - (blockSpan(target, day.date)?.start ?? 0)) * 60_000
    mutations.reschedule.mutate({
      id: target.id, expectedRevision: target.revision, ...placementOf(span, date, systemZone()),
      ...(date === day.date ? { preview: { startMs: target.startMs + shift, endMs: target.startMs + shift + (span.end - span.start) * 60_000 } } : {}),
    })
  }
  const savePriorities = (priorities: string[]) => savePlan.mutate({
    date: plan.date, expectedRevision: plan.revision, availableStartMinute: plan.availableStartMinute,
    availableEndMinute: plan.availableEndMinute, notes: plan.notes, priorities,
  })
  const togglePriority = (taskId: string) => {
    const has = plan.priorities.includes(taskId)
    if (!has && plan.priorities.length >= 5) { setNotice('A day has at most five priorities. Remove one first.'); return }
    savePriorities(has ? plan.priorities.filter(id => id !== taskId) : [...plan.priorities, taskId])
  }
  const moveSuggestion = (suggestion: Suggestion) => {
    const tomorrow = addDays(day.date, 1)
    const target = suggestion.blockId ? blocks.find(item => item.id === suggestion.blockId) : undefined
    const span = target && blockSpan(target, day.date)
    if (target && span) move(target, span, tomorrow)
    else moveTasks.mutate({ ids: [suggestion.taskId], plannedDate: tomorrow, someday: false })
  }
  const error = mutations.create.error ?? mutations.reschedule.error ?? savePlan.error ?? moveTasks.error

  return <div className="pl-layout">
    <Tray date={day.date} groups={day.tray} selectedId={selectedTask} priorities={plan.priorities}
      onSelect={setSelectedTask} onSchedule={scheduleNext} onTogglePriority={togglePriority} scheduling={mutations.create.isPending} />

    <section className="pl-day card" aria-labelledby="pl-day-title">
      <div className="pl-card-head">
        <h2 id="pl-day-title">{formatDay(day.date)}</h2>
        <Button onClick={() => { setAdding(true); setSelectedBlock(null) }}>+ Add block</Button>
      </div>
      <Availability day={day} pending={savePlan.isPending} onSave={(start, end) => savePlan.mutate({
        date: plan.date, expectedRevision: plan.revision, availableStartMinute: start, availableEndMinute: end, notes: plan.notes, priorities: plan.priorities,
      })} />
      {totals.overloaded && <div className="pl-warning" role="alert">
        <p><strong>Over by {formatMinutes(-totals.freeMinutes)}.</strong> {formatMinutes(totals.committedMinutes)} committed for {formatMinutes(totals.availableMinutes)} available.</p>
        {day.suggestions.length > 0 && <>
          <p className="small">Optional: work you could move to tomorrow (nothing moves unless you choose).</p>
          <ul className="pl-suggestions">
            {day.suggestions.map(suggestion => <li key={suggestion.blockId ?? suggestion.taskId}>
              <span>{suggestion.title} · {formatMinutes(suggestion.minutes)}{suggestion.dueDate ? ` · due ${formatDay(suggestion.dueDate)}` : ''}</span>
              <Button onClick={() => moveSuggestion(suggestion)} disabled={mutations.reschedule.isPending || moveTasks.isPending}>Move to tomorrow</Button>
            </li>)}
          </ul>
        </>}
      </div>}
      {conflicts.size > 0 && <p className="pl-conflicts small" role="note">⚠ {conflicts.size} block{conflicts.size === 1 ? '' : 's'} overlap. Overlaps are allowed but marked.</p>}
      {notice && <p role="status" className="small pl-notice">{notice} <button type="button" className="link" onClick={() => setNotice(null)}>Dismiss</button></p>}
      {error && <ErrorNotice error={error} />}
      {adding && <AddBlockForm date={day.date} areas={areas} defaultStart={freeStart(60) ?? window.start} mutations={mutations}
        onDone={id => { setAdding(false); if (id) setSelectedBlock(id) }} />}
      {block && <BlockPanel key={`${block.id}:${block.revision}`} block={block} date={day.date} conflicts={conflicts.get(block.id)} mutations={mutations}
        onMove={(target, span) => move(target, span)} onClose={() => setSelectedBlock(null)}
        onFocus={target => setFocusPreset({ key: `block:${target.id}`, label: target.title, blockId: target.id, ...(target.taskId ? { taskId: target.taskId } : {}) })}
        focusDisabled={day.focus.active !== null}
        priority={block.taskId ? plan.priorities.includes(block.taskId) : null}
        onTogglePriority={() => block.taskId && togglePriority(block.taskId)} />}
      {blocks.length === 0 && <p className="muted pl-empty">No blocks yet. Drag a task here, press S on a task, or add a block.</p>}
      <Timeline date={day.date} today={today} now={now} blocks={blocks} busy={busy} window={window} conflicts={conflicts}
        selectedId={selectedBlock} lookup={lookup} onSelect={id => { setSelectedBlock(id); if (id) setAdding(false) }}
        onChange={(target, span) => move(target, span)}
        onDropTask={(taskId, start) => { const task = trayTasks.find(item => item.id === taskId); if (task) create(task, start) }}
        dropDuration={taskId => taskDuration(trayTasks.find(item => item.id === taskId)?.estimateMinutes ?? null)} />
    </section>

    <div className="pl-side">
      <section className="card" aria-labelledby="pl-focus-card"><h2 id="pl-focus-card">Focus Session</h2>
        <FocusTimer active={day.focus.active} targets={targets} preset={focusPreset} /></section>
      <section className="card" aria-labelledby="pl-plan-card"><h2 id="pl-plan-card">Today's Plan</h2>
        <TodaysPlan blocks={blocks} priorities={plan.priorities} tasks={tasks} /></section>
      <section className="card" aria-labelledby="pl-breakdown-card"><h2 id="pl-breakdown-card">Time Breakdown</h2>
        <Breakdown items={day.breakdown} /></section>
    </div>
  </div>
}

const toMinute = (value: string) => value === '00:00' ? DAY_MINUTES : minutesOf(value)
const toInput = (minute: number) => minute >= DAY_MINUTES ? '00:00' : timeOf(minute)

/** Available-time indicator with an inline editor for the day's window. */
function Availability({ day, pending, onSave }: { day: DayOverview; pending: boolean; onSave: (start: number, end: number) => void }) {
  const { plan, totals } = day
  const [editing, setEditing] = useState(false)
  const [start, setStart] = useState(toInput(plan.availableStartMinute))
  const [end, setEnd] = useState(toInput(plan.availableEndMinute))
  const startMinute = minutesOf(start || '00:00')
  const endMinute = toMinute(end || '00:00')
  const valid = /^\d\d:\d\d$/.test(start) && /^\d\d:\d\d$/.test(end) && startMinute < DAY_MINUTES && endMinute > startMinute
  const used = totals.availableMinutes === 0 ? 0 : Math.min(1, totals.committedMinutes / totals.availableMinutes)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!valid) return
    onSave(startMinute, endMinute)
    setEditing(false)
  }
  return <div className="pl-available">
    <div className="pl-available-row">
      <span>Available {toInput(plan.availableStartMinute)}–{plan.availableEndMinute >= DAY_MINUTES ? 'midnight' : toInput(plan.availableEndMinute)} · {formatMinutes(totals.availableMinutes)}</span>
      <span className="muted small">{formatMinutes(totals.plannedMinutes)} planned
        {totals.unscheduledMinutes > 0 ? ` + ${formatMinutes(totals.unscheduledMinutes)} unscheduled` : ''}
        {totals.unestimatedTasks > 0 ? ` + ${totals.unestimatedTasks} without estimate` : ''}
        {' · '}{totals.freeMinutes >= 0 ? `${formatMinutes(totals.freeMinutes)} free` : `${formatMinutes(-totals.freeMinutes)} over`}</span>
      <Button className="ghost" aria-expanded={editing} onClick={() => setEditing(value => !value)}>{editing ? 'Cancel' : 'Edit hours'}</Button>
    </div>
    <div className={`pl-progress${totals.overloaded ? ' over' : ''}`} role="meter" aria-label="Committed share of available time"
      aria-valuemin={0} aria-valuemax={totals.availableMinutes} aria-valuenow={Math.min(totals.committedMinutes, totals.availableMinutes)}>
      <span style={{ width: `${used * 100}%` }} />
    </div>
    {editing && <form className="pl-inline-form" onSubmit={submit}>
      <label>From<input type="time" step={900} value={start} onChange={event => setStart(event.target.value)} /></label>
      <label>Until<input type="time" step={900} value={end} onChange={event => setEnd(event.target.value)} aria-describedby="pl-until-help" /></label>
      <Button type="submit" className="primary" disabled={!valid || pending}>Save hours</Button>
      <span id="pl-until-help" className="muted small">00:00 means midnight.</span>
    </form>}
  </div>
}

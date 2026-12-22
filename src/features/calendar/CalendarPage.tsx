// Owner: Agent E (M2). Calendar workspace: Day, Week, Month, Agenda and
// Upcoming deadlines over shared data (events, time blocks, tasks).
import { useMilestonesInRange } from '../projects/query'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { navigate, useLocation } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import type { Area, CommandError, Task } from '../../lib/contracts'
import { addDays, systemZone, timeOf } from '../../lib/time'
import { ConfirmDialog, Dialog, Menu } from '../home/Dialog'
import type { TimeBlock } from '../schedule/contracts'
import { createBlockOptions, deleteBlockOptions, rescheduleBlockOptions, useTimeBlocks } from '../schedule/query'
import { useTasks, useToday } from '../tasks/query'
import type { Occurrence, Scope, TaskExport, Timing } from './contracts'
import { EventDialog, ScopeDialog } from './EventDialog'
import { ExternalCalendarManager } from './ExternalCalendarSettings'
import { EventPanel, selectionKey, type Selection } from './EventPanel'
import {
  allDayTiming, datesOf, deadlinesOn, layerLabels, layers as layerIds, localDateOf, occurrenceKey, parseCalendarParam,
  plannedOn, rangeLabel, shiftedTiming, stepFocus, timedTiming, viewLabels, viewRange, views, type Layer, type ViewId,
} from './grid'
import { downloadText, exportFileName, importMessages, importSummary, readIcsFile } from './ics'
import { AgendaList, DeadlinesView, MonthGrid } from './ListViews'
import { useCalendarEvent, useExportIcs, useImportIcs, useMoveEvent, useOccurrences } from './query'
import { TimeGrid, type GridHandlers, type Shift } from './TimeGrid'
import type { ImportReport } from './contracts'
import '../tasks/tasks.css'
import './calendar.css'

const viewStorage = 'homebase.calendar.view'
const layerStorage = 'homebase.calendar.layers'

function stored<T>(key: string, valid: (value: unknown) => value is T, fallback: T): T {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(key) ?? 'null')
    return valid(value) ? value : fallback
  } catch {
    return fallback
  }
}
const isView = (value: unknown): value is ViewId => views.some(view => view === value)
const isLayers = (value: unknown): value is Record<Layer, boolean> =>
  value !== null && typeof value === 'object' && layerIds.every(id => typeof (value as Record<string, unknown>)[id] === 'boolean')

type PendingMove = { occurrence: Occurrence; timing: Timing; preview: Pick<Occurrence, 'startMs' | 'endMs' | 'startDate' | 'endDate'> }
type Dialogs =
  | { kind: 'create'; timing: Timing }
  | { kind: 'edit'; occurrence: Occurrence }
  | { kind: 'duplicate'; occurrence: Occurrence }
  | { kind: 'import-report'; report: ImportReport }
  | { kind: 'export' }
  | { kind: 'external' }
  | { kind: 'delete-block'; block: TimeBlock }
  | null

const clampDuration = (minutes: number) => Math.max(5, Math.min(1440, minutes))

export default function CalendarPage() {
  const { param } = useLocation()
  const link = parseCalendarParam(param)
  const today = useToday()
  const focus = link.date ?? today
  const [view, setViewState] = useState<ViewId>(() => stored(viewStorage, isView, 'month'))
  const [layers, setLayers] = useState<Record<Layer, boolean>>(() => stored(layerStorage, isLayers, { events: true, deadlines: true, tasks: true }))
  const [selection, setSelection] = useState<Selection | null>(null)
  const [dialog, setDialog] = useState<Dialogs>(null)
  const [pendingMove, setPendingMove] = useState<PendingMove | null>(null)
  const [status, setStatus] = useState('')
  const [nowMs, setNowMs] = useState(() => Date.now())
  const fileInput = useRef<HTMLInputElement>(null)
  const client = useQueryClient()

  useEffect(() => { const timer = setInterval(() => setNowMs(Date.now()), 60_000); return () => clearInterval(timer) }, [])
  const setView = (next: ViewId) => { setViewState(next); localStorage.setItem(viewStorage, JSON.stringify(next)) }
  const toggleLayer = (layer: Layer) => setLayers(current => {
    const next = { ...current, [layer]: !current[layer] }
    localStorage.setItem(layerStorage, JSON.stringify(next))
    return next
  })
  const setFocus = (date: string) => navigate('calendar', date)

  const range = viewRange(view, focus)
  const occurrences = useOccurrences(range.from, range.to)
  const blocks = useTimeBlocks(range.from, range.to)
  const tasksQuery = useTasks()
  const milestones = useMilestonesInRange(range.from, range.to)
  const moveEvent = useMoveEvent()
  const createBlock = useMutation(createBlockOptions(client))
  const moveBlock = useMutation(rescheduleBlockOptions(client))
  const deleteBlock = useMutation(deleteBlockOptions(client))
  const importIcs = useImportIcs()

  // `#calendar/<eventId>`: open the event's day, then select it.
  const linked = useCalendarEvent(link.eventId)
  const [pendingSelect, setPendingSelect] = useState<string | null>(null)
  useEffect(() => {
    if (linked.data) { setPendingSelect(linked.data.id); navigate('calendar', linked.data.startDate) }
  }, [linked.data])
  useEffect(() => {
    if (!pendingSelect || !occurrences.data) return
    const found = occurrences.data.occurrences.find(item => item.eventId === pendingSelect)
    if (found) { setSelection({ kind: 'event', occurrence: found }); setPendingSelect(null) }
  }, [pendingSelect, occurrences.data])

  const occurrenceList = occurrences.data?.occurrences ?? []
  const blockList = blocks.data ?? []
  const taskList = tasksQuery.data?.tasks ?? []
  const areas = useMemo(() => new Map((tasksQuery.data?.areas ?? []).map(area => [area.id, area])), [tasksQuery.data])
  const taskLayers = useMemo(() => ({
    deadlines: (date: string) => deadlinesOn(taskList, date),
    planned: (date: string) => plannedOn(taskList, blockList, date),
    milestones: (date: string) => (milestones.data ?? []).filter(item => item.dueDate === date),
  }), [taskList, blockList, milestones.data])

  // Keep the selection in step with fresh data.
  const live: Selection | null = useMemo(() => {
    if (!selection) return null
    if (selection.kind === 'event') {
      const found = occurrenceList.find(item => occurrenceKey(item) === occurrenceKey(selection.occurrence))
      if (found) return { kind: 'event', occurrence: found }
      return selection.occurrence.externalSource ? null : selection
    }
    if (selection.kind === 'block') {
      const found = blockList.find(item => item.id === selection.block.id)
      return found ? { kind: 'block', block: found } : selection
    }
    const found = taskList.find(item => item.id === selection.task.id)
    return found ? { ...selection, task: found } : null
  }, [selection, occurrenceList, blockList, taskList])
  const selected = selectionKey(live)

  const report = (error: CommandError) => setStatus(error.code === 'conflict'
    ? 'That changed elsewhere and was reloaded. Try again.' : 'Homebase couldn’t save that change.')

  const runMove = (move: PendingMove, scope: Scope) => {
    setPendingMove(null)
    const { occurrence, timing, preview } = move
    moveEvent.mutate({
      id: occurrence.eventId, expectedRevision: occurrence.revision, scope,
      occurrenceDate: occurrence.recurring ? occurrence.occurrenceDate : null,
      newId: scope === 'following' ? crypto.randomUUID() : null, timing, preview,
    }, { onSuccess: () => setStatus(`Moved “${occurrence.title}”.`), onError: report })
  }

  const handlers: GridHandlers = {
    onSelect: setSelection,
    onCreate: (date, minutes) => setDialog({
      kind: 'create', timing: minutes === null ? allDayTiming(date, 1, systemZone()) : timedTiming(date, minutes, 60, systemZone()),
    }),
    onShiftEvent: (occurrence, shift: Shift) => {
      if (occurrence.externalSource || (occurrence.allDay && shift.days === 0)) return
      const timing = shiftedTiming(occurrence, shift.days, shift.minutes, systemZone(), occurrence.allDay ? 0 : shift.resize)
      const offset = shift.days * 86_400_000 + shift.minutes * 60_000
      const preview = occurrence.allDay
        ? { startMs: null, endMs: null, startDate: timing.startDate, endDate: timing.endDate }
        : { startMs: occurrence.startMs! + offset, endMs: occurrence.endMs! + offset + shift.resize * 60_000, startDate: timing.startDate, endDate: timing.endDate }
      const move = { occurrence, timing, preview }
      if (!occurrence.recurring) runMove(move, 'series')
      else if (occurrence.overridden) runMove(move, 'occurrence')
      else setPendingMove(move)
    },
    onShiftBlock: (block, shift: Shift) => {
      const local = new Date(block.startMs)
      let minutes = local.getHours() * 60 + local.getMinutes() + shift.minutes
      let date = addDays(localDateOf(block.startMs), shift.days)
      const overflow = Math.floor(minutes / 1440)
      minutes -= overflow * 1440
      date = addDays(date, overflow)
      const duration = clampDuration(block.durationMinutes + shift.resize)
      const offset = shift.days * 86_400_000 + shift.minutes * 60_000
      moveBlock.mutate({
        id: block.id, expectedRevision: block.revision, date, startTime: timeOf(minutes), durationMinutes: duration,
        timeZone: systemZone(), preview: { startMs: block.startMs + offset, endMs: block.startMs + offset + duration * 60_000 },
      }, {
        onSuccess: result => setStatus(result.conflicts.length > 0
          ? `Moved “${block.title}”. It overlaps ${result.conflicts.length} other block${result.conflicts.length === 1 ? '' : 's'}.`
          : `Moved “${block.title}”.`),
        onError: report,
      })
    },
    onDropTask: (taskId, date, minutes) => scheduleTask(taskList.find(task => task.id === taskId), date, minutes ?? 9 * 60, null),
  }

  function scheduleTask(task: Task | undefined, date: string, minutes: number, duration: number | null) {
    if (!task || task.status !== 'open') { setStatus('Only open tasks can be scheduled.'); return }
    createBlock.mutate({
      id: crypto.randomUUID(), kind: 'task', taskId: task.id, date, startTime: timeOf(minutes),
      durationMinutes: clampDuration(duration ?? task.estimateMinutes ?? 60), timeZone: systemZone(),
    }, {
      onSuccess: result => {
        setStatus(`Scheduled “${task.title}” on ${date} at ${result.block.startTime}${result.conflicts.length > 0
          ? `; it overlaps ${result.conflicts.length} other block${result.conflicts.length === 1 ? '' : 's'}` : ''}. Its deadline is unchanged.`)
        setSelection({ kind: 'block', block: result.block })
      },
      onError: report,
    })
  }

  const onPickFile = async (file: File) => {
    try {
      const content = await readIcsFile(file)
      importIcs.mutate({ content, timeZone: systemZone() }, {
        onSuccess: result => setDialog({ kind: 'import-report', report: result }),
        onError: () => setStatus('That file couldn’t be imported. Check that it is a valid .ics calendar file.'),
      })
    } catch {
      setStatus('That file is too large to import (2 MB at most).')
    }
  }

  const loading = occurrences.isPending || blocks.isPending || tasksQuery.isPending
  const errors = [occurrences.error, blocks.error, tasksQuery.error].filter((error): error is CommandError => error !== null)
  const dates = datesOf(range)
  const areaList = tasksQuery.data?.areas ?? []
  const empty = !loading && errors.length === 0 && occurrenceList.length === 0 && blockList.length === 0 && view !== 'deadlines'

  return <section className="calendar-page" aria-labelledby="calendar-title">
    <header className="calendar-header">
      <h1 id="calendar-title" tabIndex={-1}><span className="calendar-title-icon" aria-hidden="true">▦</span>Calendar</h1>
      <span className="spacer" />
      <div className="calendar-layers filter-bar" role="group" aria-label="Show layers">
        {layerIds.map(layer => <Button key={layer} aria-pressed={layers[layer]} className={`layer-${layer}`} onClick={() => toggleLayer(layer)}>
          <span className="calendar-dot" aria-hidden="true" />{layerLabels[layer]}</Button>)}
      </div>
      <Menu label="More calendar actions">{close => <>
        <button type="button" onClick={() => { close(); setDialog({ kind: 'external' }) }}>External calendars…</button>
        <button type="button" onClick={() => { close(); fileInput.current?.click() }}>Import .ics file…</button>
        <button type="button" onClick={() => { close(); setDialog({ kind: 'export' }) }}>Export .ics file…</button>
      </>}</Menu>
      <input ref={fileInput} type="file" accept=".ics,text/calendar" hidden tabIndex={-1} aria-hidden="true"
        onChange={event => { const file = event.currentTarget.files?.[0]; event.currentTarget.value = ''; if (file) void onPickFile(file) }} />
    </header>
    <div className="calendar-toolbar">
      <div className="calendar-views" role="tablist" aria-label="Calendar view">
        {views.map(id => <button key={id} type="button" role="tab" aria-selected={view === id} className={view === id ? 'active' : ''}
          onClick={() => setView(id)}>{id === 'deadlines' ? 'Upcoming deadlines' : viewLabels[id]}</button>)}
      </div>
      <span className="spacer" />
      <Button className="primary" onClick={() => handlers.onCreate(focus, 9 * 60)}>+ Event</Button>
    </div>
    <div className="calendar-nav">
      <Button className="icon" aria-label="Previous" onClick={() => setFocus(stepFocus(view, focus, -1))}>‹</Button>
      <Button className="icon" aria-label="Next" onClick={() => setFocus(stepFocus(view, focus, 1))}>›</Button>
      <Button onClick={() => setFocus(today)} disabled={focus === today}>Today</Button>
      <h2 className="calendar-label" aria-live="polite">{view === 'deadlines' ? 'Next 30 days' : rangeLabel(view, focus)}</h2>
      {importIcs.isPending && <span className="muted small" role="status">Importing…</span>}
      {loading && <span className="muted small" role="status">Loading calendar…</span>}
    </div>
    <p className="calendar-status muted small" role="status">{status}</p>
    {errors.length > 0 && <ErrorNotice error={errors[0]}>
      <Button onClick={() => { void occurrences.refetch(); void blocks.refetch(); void tasksQuery.refetch() }}>Retry</Button>
    </ErrorNotice>}
    {occurrences.data?.truncated && <p className="warning-text small">Too many occurrences to show them all here. Narrow the view.</p>}
    {empty && <p className="muted small calendar-empty">Nothing scheduled here yet. Click a day or time, or use + Event, to add one.</p>}
    <div className={`calendar-layout${live ? ' with-panel' : ''}`}>
      <div className="calendar-main">
        {(view === 'day' || view === 'week') && <TimeGrid dates={dates} today={today} nowMs={nowMs} occurrences={occurrenceList}
          blocks={blockList} tasks={taskLayers} layers={layers} areas={areas} selected={selected} handlers={handlers} />}
        {view === 'month' && <MonthGrid focus={focus} today={today} occurrences={occurrenceList} blocks={blockList} tasks={taskLayers}
          layers={layers} areas={areas} selected={selected} handlers={handlers} onOpenDay={date => { setView('day'); setFocus(date) }} />}
        {view === 'agenda' && <AgendaList focus={focus} occurrences={occurrenceList} blocks={blockList} tasks={taskLayers} layers={layers}
          areas={areas} selected={selected} onSelect={setSelection} onCreate={() => handlers.onCreate(focus, 9 * 60)} />}
        {view === 'deadlines' && <DeadlinesView tasks={taskList} today={today} selected={selected} onSelect={setSelection} />}
      </div>
      {live && <EventPanel selection={live} areas={areaList} tasks={taskList} onClose={() => setSelection(null)}
        onEdit={occurrence => setDialog({ kind: 'edit', occurrence })}
        onDuplicate={occurrence => setDialog({ kind: 'duplicate', occurrence })}
        onDeleted={() => { setSelection(null); setStatus('Event deleted.') }}
        onScheduleTask={(task, date, minutes, duration) => scheduleTask(task, date, minutes, duration)}
        onDeleteBlock={block => setDialog({ kind: 'delete-block', block })}
        scheduling={createBlock.isPending} schedulingError={createBlock.error} />}
    </div>

    {pendingMove && <ScopeDialog title={`Move “${pendingMove.occurrence.title}”`} scopes={['occurrence', 'following', 'series']}
      onChoose={scope => runMove(pendingMove, scope)} onClose={() => setPendingMove(null)} />}
    {dialog?.kind === 'create' && <EventDialog mode="create" timing={dialog.timing} areas={areaList} tasks={taskList}
      onClose={() => setDialog(null)} onSaved={(_, date) => { setStatus('Event created.'); if (date < range.from || date >= range.to) setFocus(date) }} />}
    {(dialog?.kind === 'edit' || dialog?.kind === 'duplicate') && <SeriesDialog key={dialog.kind} mode={dialog.kind} occurrence={dialog.occurrence}
      areas={areaList} tasks={taskList} onClose={() => setDialog(null)} onSaved={message => setStatus(message)} />}
    {dialog?.kind === 'import-report' && <ImportReportDialog report={dialog.report} onClose={() => setDialog(null)} />}
    {dialog?.kind === 'external' && <Dialog title="External calendars" onClose={() => setDialog(null)}
      actions={<Button onClick={() => setDialog(null)}>Done</Button>}><ExternalCalendarManager /></Dialog>}
    {dialog?.kind === 'export' && <ExportDialog today={today} onClose={() => setDialog(null)} />}
    {dialog?.kind === 'delete-block' && <ConfirmDialog title="Remove time block?"
      message={`“${dialog.block.title}” leaves the calendar and planner. A linked task keeps its planned date and deadline.`}
      confirm="Remove" danger onClose={() => setDialog(null)} onConfirm={() => {
        const block = dialog.block
        setDialog(null)
        deleteBlock.mutate(block.id, { onSuccess: () => { setSelection(null); setStatus('Time block removed.') }, onError: report })
      }} />}
  </section>
}

/** Loads the series, then opens the edit or duplicate dialog. */
function SeriesDialog({ mode, occurrence, areas, tasks, onClose, onSaved }: {
  mode: 'edit' | 'duplicate'; occurrence: Occurrence; areas: Area[]; tasks: Task[]
  onClose: () => void; onSaved: (message: string) => void
}) {
  const series = useCalendarEvent(occurrence.eventId)
  if (!series.data) return <Dialog title={mode === 'edit' ? 'Edit event' : 'Duplicate event'} onClose={onClose}
    actions={<Button onClick={onClose}>Close</Button>}>
    {series.error ? <ErrorNotice error={series.error} /> : series.data === null ? <p>This event no longer exists.</p> : <p role="status">Loading…</p>}
  </Dialog>
  if (mode === 'edit') return <EventDialog mode="edit" occurrence={occurrence} series={series.data} areas={areas} tasks={tasks}
    onClose={onClose} onSaved={() => onSaved('Event saved.')} />
  const timing: Timing = {
    allDay: occurrence.allDay, startDate: occurrence.startDate, startTime: occurrence.startTime,
    endDate: occurrence.endDate, endTime: occurrence.endTime, timeZone: occurrence.timeZone,
  }
  return <EventDialog mode="create" timing={timing} areas={areas} tasks={tasks} onClose={onClose} onSaved={() => onSaved('Event duplicated.')}
    copyOf={{ ...series.data, title: occurrence.title, notes: occurrence.notes, location: occurrence.location, recurrence: null }} />
}

function ImportReportDialog({ report, onClose }: { report: ImportReport; onClose: () => void }) {
  return <Dialog title="Calendar imported" onClose={onClose} actions={<Button className="primary" autoFocus onClick={onClose}>Done</Button>}>
    <p>{importSummary(report)}</p>
    {report.notes.length > 0 && <ul className="calendar-import-notes">
      {report.notes.slice(0, 50).map((note, index) => <li key={index}>
        <strong>{note.title ?? note.uid ?? 'Calendar file'}</strong>: {importMessages[note.code]}
      </li>)}
      {report.notes.length > 50 && <li className="muted">{report.notes.length - 50} more notes.</li>}
    </ul>}
    <p className="muted small">Importing the same file again updates these events instead of duplicating them.</p>
  </Dialog>
}

function ExportDialog({ today, onClose }: { today: string; onClose: () => void }) {
  const [tasks, setTasks] = useState<TaskExport>('none')
  const [text, setText] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const exporter = useExportIcs()
  const name = exportFileName(today)
  return <Dialog title="Export calendar" onClose={onClose} actions={<>
    <Button onClick={onClose}>Close</Button>
    <Button className="primary" disabled={exporter.isPending} onClick={() => exporter.mutate(tasks, {
      onSuccess: value => { setText(value); downloadText(value, name) },
    })}>{exporter.isPending ? 'Exporting…' : 'Export .ics'}</Button>
  </>}>
    <p>Exports your Homebase events, including repeats and changed occurrences, as an iCalendar file.</p>
    <fieldset className="calendar-scope">
      <legend>Task deadlines</legend>
      {([['none', 'Don’t include'], ['events', 'As all-day events'], ['todos', 'As to-dos (VTODO)']] as const).map(([value, label]) =>
        <label key={value} className="w-check"><input type="radio" name="tasks" checked={tasks === value} onChange={() => setTasks(value)} />{label}</label>)}
    </fieldset>
    {exporter.error && <ErrorNotice error={exporter.error} />}
    {text !== null && <div className="calendar-export">
      <p className="muted small" role="status">Saved as {name} in your downloads folder. If no file appears, copy the text below into a file.</p>
      <textarea readOnly rows={5} value={text} aria-label="Exported calendar text" />
      <Button onClick={() => void navigator.clipboard?.writeText(text).then(() => setCopied(true), () => setCopied(false))}>
        {copied ? 'Copied' : 'Copy text'}</Button>
    </div>}
  </Dialog>
}


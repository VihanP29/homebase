// Owner: Agent P (M5). Activity timeline workspace (PROJECT_BRIEF §18,
// timeline mock): Today / This week / This month / a chosen range, kind tabs,
// project, topic and area filters, search, a day-grouped vertical timeline
// with links to the originating entities, manual entries, hide and delete
// with confirmation, the activity heatmap, a range summary and export.
import { useMemo, useState } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { href } from '../../app/routes'
import { formatWallTime, systemZone, today as todayOf } from '../../lib/time'
import { ConfirmDialog, Menu } from '../home/Dialog'
import type { Group, Ref, TimelineItem, TimelineQuery } from './contracts'
import { EntryDialog } from './EntryDialog'
import { ExportDialog } from './ExportDialog'
import { Heatmap } from './Heatmap'
import {
  countOf, dayHeading, groupGlyphs, groupLabels, itemHref, rangeKinds, rangeLabel, rangeOf, shiftRange, stateNote,
  summaryLines, tabsFor, timelineMessage, validRange, type Range, type RangeKind,
} from './logic'
import { useDeleteEntry, useDeleteEvent, useSetEventHidden, useTimeline } from './query'
import '../home/home.css'
import './timeline.css'

type Filters = { group: Group | null; projectId: string; topicId: string; areaId: string; search: string; includeHidden: boolean }
const noFilters: Filters = { group: null, projectId: '', topicId: '', areaId: '', search: '', includeHidden: false }

type Modal =
  | { kind: 'add' }
  | { kind: 'edit'; item: TimelineItem }
  | { kind: 'delete'; item: TimelineItem }
  | { kind: 'export' }

export function queryOf(range: Range, timeZone: string, filters: Filters): TimelineQuery {
  return {
    from: range.from, to: range.to, timeZone, groups: filters.group ? [filters.group] : [],
    projectId: filters.projectId || null, topicId: filters.topicId || null, areaId: filters.areaId || null,
    search: filters.search.trim() || null, includeHidden: filters.includeHidden,
    // The Timeline is the workspace that owns manual entries, so it shows them in full.
    redact: false,
  }
}

export default function TimelinePage() {
  const [today] = useState(() => todayOf())
  const [timeZone] = useState(systemZone)
  const [kind, setKind] = useState<RangeKind>('week')
  const [range, setRange] = useState<Range>(() => rangeOf('week', today))
  const [draftRange, setDraftRange] = useState<Range>(range)
  const [filters, setFilters] = useState<Filters>(noFilters)
  const [modal, setModal] = useState<Modal | null>(null)
  const [status, setStatus] = useState('')
  const query = useTimeline(useMemo(() => queryOf(range, timeZone, filters), [range, timeZone, filters]))
  const view = query.data
  const label = rangeLabel(kind, range, today)
  const update = (patch: Partial<Filters>) => setFilters(current => ({ ...current, ...patch }))
  const filtersOn = filters.projectId !== '' || filters.topicId !== '' || filters.areaId !== '' || filters.search.trim() !== ''

  function choose(next: RangeKind) {
    setKind(next)
    if (next !== 'custom') { const value = rangeOf(next, today); setRange(value); setDraftRange(value) }
  }
  function shift(direction: -1 | 1) {
    const next = shiftRange(kind, range, direction)
    setRange(next)
    setDraftRange(next)
  }
  function pickDay(date: string) {
    setKind('custom')
    setRange({ from: date, to: date })
    setDraftRange({ from: date, to: date })
  }

  return <div className="tasks-layout timeline-layout with-inspector">
    <div className="page-column wide">
      <header className="page-header timeline-header">
        <h1 tabIndex={-1}><span className="timeline-title-glyph" aria-hidden="true">⋮</span> Timeline</h1>
        <div className="form-actions">
          <Button onClick={() => setModal({ kind: 'export' })}>Export…</Button>
          <Button className="primary" onClick={() => setModal({ kind: 'add' })}>+ Add entry</Button>
        </div>
      </header>

      <div className="timeline-range" role="group" aria-label="Period">
        {rangeKinds.map(entry => <Button key={entry.id} aria-pressed={kind === entry.id} onClick={() => choose(entry.id)}>{entry.label}</Button>)}
        <span className="timeline-range-nav">
          <Button aria-label="Previous period" onClick={() => shift(-1)}>‹</Button>
          <strong aria-live="polite">{label}</strong>
          <Button aria-label="Next period" onClick={() => shift(1)}>›</Button>
        </span>
      </div>
      {kind === 'custom' && <form className="timeline-custom" onSubmit={event => {
        event.preventDefault()
        if (validRange(draftRange)) setRange(draftRange)
      }}>
        <label>From <input type="date" value={draftRange.from} onChange={event => setDraftRange({ ...draftRange, from: event.target.value })} /></label>
        <label>To <input type="date" value={draftRange.to} onChange={event => setDraftRange({ ...draftRange, to: event.target.value })} /></label>
        <Button type="submit" disabled={!validRange(draftRange)}>Show</Button>
        {!validRange(draftRange) && <span className="danger-text small" role="alert">Choose an end date on or after the start, within ten years.</span>}
      </form>}

      <nav className="timeline-tabs" aria-label="Activity kinds">
        <Button aria-pressed={filters.group === null} onClick={() => update({ group: null })}>
          All{view && <span className="muted"> {view.counts.reduce((sum, count) => sum + count.count, 0)}</span>}</Button>
        {tabsFor(view?.counts ?? []).map(group => <Button key={group} aria-pressed={filters.group === group} onClick={() => update({ group })}>
          {groupLabels[group]}{view && <span className="muted"> {countOf(view.counts, group)}</span>}</Button>)}
      </nav>

      <div className="timeline-filters" role="search">
        <label className="timeline-hidden-label" htmlFor="timeline-search">Search the timeline</label>
        <input id="timeline-search" type="search" placeholder="Search the timeline…" maxLength={200} value={filters.search}
          onChange={event => update({ search: event.target.value })} />
        <RefSelect label="Project" every="Every project" value={filters.projectId} options={view?.options.projects} onChange={projectId => update({ projectId })} />
        <RefSelect label="Learning topic" every="Every topic" value={filters.topicId} options={view?.options.topics} onChange={topicId => update({ topicId })} />
        <RefSelect label="Area" every="Every area" value={filters.areaId} options={view?.options.areas} onChange={areaId => update({ areaId })} />
        {view && (view.hiddenCount > 0 || filters.includeHidden) && <label className="w-check small">
          <input type="checkbox" checked={filters.includeHidden} onChange={event => update({ includeHidden: event.target.checked })} />
          Show hidden ({view.hiddenCount})</label>}
        {filtersOn && <Button onClick={() => setFilters({ ...noFilters, group: filters.group, includeHidden: filters.includeHidden })}>Clear filters</Button>}
      </div>
      {status && <p className="muted small" role="status">{status}</p>}

      {!view ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading your timeline…</p>
        : <>
          {query.error && <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>}
          {view.days.length === 0
            ? <Card className="empty-state">
              <p className="muted">{emptyMessage(filtersOn || filters.group !== null, view.hiddenCount)}</p>
              <Button onClick={() => setModal({ kind: 'add' })}>Add an entry</Button>
            </Card>
            : <div className="timeline-days" aria-busy={query.isFetching}>
              {view.days.map(day => <section key={day.date} className="timeline-day" aria-labelledby={`day-${day.date}`}>
                <h2 id={`day-${day.date}`} className="timeline-day-heading">{dayHeading(day.date, today)}</h2>
                <ol className="timeline-list">
                  {day.items.map(item => <TimelineRow key={item.id} item={item} onEdit={() => setModal({ kind: 'edit', item })}
                    onDelete={() => setModal({ kind: 'delete', item })} onStatus={setStatus} />)}
                </ol>
              </section>)}
              {view.truncated && <p className="muted small">Showing the newest {view.days.reduce((sum, day) => sum + day.items.length, 0)} of {view.total}. Narrow the range or filters to see the rest.</p>}
            </div>}
        </>}
    </div>

    <aside className="inspector timeline-side" aria-label="Activity overview">
      <Card className="timeline-side-card">
        <h2>Activity <span className="muted small">Last 6 months</span></h2>
        <Heatmap today={today} timeZone={timeZone} onPick={pickDay} />
      </Card>
      <Card className="timeline-side-card">
        <h2>{label}</h2>
        {!view ? <p className="muted small">{query.error ? 'Summary unavailable.' : 'Loading summary…'}</p>
          : view.counts.length === 0 ? <p className="muted small">Nothing recorded in this period.</p>
            : <ul className="timeline-summary">{summaryLines(view.counts).map(line => <li key={line}>{line}</li>)}</ul>}
        <p className="muted small">Activity is recorded only for kinds you allow in <a href={href('settings')}>Settings</a>. Private items show no text.</p>
      </Card>
    </aside>

    {modal?.kind === 'add' && <EntryDialog defaultDate={range.to < today ? range.to : today} areas={view?.options.areas ?? []}
      onClose={() => setModal(null)} onSaved={message => { setModal(null); setStatus(message) }} />}
    {modal?.kind === 'edit' && modal.item.entry && <EntryDialog entry={modal.item.entry} defaultDate={today}
      areas={view?.options.areas ?? []} onClose={() => setModal(null)} onSaved={message => { setModal(null); setStatus(message) }} />}
    {modal?.kind === 'delete' && <DeleteDialog item={modal.item} onClose={() => setModal(null)}
      onDone={message => { setModal(null); setStatus(message) }} />}
    {modal?.kind === 'export' && <ExportDialog range={range} label={label} timeZone={timeZone}
      groups={filters.group ? [filters.group] : []} onClose={() => setModal(null)} />}
  </div>
}

export function emptyMessage(filtered: boolean, hidden: number): string {
  if (filtered) return 'Nothing matches these filters in this period.'
  if (hidden > 0) return `Nothing to show in this period. ${hidden} hidden ${hidden === 1 ? 'entry is' : 'entries are'} not shown.`
  return 'Nothing recorded in this period yet. Completed tasks, learning sessions and other moments you allow appear here; you can also add an entry yourself.'
}

function RefSelect({ label, every, value, options, onChange }: {
  label: string; every: string; value: string; options: Ref[] | undefined; onChange: (value: string) => void
}) {
  if (!options || (options.length === 0 && value === '')) return null
  return <select aria-label={label} value={value} onChange={event => onChange(event.target.value)}>
    <option value="">{every}</option>
    {value !== '' && !options.some(option => option.id === value) && <option value={value}>Unavailable {label.toLowerCase()}</option>}
    {options.map(option => <option key={option.id} value={option.id}>{option.name}</option>)}
  </select>
}

export function TimelineRow({ item, onEdit, onDelete, onStatus }: {
  item: TimelineItem; onEdit: () => void; onDelete: () => void; onStatus: (message: string) => void
}) {
  const hide = useSetEventHidden()
  const link = itemHref(item)
  const note = stateNote(item)
  const context = [item.project?.name, item.topic?.name, item.area?.name].filter(Boolean).join(' · ')
  const hidden = item.hiddenAt !== null
  return <li className={`timeline-item group-${item.group}${hidden ? ' hidden' : ''}`}>
    <span className="timeline-time">{item.localTime ? formatWallTime(item.localTime) : ''}</span>
    <span className="timeline-dot" aria-hidden="true">{groupGlyphs[item.group]}</span>
    <div className="timeline-body">
      <p className="timeline-label">{item.label}{item.private && <span className="timeline-badge">Private</span>}
        {hidden && <span className="timeline-badge">Hidden</span>}</p>
      <p className="timeline-title">{link ? <a href={link}>{item.title}</a> : <span>{item.title}</span>}
        {note && <span className="muted small"> · {note}</span>}</p>
      {context && <p className="muted small">{context}</p>}
      {item.entry?.note && <p className="timeline-note small">{item.entry.note}</p>}
      {hide.error && <p className="danger-text small" role="alert">{timelineMessage(hide.error) ?? 'That change couldn’t be saved. Try again.'}</p>}
    </div>
    <Menu label={`Actions for ${item.title}`}>{close => <>
      {item.source === 'manual'
        ? item.entry && <button type="button" onClick={() => { close(); onEdit() }}>Edit…</button>
        : <button type="button" disabled={hide.isPending} onClick={() => {
          close()
          hide.mutate({ id: item.id, hidden: !hidden }, { onSuccess: () => onStatus(hidden ? 'Shown in your timeline again.' : 'Hidden from your timeline. Use Show hidden to bring it back.') })
        }}>{hidden ? 'Unhide' : 'Hide'}</button>}
      {(item.source === 'event' || item.entry) && <button type="button" className="danger-text" onClick={() => { close(); onDelete() }}>Delete…</button>}
    </>}</Menu>
  </li>
}

function DeleteDialog({ item, onClose, onDone }: { item: TimelineItem; onClose: () => void; onDone: (message: string) => void }) {
  const deleteEvent = useDeleteEvent()
  const deleteEntry = useDeleteEntry()
  const mutation = item.source === 'manual' ? deleteEntry : deleteEvent
  const message = timelineMessage(mutation.error)
  function confirm() {
    if (mutation.isPending) return
    if (item.source === 'manual' && item.entry) {
      deleteEntry.mutate({ id: item.id, expectedRevision: item.entry.revision, confirmed: true }, { onSuccess: () => onDone('Entry deleted.') })
    } else {
      deleteEvent.mutate({ id: item.id, confirmed: true }, { onSuccess: () => onDone('Removed from your timeline.') })
    }
  }
  return <ConfirmDialog title={item.source === 'manual' ? 'Delete this entry?' : 'Delete this event from your history?'} danger
    confirm={mutation.isPending ? 'Deleting…' : 'Delete'} cancel="Keep it" onClose={onClose} onConfirm={confirm}
    message={<>
      <p><strong>{item.label}</strong>: {item.title}</p>
      <p>{item.source === 'manual'
        ? 'The entry and its note are removed permanently.'
        : 'Only the history entry is removed; the item itself is not changed. To keep it but stop seeing it, hide it instead.'}</p>
      {mutation.error && (message ? <p className="notice" role="alert">{message}</p> : <ErrorNotice error={mutation.error} />)}
    </>} />
}

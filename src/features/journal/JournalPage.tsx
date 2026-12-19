// Owner: Agent O (M5). Journal workspace (PROJECT_BRIEF §16, journal mock):
// Entries / Calendar / Templates tabs and "+ Entry"; a month list (or the
// month calendar) with private in-page search on the left; the quiet writing
// area on the right. Routes: `#journal/<entryId>` and `#journal/day/<date>`.
import { useState, type ReactNode } from 'react'
import { navigate, useLocation } from '../../app/routes'
import { Button, Card } from '../../components/ui'
import { useToday } from '../tasks/query'
import type { EntrySummary, JournalMonth, Template } from './contracts'
import { JournalEditor } from './JournalEditor'
import {
  dayHref, dayLabel, dayParam, entryTypeLabels, journalMessage, monthGrid, monthLabel, monthOf, moodLabels, parseJournalParam,
  promptFor, relativeDay, shiftMonth,
} from './logic'
import { useJournalEntry, useJournalMonth, useJournalSearch, useJournalTemplates } from './query'
import { TemplatesPanel } from './Templates'
import './journal.css'

type Tab = 'entries' | 'calendar' | 'templates'
const tabs: { id: Tab; label: string }[] = [
  { id: 'entries', label: 'Entries' }, { id: 'calendar', label: 'Calendar' }, { id: 'templates', label: 'Templates' },
]
const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']

export default function JournalPage() {
  const { param } = useLocation()
  const today = useToday()
  const route = parseJournalParam(param)
  const [tab, setTab] = useState<Tab>('entries')
  const [search, setSearch] = useState('')
  const [showArchived, setShowArchived] = useState(false)
  // Month navigation and an unsaved new entry belong to the route they started on.
  const [nav, setNav] = useState<{ param: string | null; month: string }>()
  const [composing, setComposing] = useState<{ param: string | null; date: string; template: Template | null; key: string }>()
  const entry = useJournalEntry(route.kind === 'entry' ? route.id : null)
  const templates = useJournalTemplates()

  const selectedDate = route.kind === 'day' ? route.date : route.kind === 'entry' && entry.data ? entry.data.localDate : today
  const month = nav?.param === param ? nav.month : monthOf(selectedDate)
  const monthQuery = useJournalMonth(month, showArchived)
  const searching = search.trim().length > 0
  const hits = useJournalSearch(search, showArchived)
  const compose = composing?.param === param ? composing : undefined

  const startEntry = (date: string, template: Template | null = null) => {
    const next = dayParam(date)
    setComposing({ param: next, date, template, key: crypto.randomUUID() })
    setTab('entries')
    navigate('journal', next)
  }
  const goMonth = (delta: number) => setNav({ param, month: shiftMonth(month, delta) })
  // The open day's own month, even while the sidebar browses another one.
  const dayMonth = useJournalMonth(route.kind === 'day' ? monthOf(route.date) : month, showArchived)
  const dayEntries = route.kind === 'day' && dayMonth.data && monthOf(route.date) === dayMonth.data.month
    ? dayMonth.data.entries.filter(item => item.localDate === route.date) : null

  return <div className="journal-page">
    <header className="page-header journal-header">
      <h1 tabIndex={-1}><span className="journal-title-glyph" aria-hidden="true">✍</span> Journal</h1>
      <nav className="journal-tabs" aria-label="Journal views">
        {tabs.map(item => <Button key={item.id} aria-pressed={tab === item.id} onClick={() => setTab(item.id)}>{item.label}</Button>)}
      </nav>
      <Button className="primary" onClick={() => startEntry(route.kind === 'day' ? route.date : today)}>+ Entry</Button>
    </header>

    {tab === 'templates'
      ? <TemplatesPanel onWrite={template => startEntry(today, template)} />
      : <div className="journal-layout">
        <aside className="journal-sidebar" aria-label={tab === 'calendar' ? 'Journal calendar' : 'Journal entries'}>
          <div className="journal-month-nav">
            <Button aria-label="Previous month" onClick={() => goMonth(-1)}>‹</Button>
            <strong className="journal-month-label">{monthLabel(month)}</strong>
            <Button aria-label="Next month" onClick={() => goMonth(1)}>›</Button>
            {month !== monthOf(today) && <Button onClick={() => setNav({ param, month: monthOf(today) })}>Today</Button>}
          </div>
          <div className="journal-search" role="search">
            <label className="journal-hidden-label" htmlFor="journal-search">Search your journal</label>
            <input id="journal-search" type="search" placeholder="Search your journal…" value={search}
              onChange={event => setSearch(event.target.value)} />
            <label className="journal-check small">
              <input type="checkbox" checked={showArchived} onChange={event => setShowArchived(event.target.checked)} /> Include archived
            </label>
          </div>
          {searching
            ? <SearchResults query={hits} />
            : !monthQuery.data
              ? monthQuery.error
                ? <div className="notice"><p role="alert">{journalMessage(monthQuery.error)}</p>
                  <Button onClick={() => void monthQuery.refetch()}>Retry</Button></div>
                : <p role="status" className="muted">Loading entries…</p>
              : tab === 'calendar'
                ? <MonthCalendar data={monthQuery.data} today={today} selected={route.kind === 'day' ? route.date : null} />
                : <EntryList entries={monthQuery.data.entries} today={today} selectedId={route.kind === 'entry' ? route.id : null}
                  empty={<><p className="muted">No entries in {monthLabel(month)}.</p>
                    <Button onClick={() => startEntry(month === monthOf(today) ? today : `${month}-01`)}>Write one</Button></>} />}
        </aside>

        <section className="journal-pane" aria-label="Entry">
          {route.kind === 'invalid'
            ? <p className="notice" role="alert">That Journal link isn’t valid.</p>
            : compose
              ? <JournalEditor key={compose.key} entry={null} date={compose.date} start={compose.template}
                templates={templates.data ?? []} onClose={() => { setComposing(undefined); navigate('journal') }} />
              : route.kind === 'entry'
                ? entry.data
                  ? <JournalEditor key={entry.data.id} entry={entry.data} date={entry.data.localDate}
                    templates={templates.data ?? []} onClose={() => navigate('journal')} />
                  : entry.error
                    ? <div className="notice"><p role="alert">{journalMessage(entry.error)}</p>
                      {entry.error.code !== 'not_found' && <Button onClick={() => void entry.refetch()}>Retry</Button>}</div>
                    : <p role="status" className="muted">Loading entry…</p>
                : route.kind === 'day'
                  ? dayEntries === null
                    ? dayMonth.error
                      ? <div className="notice"><p role="alert">{journalMessage(dayMonth.error)}</p>
                        <Button onClick={() => void dayMonth.refetch()}>Retry</Button></div>
                      : <p role="status" className="muted">Loading {dayLabel(route.date)}…</p>
                    : dayEntries.length === 0
                      ? <JournalEditor key={`new:${route.date}`} entry={null} date={route.date} templates={templates.data ?? []}
                        onClose={() => navigate('journal')} />
                      : <DayCard date={route.date} today={today} entries={dayEntries} onWrite={() => startEntry(route.date)} />
                  : <Card className="journal-welcome">
                    <p className="muted small">{relativeDay(today, today)} · {dayLabel(today)}</p>
                    <p className="journal-prompt">{promptFor(today)}</p>
                    <Button className="primary" onClick={() => startEntry(today)}>Write today’s entry</Button>
                    <p className="muted small">Entries are private by default and never appear in summaries or recommendations.</p>
                  </Card>}
        </section>
      </div>}
  </div>
}

function entryLabel(entry: EntrySummary): string {
  return entry.title ?? (entry.excerpt || 'Untitled entry')
}

export function EntryList({ entries, today, selectedId, empty }: {
  entries: EntrySummary[]; today: string; selectedId: string | null; empty: ReactNode
}) {
  if (entries.length === 0) return <div className="journal-list-empty">{empty}</div>
  return <ul className="journal-list" aria-label="Entries">
    {entries.map(entry => <li key={entry.id}>
      <a className="journal-list-item" href={`#journal/${entry.id}`} aria-current={entry.id === selectedId ? 'true' : undefined}>
        <span className="journal-list-day">{relativeDay(entry.localDate, today)}{entry.localDate === today ? ` · ${dayLabel(entry.localDate)}` : ''}</span>
        <span className="journal-list-title">{entryLabel(entry)}</span>
        <span className="muted small">
          {entryTypeLabels[entry.entryType]}
          {entry.mood !== null ? ` · ${moodLabels[entry.mood]}` : ''}
          {entry.attachmentCount > 0 ? ` · ${entry.attachmentCount} attached` : ''}
          {entry.archivedAt !== null ? ' · Archived' : ''}
        </span>
      </a>
    </li>)}
  </ul>
}

function SearchResults({ query }: { query: ReturnType<typeof useJournalSearch> }) {
  if (query.error) return <div className="notice"><p role="alert">{journalMessage(query.error)}</p>
    <Button onClick={() => void query.refetch()}>Retry</Button></div>
  if (!query.data) return <p role="status" className="muted">Searching…</p>
  if (query.data.length === 0) return <p className="muted">No entries match. Search looks at titles, text and tags.</p>
  return <ul className="journal-list" aria-label="Search results">
    {query.data.map(hit => <li key={hit.entry.id}>
      <a className="journal-list-item" href={`#journal/${hit.entry.id}`}>
        <span className="journal-list-day">{dayLabel(hit.entry.localDate)}</span>
        <span className="journal-list-title">{entryLabel(hit.entry)}</span>
        <span className="muted small">{hit.snippet}</span>
      </a>
    </li>)}
  </ul>
}

export function MonthCalendar({ data, today, selected }: { data: JournalMonth; today: string; selected: string | null }) {
  const counts = new Map(data.days.map(day => [day.date, day.count]))
  return <table className="journal-calendar" aria-label={`${monthLabel(data.month)} entries`}>
    <thead><tr>{weekdays.map(day => <th key={day} scope="col">{day}</th>)}</tr></thead>
    <tbody>{monthGrid(data.month).map((week, index) => <tr key={index}>
      {week.map((date, at) => <td key={date ?? `blank-${at}`}>
        {date && <a href={dayHref(date)} className="journal-calendar-day"
          aria-current={date === selected ? 'date' : undefined} data-today={date === today ? 'true' : undefined}
          aria-label={`${dayLabel(date)}: ${counts.get(date) ?? 0} ${counts.get(date) === 1 ? 'entry' : 'entries'}`}>
          <span>{Number(date.slice(8))}</span>
          {counts.has(date) && <span className="journal-calendar-dot" aria-hidden="true">{counts.get(date)! > 1 ? counts.get(date) : '•'}</span>}
        </a>}
      </td>)}
    </tr>)}</tbody>
  </table>
}

function DayCard({ date, today, entries, onWrite }: { date: string; today: string; entries: EntrySummary[]; onWrite: () => void }) {
  return <Card className="journal-day-card">
    <h2>{relativeDay(date, today)}{date === today ? ` · ${dayLabel(date)}` : ''}</h2>
    <EntryList entries={entries} today={today} selectedId={null} empty={null} />
    <Button className="primary" onClick={onWrite}>+ Another entry</Button>
  </Card>
}

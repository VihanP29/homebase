// Owner: Agent E (M2). Home widgets over the shared calendar and schedule
// queries: they never copy events or blocks, so a change anywhere shows here.
import { useEffect, useMemo, useState } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { addDays, formatInstant } from '../../lib/time'
import { useTimeBlocks } from '../schedule/query'
import { useTasks, useToday } from '../tasks/query'
import { NumberField, TitleField } from '../../widgets/common'
import { intIn, record, validTitle, type WidgetDefinition, type WidgetSettingsProps, type WidgetViewProps } from '../../widgets/registry'
import { formatDayHeading, itinerary, nowIndex, upcomingByDay } from './grid'
import { useOccurrences } from './query'
import '../tasks/tasks.css'
import './calendar.css'

export type ItineraryConfig = { title: string }
export type UpcomingEventsConfig = { title: string; days: number; limit: number }

export function decodeItineraryWidget(version: number, input: unknown): ItineraryConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 1 || !validTitle(data.title)) return
  return { title: data.title }
}

export function decodeUpcomingEventsWidget(version: number, input: unknown): UpcomingEventsConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 3 || !validTitle(data.title)
      || !intIn(data.days, 1, 30) || !intIn(data.limit, 1, 50)) return
  return { title: data.title, days: data.days, limit: data.limit }
}

function useNow() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), 60_000); return () => clearInterval(timer) }, [])
  return now
}

/** Today: all-day events, then timed events and time blocks in order, with a now marker. */
export function ItineraryWidget(_props: WidgetViewProps<ItineraryConfig>) {
  const today = useToday()
  const now = useNow()
  const occurrences = useOccurrences(today, addDays(today, 1))
  const blocks = useTimeBlocks(today, addDays(today, 1))
  const tasks = useTasks()
  const colors = useMemo(() => new Map((tasks.data?.areas ?? []).map(area => [area.id, area.color ?? undefined])), [tasks.data])
  const error = occurrences.error ?? blocks.error
  if (!occurrences.data || !blocks.data) return error
    ? <ErrorNotice error={error}><Button onClick={() => { void occurrences.refetch(); void blocks.refetch() }}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading today…</p>
  const allDay = occurrences.data.occurrences.filter(item => item.allDay)
  const items = itinerary(occurrences.data.occurrences, blocks.data, today)
  const marker = nowIndex(items, now)
  const links = <div className="w-links-row small">
    <a href={href('planner', today)}>Plan today</a>
    <a href={href('calendar', today)}>Open calendar</a>
  </div>
  if (allDay.length === 0 && items.length === 0) return <>
    <p className="muted">Nothing scheduled today. Add events in the Calendar or plan time in the Planner.</p>
    {links}
  </>
  return <>
    {allDay.length > 0 && <ul className="w-itinerary" aria-label="All day">
      {allDay.map(item => <li key={`${item.eventId}/${item.occurrenceDate}`} data-color={item.areaId ? colors.get(item.areaId) : undefined}>
        <time>All day</time><a className="w-itinerary-title" href={href('calendar', item.eventId)}>{item.title}</a>
      </li>)}
    </ul>}
    <ul className="w-itinerary" aria-label="Today in time order">
      {items.map((item, index) => {
        const nowRow = index === marker ? <li key="now" className="w-now" aria-label="Now">Now</li> : null
        const past = item.endMs <= now
        const row = item.kind === 'event'
          ? <li key={item.key} className={past ? 'past' : ''} data-color={item.occurrence.areaId ? colors.get(item.occurrence.areaId) : undefined}>
            <time>{formatInstant(item.startMs)}</time>
            <a className="w-itinerary-title" href={href('calendar', item.occurrence.eventId)}>{item.occurrence.title}</a>
            {item.occurrence.location && <span className="muted small">{item.occurrence.location}</span>}
          </li>
          : <li key={item.key} className={`block${past ? ' past' : ''}`} data-color={item.block.areaId ? colors.get(item.block.areaId) : undefined}>
            <time>{formatInstant(item.startMs)}</time>
            <a className="w-itinerary-title" href={href('planner', item.block.localDate)}>{item.block.title}</a>
            <span className="muted small">{item.block.durationMinutes} min</span>
          </li>
        return [nowRow, row]
      })}
      {marker === items.length && <li key="now" className="w-now" aria-label="Now">Now</li>}
    </ul>
    {links}
  </>
}

/** Events over the next N days, grouped by day. */
export function UpcomingEventsWidget({ config }: WidgetViewProps<UpcomingEventsConfig>) {
  const today = useToday()
  const occurrences = useOccurrences(today, addDays(today, config.days))
  if (!occurrences.data) return occurrences.error
    ? <ErrorNotice error={occurrences.error}><Button onClick={() => void occurrences.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading events…</p>
  const groups = upcomingByDay(occurrences.data.occurrences, today, config.days)
  let remaining = config.limit
  const shown = groups.map(group => {
    const items = group.items.slice(0, Math.max(0, remaining))
    remaining -= items.length
    return { ...group, items }
  }).filter(group => group.items.length > 0)
  const total = groups.reduce((sum, group) => sum + group.items.length, 0)
  const hidden = total - (config.limit - Math.max(0, remaining))
  if (shown.length === 0) return <>
    <p className="muted">No events in the next {config.days} days.</p>
    <a className="small" href={href('calendar', today)}>Open calendar</a>
  </>
  return <>
    {shown.map(group => <section key={group.date} aria-label={formatDayHeading(group.date)}>
      <h3 className="section-label">{group.date === today ? 'Today' : formatDayHeading(group.date)}</h3>
      <ul className="w-itinerary">
        {group.items.map(item => <li key={`${item.eventId}/${item.occurrenceDate}`}>
          <time>{item.allDay ? 'All day' : formatInstant(item.startMs!)}</time>
          <a className="w-itinerary-title" href={href('calendar', item.eventId)}>{item.title}</a>
        </li>)}
      </ul>
    </section>)}
    {hidden > 0 && <a className="muted small" href={href('calendar', today)}>{hidden} more in Calendar</a>}
  </>
}

export function UpcomingEventsSettings({ config, onChange }: WidgetSettingsProps<UpcomingEventsConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Days ahead" value={config.days} min={1} max={30} onChange={days => onChange({ ...config, days })} />
    <NumberField label="Events shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
  </>
}

export const itineraryWidget: WidgetDefinition<ItineraryConfig> = {
  id: 'itinerary', title: 'Itinerary', description: 'Today’s events and time blocks in order',
  category: 'productivity', glyph: '◷', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 12, minRows: 4, defaultRows: 8, maxRows: 20 },
  decode: decodeItineraryWidget, defaultConfig: () => ({ title: 'Today' }), View: ItineraryWidget,
}

export const upcomingEventsWidget: WidgetDefinition<UpcomingEventsConfig> = {
  id: 'upcoming-events', title: 'Upcoming events', description: 'Calendar events in the next days',
  category: 'productivity', glyph: '▦', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 12, minRows: 4, defaultRows: 7, maxRows: 20 },
  decode: decodeUpcomingEventsWidget, defaultConfig: () => ({ title: 'Upcoming events', days: 7, limit: 8 }),
  View: UpcomingEventsWidget, Settings: UpcomingEventsSettings,
}

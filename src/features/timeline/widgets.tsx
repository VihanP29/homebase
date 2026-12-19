// Home widget `recent-activity` (owner: Agent P, M5): the newest timeline
// items from the same native query as the workspace. Always redacted: private
// items and private manual entries show only their generic title.
import { useMemo, useState } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { addDays, formatDay, formatWallTime, systemZone, today as todayOf } from '../../lib/time'
import { NumberField, TitleField } from '../../widgets/common'
import { intIn, record, validTitle, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import type { TimelineItem, TimelineQuery } from './contracts'
import { groupGlyphs, itemHref } from './logic'
import { useTimeline, useTimelineSettings } from './query'
import './timeline.css'

export type RecentActivityConfig = { title: string; limit: number; days: number }

export function decodeRecentActivity(version: number, input: unknown): RecentActivityConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 3 || !validTitle(data.title)
      || !intIn(data.limit, 1, 20) || !intIn(data.days, 1, 31)) return
  return { title: data.title, limit: data.limit, days: data.days }
}

/** The widget query: no `redact` override, so the native default (redacted) applies. */
export function recentQuery(today: string, days: number, timeZone: string): TimelineQuery {
  return { from: addDays(today, -(days - 1)), to: today, timeZone }
}

export const recentItems = (days: { items: TimelineItem[] }[], limit: number) =>
  days.flatMap(day => day.items).slice(0, limit)

export function RecentActivityWidget({ config }: { config: RecentActivityConfig }) {
  const [today] = useState(() => todayOf())
  const [timeZone] = useState(systemZone)
  const query = useTimeline(useMemo(() => recentQuery(today, config.days, timeZone), [today, config.days, timeZone]))
  const settings = useTimelineSettings()
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted small">Loading recent activity…</p>
  const items = recentItems(query.data.days, config.limit)
  if (items.length === 0) return <div className="w-timeline">
    <p className="muted small">{settings.data && !settings.data.recordActivity
      ? 'Activity recording is off. Turn it on in Settings to see completed tasks, sessions and more here.'
      : `Nothing recorded in the last ${config.days === 1 ? 'day' : `${config.days} days`}.`}</p>
    <a className="small" href={href(settings.data && !settings.data.recordActivity ? 'settings' : 'timeline')}>
      {settings.data && !settings.data.recordActivity ? 'Open Settings' : 'Open Timeline'}</a>
  </div>
  return <div className="w-timeline">
    <ul>{items.map(item => {
      const link = itemHref(item)
      return <li key={item.id}>
        <span className="w-timeline-glyph" aria-hidden="true">{groupGlyphs[item.group]}</span>
        <span>
          {link ? <a href={link}>{item.title}</a> : <span className="w-timeline-title">{item.title}</span>}
          <span className="muted small">{item.label} · {item.localDate === today ? 'Today' : formatDay(item.localDate)}
            {item.localTime ? `, ${formatWallTime(item.localTime)}` : ''}</span>
        </span>
      </li>
    })}</ul>
    <a className="small" href={href('timeline')}>Open Timeline</a>
  </div>
}

function RecentActivitySettings({ config, onChange }: WidgetSettingsProps<RecentActivityConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Items shown" value={config.limit} min={1} max={20} onChange={limit => onChange({ ...config, limit })} />
    <NumberField label="Days back" value={config.days} min={1} max={31} onChange={days => onChange({ ...config, days })} />
  </>
}

export const recentActivityWidget: WidgetDefinition<RecentActivityConfig> = {
  id: 'recent-activity', title: 'Recent activity', description: 'The newest moments from your timeline',
  category: 'personal', glyph: '⋮', workspace: 'timeline', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeRecentActivity, defaultConfig: () => ({ title: 'Recent activity', limit: 6, days: 7 }),
  View: RecentActivityWidget, Settings: RecentActivitySettings,
}

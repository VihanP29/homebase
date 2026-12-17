// Owner: Agent G. Personal reminders widget: missed and due first, then
// upcoming, with quick add. Reads the same `reminders` query as every surface.
import { useState } from 'react'
import { Button, ErrorNotice } from '../components/ui'
import { Dialog } from '../features/home/Dialog'
import { RemindersPanel, RemindMe, ReminderRow } from '../features/reminders/ReminderControls'
import { groupReminders } from '../features/reminders/logic'
import { useReminders } from '../features/reminders/query'
import { decodeLimitWidget, type LimitConfig, type WidgetDefinition } from './registry'
import { LimitSettings } from './TodayFocusWidget'
import '../features/reminders/reminders.css'

export function RemindersWidget({ config }: { config: LimitConfig }) {
  const query = useReminders()
  const [expanded, setExpanded] = useState(false)
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p className="muted" role="status">Loading reminders…</p>
  const groups = groupReminders(query.data)
  const attention = [...groups.missed, ...groups.delivered]
  const upcoming = [...groups.snoozed, ...groups.upcoming].sort((a, b) => (a.dueAt ?? a.fireAt) - (b.dueAt ?? b.fireAt))
  const shown = [...attention, ...upcoming].slice(0, config.limit)
  const hidden = attention.length + upcoming.length - shown.length
  return <div className="reminders-widget">
    <RemindMe />
    {shown.length === 0 ? <p className="muted small">Nothing coming up. Reminders fire while Homebase is running.</p>
      : <ul className="reminder-list" aria-label="Reminders">{shown.map(item => <ReminderRow key={item.id} reminder={item} compact />)}</ul>}
    <div className="form-actions">
      {groups.missed.length > 0 && <span className="warning-text small">{groups.missed.length} missed</span>}
      <Button className="ghost" onClick={() => setExpanded(true)}>{hidden > 0 ? `All reminders (${hidden} more)` : 'All reminders'}</Button>
    </div>
    {expanded && <Dialog title="Reminders" onClose={() => setExpanded(false)}
      actions={<Button onClick={() => setExpanded(false)}>Close</Button>}><RemindersPanel /></Dialog>}
  </div>
}

export const remindersWidget: WidgetDefinition<LimitConfig> = {
  id: 'reminders', title: 'Reminders', description: 'Upcoming and missed personal reminders, with quick add',
  category: 'personal', glyph: '⏰', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 5, defaultRows: 8, maxRows: 20 },
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Reminders', limit: 5 }),
  View: RemindersWidget, Settings: LimitSettings,
}

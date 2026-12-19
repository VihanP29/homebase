// Home widget `journal` (owner: Agent O, M5): today's prompt and Write. It
// reads only the textless status (counts and dates) and never shows entry
// titles, text or tags, so private journal content stays out of Home.
import { Button } from '../../components/ui'
import { CheckField, TitleField } from '../../widgets/common'
import { record, validTitle, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { useToday } from '../tasks/query'
import { dayHref, dayLabel, journalMessage, promptFor } from './logic'
import { useJournalStatus } from './query'
import './journal.css'

export type JournalWidgetConfig = { title: string; showPrompt: boolean }

export function decodeJournalWidget(version: number, input: unknown): JournalWidgetConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 2 || !validTitle(data.title)
      || typeof data.showPrompt !== 'boolean') return
  return { title: data.title, showPrompt: data.showPrompt }
}

export function JournalWidget({ config }: { config: JournalWidgetConfig }) {
  const today = useToday()
  const status = useJournalStatus(today)
  const write = dayHref(today)
  return <div className="w-journal">
    <p className="muted small">{dayLabel(today)}</p>
    {config.showPrompt && <p className="w-journal-prompt">{promptFor(today)}</p>}
    {status.data
      ? <p className="muted small" role="status">{status.data.todayCount === 0
        ? 'Nothing written today yet.'
        : `${status.data.todayCount} ${status.data.todayCount === 1 ? 'entry' : 'entries'} today.`}</p>
      : status.error
        ? <div className="notice"><p role="alert" className="small">{journalMessage(status.error)}</p>
          <Button onClick={() => void status.refetch()}>Retry</Button></div>
        : <p role="status" className="muted small">Loading…</p>}
    <a className="button primary" href={write}>Write</a>
  </div>
}

function JournalWidgetSettings({ config, onChange }: WidgetSettingsProps<JournalWidgetConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <CheckField label="Show today’s prompt" checked={config.showPrompt} onChange={showPrompt => onChange({ ...config, showPrompt })} />
  </>
}

export const journalWidget: WidgetDefinition<JournalWidgetConfig> = {
  id: 'journal', title: 'Journal', description: 'Today’s prompt and a quick way to write (never shows entries)',
  category: 'personal', glyph: '✍', workspace: 'journal', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 5, maxRows: 10 },
  decode: decodeJournalWidget, defaultConfig: () => ({ title: 'Journal', showPrompt: true }),
  View: JournalWidget, Settings: JournalWidgetSettings,
}

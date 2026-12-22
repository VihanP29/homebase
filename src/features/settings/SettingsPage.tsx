import { useState, type FormEvent } from 'react'
import { FinanceSettings } from '../finance/FinanceSettings'
import WeatherSettings from '../weather/WeatherSettings'
import TimelineSettings from '../timeline/TimelineSettings'
import RecommendationSettings from '../freetime/RecommendationSettings'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { themes, type CommandError, type Settings } from '../../lib/contracts'
import { resolveSettingsDraft } from './draft'
import { useSaveSettings, useSettings } from './query'
import ShortcutSettings from '../capture/ShortcutSettings'
import DataSettings from './DataSettings'
import DesktopSettings from './DesktopSettings'
import PortableExport from './PortableExport'
import { ExternalCalendarSettings } from '../calendar/ExternalCalendarSettings'
import { TagAssistantSettings } from '../inbox/TagAssistant'
import NotificationSettings from '../reminders/NotificationSettings'

import { themeNames } from './appearance'

function SettingsForm({ saved, refresh, checking, refreshError }: {
  saved: Settings
  refresh: () => void
  checking: boolean
  refreshError: CommandError | null
}) {
  const mutation = useSaveSettings()
  const [draft, setDraft] = useState<Settings>()
  const [status, setStatus] = useState('')
  const { displayed, changed, conflict, reconciled } = resolveSettingsDraft(saved, draft)
  const error = conflict ? { code: 'conflict' as const, retryable: false }
    : reconciled ? null : mutation.error

  function edit(update: Partial<Pick<Settings, 'theme' | 'recordActivity'>>) {
    mutation.reset()
    setStatus('')
    setDraft({ ...displayed, ...update })
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    if (!changed || conflict || mutation.isPending || checking) return
    mutation.mutate({
      theme: displayed.theme,
      recordActivity: displayed.recordActivity,
      expectedRevision: displayed.revision,
    }, {
      onSuccess: () => { setDraft(undefined); setStatus('Settings saved.') },
    })
  }

  function resetDraft() {
    mutation.reset()
    setDraft(undefined)
    setStatus('')
  }

  return <form onSubmit={submit} className="settings-form">
    <Card>
      <fieldset disabled={mutation.isPending}>
        <legend>Appearance</legend>
        <p className="muted">Choose how Homebase looks. System follows your Mac.</p>
        <div className="choices">
          {themes.map(theme => <label key={theme} className="choice">
            <input type="radio" name="theme" value={theme} checked={displayed.theme === theme}
              onChange={() => edit({ theme })} />
            <span>
              <span className={`theme-preview preview-${theme}`} aria-hidden="true"><i /><i /></span>
              {themeNames[theme]}
            </span>
          </label>)}
        </div>
      </fieldset>
    </Card>
    <Card>
      <fieldset disabled={mutation.isPending}>
        <legend>Activity history</legend>
        <label className="check-row">
          <span>Record activity</span>
          <input type="checkbox" checked={displayed.recordActivity}
            onChange={event => edit({ recordActivity: event.currentTarget.checked })} />
        </label>
        <p className="muted">Allow Homebase to record supported activity from this point forward.</p>
      </fieldset>
    </Card>
    {error && <ErrorNotice error={error}>
      {conflict ? <Button onClick={resetDraft}>Load saved settings</Button>
        : <Button onClick={refresh} disabled={checking}>{checking ? 'Checking…' : 'Check saved settings'}</Button>}
    </ErrorNotice>}
    {refreshError && <div className="notice" role="alert">
      <p>Couldn’t check the latest saved settings. Your edits are still here.</p>
      <Button onClick={refresh} disabled={checking}>{checking ? 'Checking…' : 'Retry check'}</Button>
    </div>}
    <div className="form-actions">
      <Button className="primary" type="submit" disabled={!changed || conflict || mutation.isPending || checking}>
        {mutation.isPending ? 'Saving…' : 'Save settings'}
      </Button>
      {draft && !conflict && !reconciled && <Button onClick={resetDraft} disabled={mutation.isPending}>Discard</Button>}
      <span className="muted" role="status">{reconciled ? 'These preferences are already saved.' : status}</span>
    </div>
  </form>
}

export default function SettingsPage() {
  const query = useSettings()
  return <div className="page-column">
    <header className="page-header"><h1 tabIndex={-1}>Settings</h1></header>
    {query.data ? <SettingsForm saved={query.data} refresh={() => { void query.refetch() }}
      checking={query.isFetching} refreshError={query.isRefetchError ? query.error : null} /> : query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted" role="status">Opening settings…</p>}
    <DesktopSettings settingsRevision={query.data?.revision} />
    <ShortcutSettings />
    <NotificationSettings />
    <FinanceSettings />
    <WeatherSettings />
    <ExternalCalendarSettings />
    <RecommendationSettings />
    <TagAssistantSettings />
    <TimelineSettings />
    <DataSettings />
    <PortableExport />
  </div>
}

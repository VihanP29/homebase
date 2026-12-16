import { Button, ErrorNotice } from '../components/ui'
import { themeNames } from '../features/settings/SettingsPage'
import { useSaveSettings, useSettings } from '../features/settings/query'
import { TitleField } from './common'
import type { SettingWidgetConfig, WidgetSettingsProps, WidgetViewProps } from './registry'

/** Toggles one preference through the shared settings query and mutation. */
export function PreferenceWidget({ config }: WidgetViewProps<SettingWidgetConfig>) {
  const query = useSettings()
  const mutation = useSaveSettings()
  const settings = query.data
  if (!settings) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading preference…</p>

  const theme = config.field === 'theme'
  const current = theme ? themeNames[settings.theme] : settings.recordActivity ? 'On' : 'Off'

  return <>
    <p className="muted" role="status">{theme ? 'Theme' : 'Activity recording'}: {current}</p>
    <Button disabled={mutation.isPending} onClick={() => mutation.mutate({
      theme: theme ? (settings.theme === 'dark' ? 'light' : 'dark') : settings.theme,
      recordActivity: theme ? settings.recordActivity : !settings.recordActivity,
      expectedRevision: settings.revision,
    })}>
      {mutation.isPending ? 'Saving…' : theme
        ? (settings.theme === 'dark' ? 'Use light theme' : 'Use dark theme')
        : (settings.recordActivity ? 'Turn off recording' : 'Turn on recording')}
    </Button>
    {mutation.error && <ErrorNotice error={mutation.error}><Button onClick={() => mutation.reset()}>Dismiss</Button></ErrorNotice>}
  </>
}

export function PreferenceSettings({ config, onChange }: WidgetSettingsProps<SettingWidgetConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <label className="w-field">Preference
      <select value={config.field} onChange={event => onChange({ ...config, field: event.target.value === 'recordActivity' ? 'recordActivity' : 'theme' })}>
        <option value="theme">Theme</option>
        <option value="recordActivity">Activity recording</option>
      </select>
    </label>
  </>
}

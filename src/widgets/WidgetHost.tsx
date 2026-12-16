import { Button, Card, ErrorBoundary, ErrorNotice } from '../components/ui'
import { themeNames } from '../features/settings/SettingsPage'
import { useSaveSettings, useSettings } from '../features/settings/query'
import { decodeSettingWidget, type SettingWidgetConfig, type WidgetDefinition, type WidgetInstance } from './registry'

function PreferenceWidget({ config }: { config: SettingWidgetConfig }) {
  const query = useSettings()
  const mutation = useSaveSettings()
  const settings = query.data
  if (!settings) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading preference…</p>

  const theme = config.field === 'theme'
  const current = theme ? themeNames[settings.theme] : settings.recordActivity ? 'On' : 'Off'

  return <>
    <p className="muted" role="status">{current}</p>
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

const definitions = new Map<string, WidgetDefinition>([
  ['preference', {
    id: 'preference',
    version: 1,
    size: { minColumns: 1, defaultColumns: 2, maxColumns: 4 },
    privacy: 'local',
    decode: decodeSettingWidget,
    View: PreferenceWidget,
  }],
])

export function WidgetHost({ instance, onRemove }: { instance: WidgetInstance; onRemove?: () => void }) {
  const definition = definitions.get(instance.type)
  const config = definition?.decode(instance.configVersion, instance.config)
  const title = config?.title ?? 'Widget unavailable'
  return <Card>
    <div className="widget-header">
      <h2>{title}</h2>
      {onRemove && <Button aria-label={`Remove ${title}`} onClick={onRemove}>Remove</Button>}
    </div>
    <ErrorBoundary label={title}>
      {config && definition ? <definition.View config={config} />
        : <p className="muted">This widget’s configuration is preserved. Try another widget.</p>}
    </ErrorBoundary>
  </Card>
}

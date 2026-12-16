import { Button, Card, ErrorBoundary, ErrorNotice } from '../components/ui'
import { themeNames } from '../features/settings/SettingsPage'
import { useSaveSettings, useSettings } from '../features/settings/query'
import type { ReactNode } from 'react'
import { decodeSettingWidget, decodeTaskWidget, type SettingWidgetConfig, type WidgetDefinition, type WidgetInstance } from './registry'
import { TaskWidget } from './TaskWidget'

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

type Loaded = { title: string; body: ReactNode }
type Registered = { load: (version: number, input: unknown) => Loaded | undefined }

function register<C extends { title: string }>(definition: WidgetDefinition<C>): [string, Registered] {
  return [definition.id, {
    load: (version, input) => {
      const config = definition.decode(version, input)
      return config && { title: config.title, body: <definition.View config={config} /> }
    },
  }]
}

const definitions = new Map<string, Registered>([
  register({
    id: 'preference', version: 1, size: { minColumns: 1, defaultColumns: 2, maxColumns: 4 }, privacy: 'local',
    decode: decodeSettingWidget, View: PreferenceWidget,
  }),
  register({
    id: 'tasks', version: 1, size: { minColumns: 2, defaultColumns: 3, maxColumns: 6 }, privacy: 'local',
    decode: decodeTaskWidget, View: TaskWidget,
  }),
])

export function WidgetHost({ instance, onRemove }: { instance: WidgetInstance; onRemove?: () => void }) {
  const loaded = definitions.get(instance.type)?.load(instance.configVersion, instance.config)
  const title = loaded?.title ?? 'Widget unavailable'
  return <Card>
    <div className="widget-header">
      <h2>{title}</h2>
      {onRemove && <Button aria-label={`Remove ${title}`} onClick={onRemove}>Remove</Button>}
    </div>
    <ErrorBoundary label={title}>
      {loaded ? loaded.body
        : <p className="muted">This widget’s configuration is preserved. Try another widget.</p>}
    </ErrorBoundary>
  </Card>
}

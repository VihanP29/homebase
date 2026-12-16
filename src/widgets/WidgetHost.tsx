import { Button, Card, ErrorBoundary } from '../components/ui'
import { loadWidget, type Loaded, type WidgetConfig } from './catalog'
import type { WidgetInstance } from './registry'
import './widgets.css'

export function UnavailableWidget() {
  return <p className="muted">This widget isn’t available in this version of Homebase. Its configuration is kept; you can move or remove it in Customize.</p>
}

/** Widget content with its own error boundary so one failure stays contained. */
export function WidgetBody({ loaded, onConfigChange }: { loaded: Loaded | undefined; onConfigChange?: (config: WidgetConfig) => void }) {
  if (!loaded) return <UnavailableWidget />
  return <ErrorBoundary label={loaded.config.title}>{loaded.type.render(loaded.config, onConfigChange)}</ErrorBoundary>
}

/** Standalone card used by the development gallery (no persistence). */
export function WidgetHost({ instance, onRemove }: { instance: WidgetInstance; onRemove?: () => void }) {
  const loaded = loadWidget(instance.type, instance.configVersion, instance.config)
  const title = loaded?.config.title ?? 'Widget unavailable'
  return <Card>
    <div className="widget-header">
      <h2>{title}</h2>
      {onRemove && <Button aria-label={`Remove ${title}`} onClick={onRemove}>Remove</Button>}
    </div>
    <WidgetBody loaded={loaded} />
  </Card>
}

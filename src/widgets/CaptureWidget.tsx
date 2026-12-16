// Owner: Agent B. Quick capture to Inbox from Home. Uses the same capture
// command and cache as the Inbox workspace. Registration is done by the lead.
import { CaptureForm } from '../features/capture/CaptureForm'
import { useCaptureEvents } from '../features/capture/query'
import type { WidgetDefinition } from './registry'

export type CaptureWidgetConfig = { title: string }

export function decodeCaptureWidget(version: number, input: unknown): CaptureWidgetConfig | undefined {
  if (version !== 1 || input === null || typeof input !== 'object' || Array.isArray(input)) return
  const data = input as Record<string, unknown>
  if (Object.keys(data).length !== 1 || typeof data.title !== 'string' || !data.title.trim() || data.title.length > 60) return
  return { title: data.title }
}

export function CaptureWidget({ config }: { config: CaptureWidgetConfig }) {
  useCaptureEvents()
  return <>
    <CaptureForm source="widget" compact label="Capture" />
    <a className="muted small" href="#inbox" aria-label={`Open Inbox from ${config.title}`}>Open Inbox</a>
  </>
}

export const captureWidget: WidgetDefinition<CaptureWidgetConfig> = {
  id: 'quick-capture', title: 'Quick capture', description: 'Save a thought, link or file to the Inbox',
  category: 'discovery', glyph: '⇣', workspace: 'inbox', version: 1, privacy: 'local',
  size: { minColumns: 2, defaultColumns: 3, maxColumns: 6, minRows: 3, defaultRows: 4, maxRows: 8 },
  decode: decodeCaptureWidget, defaultConfig: () => ({ title: 'Quick capture' }), View: CaptureWidget,
}

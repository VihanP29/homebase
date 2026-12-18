// Home widget `recently-accessed` (owner: Agent N): the resources opened most
// recently from Homebase, with where you stopped and an Open action, read
// from the same resource rows as the Library.
import { useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { href } from '../../app/routes'
import { decodeLimitWidget, type LimitConfig, type WidgetDefinition } from '../../widgets/registry'
import { LimitSettings } from '../../widgets/TodayFocusWidget'
import { iconFor } from '../resources/logic'
import { useRecordOpened } from '../resources/query'
import type { RecentResource } from './contracts'
import { formatWhen, resourceHref } from './logic'
import { openFailure, openResource } from './open'
import { useRecentResources } from './query'
import './library.css'

export function RecentlyAccessedWidget({ config }: { config: LimitConfig }) {
  const recent = useRecentResources(Math.min(config.limit, 50))
  if (!recent.data) return recent.error
    ? <ErrorNotice error={recent.error}><Button onClick={() => void recent.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading recent resources…</p>
  if (recent.data.length === 0) return <div className="library-widget-empty">
    <p className="muted small">Resources you open from the Library appear here.</p>
    <a className="small" href={href('library')}>Open Library</a>
  </div>
  return <ul className="library-widget" aria-label="Recently accessed resources">
    {recent.data.map(resource => <RecentItem key={resource.id} resource={resource} />)}
  </ul>
}

function RecentItem({ resource }: { resource: RecentResource }) {
  const opened = useRecordOpened()
  const [failed, setFailed] = useState(false)
  const open = async () => {
    setFailed(false)
    try {
      // Files are opened from the inspector, which has the stored file's details.
      if (resource.kind !== 'link') { location.hash = resourceHref(resource.id); return }
      await openResource(resource)
      opened.mutate(resource.id)
    } catch {
      setFailed(true)
    }
  }
  return <li>
    <span className="resource-icon small-icon" aria-hidden="true">{iconFor(resource.contentType)}</span>
    <span className="library-widget-main">
      <a href={resourceHref(resource.id)}>{resource.title}</a>
      <span className="muted small">
        {resource.host ?? 'File'} · {formatWhen(resource.lastOpenedAt)}
        {resource.resumePosition && ` · at ${resource.resumePosition}`}
      </span>
      {failed && <span className="field-error" role="alert">{openFailure(resource.kind)}</span>}
    </span>
    <Button aria-label={`${resource.resumePosition ? 'Continue' : 'Open'} ${resource.title}`} onClick={() => void open()}>
      {resource.resumePosition ? 'Continue' : 'Open'}</Button>
  </li>
}

export const recentlyAccessedWidget: WidgetDefinition<LimitConfig> = {
  id: 'recently-accessed', title: 'Recently accessed', description: 'Resources you opened last, with where you stopped',
  category: 'projects', glyph: '▤', workspace: 'library', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeLimitWidget, defaultConfig: () => ({ title: 'Recently accessed', limit: 6 }),
  View: RecentlyAccessedWidget, Settings: LimitSettings,
}

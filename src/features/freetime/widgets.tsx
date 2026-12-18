// Home `rediscovery` widget (owner: Agent M): a few forgotten items with
// revisit, snooze, dismiss and archive. It reads the same rediscovery query
// and writes the same feedback log as Free-Time Mode, so a dismissal here
// applies everywhere and survives restarts.
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { NumberField, TitleField } from '../../widgets/common'
import { decodeLimitWidget, type LimitConfig, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { ActionStatus, useSuggestionActions } from './actions'
import { useRediscovery } from './query'
import { canArchive, metaLine, seenLabel } from './rules'
import './freetime.css'

function RediscoverySettings({ config, onChange }: WidgetSettingsProps<LimitConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Items shown (at most)" value={config.limit} min={1} max={6} onChange={limit => onChange({ ...config, limit })} />
    <p className="small muted">How often items come back is set in Settings → Recommendations.</p>
  </>
}

export function RediscoveryWidget({ config }: { config: LimitConfig }) {
  const query = useRediscovery(false)
  const actions = useSuggestionActions('rediscovery')
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Looking for forgotten items…</p>
  if (!query.data.enabled) return <p className="muted">Recommendations are off. <a href={href('settings')}>Turn them on</a></p>
  const items = query.data.items.slice(0, config.limit)
  if (items.length === 0) return <div className="w-rediscovery">
    <p className="muted">Nothing forgotten right now. Saved items come back here after a while.</p>
    <a className="small" href={href('free-time')}>Open Free-Time Mode</a>
  </div>
  const now = Date.now()
  return <div className="w-rediscovery">
    <ul>{items.map(item => <li key={`${item.entity.entityType}:${item.entity.entityId}`}>
      <div>
        <button type="button" className="ft-link" disabled={actions.pending} onClick={() => actions.start(item)}>{item.title}</button>
        <span className="small muted">{metaLine(item)} · {seenLabel(item, now)}</span>
        {item.reasons[0] && <span className="small ft-reason">{item.reasons[0].text}</span>}
      </div>
      <div className="w-rediscovery-actions">
        <Button disabled={actions.pending} aria-label={`Snooze ${item.title} for a week`}
          onClick={() => actions.act(item, 'snoozed', { snoozeDays: 7 })}>Snooze</Button>
        <Button disabled={actions.pending} aria-label={`Dismiss ${item.title}`} onClick={() => actions.act(item, 'hidden')}>Dismiss</Button>
        {canArchive(item.entity) && <Button disabled={actions.pending} aria-label={`Archive ${item.title}`}
          onClick={() => void actions.archive(item)}>Archive</Button>}
      </div>
    </li>)}</ul>
    <ActionStatus actions={actions} />
    {query.data.total > items.length && <a className="small" href={href('free-time', 'rediscover')}>
      {query.data.total - items.length} more to rediscover</a>}
  </div>
}

export const rediscoveryWidget: WidgetDefinition<LimitConfig> = {
  id: 'rediscovery', title: 'Rediscover', description: 'Saved things you haven’t revisited lately, with snooze and dismiss',
  category: 'discovery', glyph: '↺', workspace: 'free-time', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 8, maxRows: 16 },
  decode: (version, input) => {
    const config = decodeLimitWidget(version, input)
    return config && config.limit <= 6 ? config : undefined
  },
  defaultConfig: () => ({ title: 'Rediscover', limit: 3 }),
  View: RediscoveryWidget, Settings: RediscoverySettings,
}

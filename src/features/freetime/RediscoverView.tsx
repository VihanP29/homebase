// Rediscover (owner: Agent M): things saved for a reason but not revisited
// lately. No deadlines and no backlog pressure.
import { useState } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { ActionStatus, MoreMenu, SnoozeMenu, useSuggestionActions } from './actions'
import type { Suggestion } from './contracts'
import { Disabled } from './Disabled'
import { useRediscovery } from './query'
import { filterByTab, groupLabels, minutesLabel, rediscoverTabs, seenLabel, type RediscoverTab } from './rules'
import { Art } from './SuggestionCard'

function cardHeading(item: Suggestion): string {
  const length = minutesLabel(item.minutes)
  if (length) return `${item.categoryLabel} · ${length}`
  if (item.costLevel === 0 && item.group === 'places') return `${item.categoryLabel} · free`
  return item.categoryLabel
}

export function RediscoverCard({ item, actions, now }: { item: Suggestion; actions: ReturnType<typeof useSuggestionActions>; now: number }) {
  const lead = item.reasons[0]?.text ?? ''
  const sentence = lead ? lead.charAt(0).toUpperCase() + lead.slice(1) + '.' : ''
  return <article className="card ft-rediscover-card" aria-label={item.title}>
    <header className="ft-card-header">
      <h2>{cardHeading(item)}</h2>
      <MoreMenu suggestion={item} actions={actions} experienced />
    </header>
    <Art suggestion={item} />
    <h3>{item.title}</h3>
    <p className="small muted">{seenLabel(item, now)}</p>
    {sentence && <p className="ft-why" title={item.why}>{sentence}</p>}
    <div className="ft-actions">
      <Button className="primary" disabled={actions.pending} onClick={() => actions.start(item)}>Revisit</Button>
      <SnoozeMenu suggestion={item} actions={actions} />
      <span className="ft-spacer" />
      <Button disabled={actions.pending} onClick={() => actions.act(item, 'hidden')}>Hide</Button>
    </div>
  </article>
}

export function RediscoverView() {
  const query = useRediscovery(true)
  const actions = useSuggestionActions('rediscovery')
  const [tab, setTab] = useState<RediscoverTab>('all')
  const now = Date.now()
  const items = query.data ? filterByTab(query.data.items, tab) : []

  function content() {
    if (!query.data) return query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p role="status" className="muted">Looking for forgotten items…</p>
    if (!query.data.enabled) return <div className="card"><Disabled /></div>
    if (query.data.items.length === 0) return <div className="card ft-calm">
      <h2>Nothing is waiting</h2>
      <p className="muted">Saved items appear here after they’ve sat untouched for a while. Hidden and snoozed items stay away.</p>
    </div>
    if (items.length === 0) return <p className="muted">Nothing in {groupLabels[tab as Exclude<RediscoverTab, 'all'>].toLowerCase()} right now.</p>
    return <div className="ft-rediscover-grid">
      {items.map(item => <RediscoverCard key={`${item.entity.entityType}:${item.entity.entityId}`} item={item} actions={actions} now={now} />)}
    </div>
  }

  return <div className="page-column wide ft-page">
    <header className="ft-header">
      <div>
        <h1 tabIndex={-1}>Rediscover</h1>
        <p className="muted">Things you saved for a reason, but haven’t revisited lately.</p>
      </div>
      <div className="form-actions">
        <a className="button" href={href('free-time')}>Free-Time Mode</a>
        <a className="button primary" href={href('settings')}>Preferences</a>
      </div>
    </header>
    <div className="filter-bar" role="group" aria-label="Show">
      {rediscoverTabs.map(option => <Button key={option} aria-pressed={tab === option} onClick={() => setTab(option)}>
        {option === 'all' ? 'For you' : groupLabels[option]}</Button>)}
    </div>
    <p className="ft-note">No deadlines, no backlog pressure. Revisit anything you feel like, or hide it from future suggestions.</p>
    {content()}
    <ActionStatus actions={actions} />
  </div>
}

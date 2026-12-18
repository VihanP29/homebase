// Free-Time Mode (owner: Agent M). `#free-time` is the chooser and its
// suggestions; `#free-time/rediscover` lists forgotten items. Leisure is
// never counted or framed as a failure.
import { useState } from 'react'
import { href, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { ActionStatus, useSuggestionActions } from './actions'
import { ContextChooser } from './ContextChooser'
import { Disabled } from './Disabled'
import type { FreeTimeContext, Suggestion, SuggestMode } from './contracts'
import { useRediscovery, useRelated, useSuggestions } from './query'
import { RediscoverView } from './RediscoverView'
import { cleanContext, defaultContext, newSeed, newSession, nothingFitsMessage, sameEntity, skip, windowLabels, type Session } from './rules'
import { IdeaList, SuggestionCard } from './SuggestionCard'
import './freetime.css'

function RediscoverTeaser() {
  const query = useRediscovery(false)
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Looking for forgotten items…</p>
  if (!query.data.enabled) return <p className="muted">Resurfacing is off.</p>
  return <>
    <p>{query.data.total === 0 ? 'Nothing has been waiting long. Saved items show up here once they’ve sat untouched for a while.'
      : query.data.total === 1 ? 'One saved interest hasn’t been revisited in a while.'
        : `${query.data.total} saved interests haven’t been revisited in a while.`}</p>
    {query.data.total > 0 && <a className="small" href={href('free-time', 'rediscover')}>Browse forgotten items ↗</a>}
  </>
}

function Related({ primary, onPick }: { primary: Suggestion; onPick: (suggestion: Suggestion) => void }) {
  const query = useRelated(primary.entity)
  const items = (query.data ?? []).filter(item => !sameEntity(item.entity, primary.entity))
  if (items.length === 0) return null
  return <Card className="ft-side">
    <h2>Related to this</h2>
    <IdeaList items={items} onPick={onPick} label={`Related to ${primary.title}`} />
  </Card>
}

function FreeTimeView() {
  const [context, setContext] = useState<FreeTimeContext>(defaultContext)
  const [session, setSession] = useState<Session>(() => newSession())
  const [mode, setMode] = useState<SuggestMode>('best')
  const [pinned, setPinned] = useState<Suggestion | null>(null)
  const result = useSuggestions({ context: cleanContext(context), seed: session.seed, skipped: session.skipped, mode })
  const actions = useSuggestionActions('free_time', () => setPinned(null))
  const now = Date.now()
  const data = result.data
  const primary = pinned ?? data?.primary ?? null
  const others = data
    ? [data.primary, ...data.others].filter((item): item is Suggestion => item !== null && (!primary || !sameEntity(item.entity, primary.entity))).slice(0, 3)
    : []

  function change(next: FreeTimeContext) {
    setPinned(null)
    setMode('best')
    setContext(next)
  }

  /** Pass over the current suggestion: never again this session, and it rests for the cooldown. */
  function another() {
    if (!primary) return
    actions.act(primary, 'shown')
    setSession(current => skip(current, primary.entity))
    setPinned(null)
  }

  function surprise() {
    setPinned(null)
    setMode('surprise')
    setSession(current => ({ ...current, seed: newSeed() }))
  }

  function body() {
    if (!data) return result.error
      ? <Card><ErrorNotice error={result.error}><Button onClick={() => void result.refetch()}>Retry</Button></ErrorNotice></Card>
      : <Card><p role="status" className="muted">Finding something for your free time…</p></Card>
    if (!data.enabled) return <Card><Disabled /></Card>
    if (!primary) {
      const message = nothingFitsMessage(data.nothingFits, data.hasCandidates, context.window)
      const hint = data.nothingFits
      return <Card className="ft-calm">
        <h2>{message.title}</h2>
        <p className="muted">{message.detail}</p>
        <div className="form-actions">
          {hint?.longerWindow && <Button onClick={() => change({ ...context, window: hint.longerWindow! })}>
            Try {windowLabels[hint.longerWindow].toLowerCase()}</Button>}
          {hint?.relaxFilters && <Button onClick={() => change({ window: context.window })}>Clear filters</Button>}
          {hint?.allSeen && <Button onClick={() => { setSession(newSession()); setPinned(null) }}>Start over</Button>}
          {mode === 'surprise' && <Button onClick={() => setMode('best')}>Back to best matches</Button>}
          {!data.hasCandidates && <a className="button" href={href('explore')}>Save ideas in Explore</a>}
        </div>
      </Card>
    }
    return <div className="ft-grid">
      <Card className="ft-main">
        <header className="ft-card-header">
          <h2 className="ft-section-title">{mode === 'surprise' ? 'A surprise for you' : 'Recommended for you'}</h2>
          {mode === 'surprise' && <Button className="ghost" onClick={() => { setMode('best'); setPinned(null) }}>Back to best matches</Button>}
          {result.isFetching && <span className="small muted" role="status">Updating…</span>}
        </header>
        <SuggestionCard suggestion={primary} actions={actions} onAnother={another} now={now}
          anotherLabel={data.remaining > 1 || pinned ? 'Another suggestion' : 'Nothing else fits, start over?'} />
      </Card>
      <div className="ft-column">
        <Card className="ft-side">
          <h2>Other ideas</h2>
          {others.length > 0 ? <IdeaList items={others} onPick={setPinned} label="Other ideas" />
            : <p className="muted">That’s the only idea that fits right now.</p>}
        </Card>
        <Related primary={primary} onPick={setPinned} />
        <Card className="ft-side">
          <h2>Rediscover</h2>
          <RediscoverTeaser />
        </Card>
      </div>
    </div>
  }

  return <div className="page-column wide ft-page">
    <header className="ft-header">
      <div>
        <h1 tabIndex={-1}>Free-Time Mode</h1>
        <p className="muted">Choose something interesting, not something you have to do.</p>
      </div>
      <Button className="primary" onClick={surprise}>Surprise me</Button>
    </header>
    <ContextChooser context={context} onChange={change} />
    {body()}
    <ActionStatus actions={actions} />
  </div>
}

export default function FreeTimePage() {
  const { param } = useLocation()
  return param === 'rediscover' ? <RediscoverView /> : <FreeTimeView />
}

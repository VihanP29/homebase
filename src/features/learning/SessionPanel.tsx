// Learning sessions (owner: Agent K, M4): start, resume, a live timer, notes
// while learning, finish (moves the topic's next step forward) and discard.
import { useState, type FormEvent } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { ConfirmDialog } from '../home/Dialog'
import { learningClient } from './client'
import { limits, type Session, type SessionFields, type TopicResource, type TopicSummary } from './contracts'
import { useLearningWrite } from './query'
import { elapsedLabel, fieldsFrom, sameFields, toggle, topicParam } from './rules'
import { useNow, WriteError } from './parts'

/**
 * Starts a session on `topic`. With `resume` it continues from the latest
 * stopping point. Disabled while another session is open (one at a time).
 */
export function StartSessionButton({ topic, openSession, resume = false, className = 'primary' }: {
  topic: TopicSummary; openSession: Session | null; resume?: boolean; className?: string
}) {
  // A stable id per attempt: a retried start never makes two sessions.
  const [id, setId] = useState(() => crypto.randomUUID())
  const start = useLearningWrite(learningClient.startSession)
  if (openSession?.topicId === topic.id) return null
  const blocked = openSession !== null || topic.archivedAt !== null
  const label = resume ? 'Resume' : 'Start session'
  return <span className="start-session">
    <Button className={className} disabled={blocked || start.isPending}
      title={openSession ? `A session on ${openSession.topicTitle} is open` : undefined}
      aria-label={`${label}: ${topic.title}`}
      onClick={() => start.mutate({ id, topicId: topic.id, resume }, { onSuccess: () => setId(crypto.randomUUID()) })}>
      {start.isPending ? 'Starting…' : `▶ ${label}`}
    </Button>
    <WriteError error={start.error} />
  </span>
}

/** Compact bar for an open session shown outside its topic page. */
export function SessionBar({ session }: { session: Session }) {
  const now = useNow()
  return <div className="session-bar" role="status">
    <span aria-hidden="true">●</span>
    <span className="grow">Learning <strong>{session.topicTitle}</strong> · <span className="tabular">{elapsedLabel(session.startedAt, now)}</span></span>
    <a className="button" href={href('learning', topicParam(session.topicId))}>Open session</a>
  </div>
}

/** The open session's panel on its topic page. */
export function SessionPanel({ session, topics, resources }: {
  session: Session; topics: TopicSummary[]; resources: TopicResource[]
}) {
  const now = useNow()
  const [draft, setDraft] = useState<SessionFields>(() => fieldsFrom(session))
  const [discarding, setDiscarding] = useState(false)
  const save = useLearningWrite(learningClient.saveSession)
  const finish = useLearningWrite(learningClient.finishSession, ['resources'])
  const discard = useLearningWrite(learningClient.discardSession)
  const change = (patch: Partial<SessionFields>) => setDraft(current => ({ ...current, ...patch }))
  const dirty = !sameFields(draft, fieldsFrom(session))
  const busy = save.isPending || finish.isPending || discard.isPending
  const others = topics.filter(topic => topic.id !== session.topicId && (topic.archivedAt === null || draft.topicIds.includes(topic.id)))
  const usable = resources.filter(resource => !resource.archived || draft.resourceIds.includes(resource.id))
  const request = () => ({ ...draft, nextStep: draft.nextStep.trim(), id: session.id, expectedRevision: session.revision })
  const onSave = (event: FormEvent) => {
    event.preventDefault()
    if (dirty && !busy) save.mutate(request())
  }
  const error = save.error ?? finish.error ?? discard.error

  return <form className="card session-panel" aria-labelledby="session-title" onSubmit={onSave}>
    <div className="panel-heading">
      <h2 id="session-title">Learning session</h2>
      <p className="session-timer" aria-live="off" aria-label={`Elapsed ${elapsedLabel(session.startedAt, now)}`}>
        {elapsedLabel(session.startedAt, now)}
      </p>
    </div>
    {session.startingPoint && <p className="small"><span className="muted">{session.resumedFromId ? 'Resumed from: ' : 'Starting from: '}</span>{session.startingPoint}</p>}
    <div className="session-fields">
      <label>Notes
        <textarea rows={4} maxLength={limits.sessionNotes} value={draft.notes} onChange={event => change({ notes: event.target.value })} />
      </label>
      <label>Insights
        <textarea rows={4} maxLength={limits.insights} value={draft.insights} onChange={event => change({ insights: event.target.value })} />
      </label>
      <label>Questions remaining
        <textarea rows={3} maxLength={limits.questionsRemaining} value={draft.questionsRemaining}
          onChange={event => change({ questionsRemaining: event.target.value })} />
      </label>
      <label>Next step <span className="muted small">(where to pick up next time)</span>
        <textarea rows={3} maxLength={limits.nextStep} value={draft.nextStep} onChange={event => change({ nextStep: event.target.value })} />
      </label>
    </div>
    {others.length > 0 && <fieldset className="choice-list">
      <legend>Other topics covered</legend>
      {others.map(topic => <label key={topic.id}>
        <input type="checkbox" checked={draft.topicIds.includes(topic.id)} onChange={() => change({ topicIds: toggle(draft.topicIds, topic.id) })} />
        {topic.title}
      </label>)}
    </fieldset>}
    {usable.length > 0 && <fieldset className="choice-list">
      <legend>Resources used</legend>
      {usable.map(resource => <label key={resource.id}>
        <input type="checkbox" checked={draft.resourceIds.includes(resource.id)}
          onChange={() => change({ resourceIds: toggle(draft.resourceIds, resource.id) })} />
        {resource.title}
      </label>)}
    </fieldset>}
    {error && <WriteError error={error} />}
    <div className="form-actions">
      <button type="submit" className="button" disabled={!dirty || busy}>{save.isPending ? 'Saving…' : dirty ? 'Save notes' : 'Saved'}</button>
      <Button className="primary" disabled={busy} onClick={() => finish.mutate(request())}>
        {finish.isPending ? 'Finishing…' : 'Finish session'}
      </Button>
      <Button disabled={busy} onClick={() => setDiscarding(true)}>Discard…</Button>
    </div>
    {discarding && <ConfirmDialog title="Discard this session?" confirm="Discard session" cancel="Keep session" danger
      message="The open session and its unsaved notes are removed. Finished sessions are never affected."
      onConfirm={() => discard.mutate({ id: session.id, expectedRevision: session.revision }, { onSettled: () => setDiscarding(false) })}
      onClose={() => setDiscarding(false)} />}
  </form>
}

/** A finished session in history, editable afterwards. */
export function SessionEntry({ session, editable }: { session: Session; editable: boolean }) {
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState<SessionFields>(() => fieldsFrom(session))
  const save = useLearningWrite(learningClient.saveSession)
  const fields: [string, string][] = [
    ['Started from', session.startingPoint], ['Notes', session.notes], ['Insights', session.insights],
    ['Questions remaining', session.questionsRemaining], ['Next step', session.nextStep],
  ]
  if (editing) {
    return <form className="session-edit topic-form" onSubmit={event => {
      event.preventDefault()
      save.mutate({ ...draft, id: session.id, expectedRevision: session.revision }, { onSuccess: () => setEditing(false) })
    }}>
      {(['notes', 'insights', 'questionsRemaining', 'nextStep'] as const).map(key => <label key={key}>
        {{ notes: 'Notes', insights: 'Insights', questionsRemaining: 'Questions remaining', nextStep: 'Next step' }[key]}
        <textarea rows={2} value={draft[key]} onChange={event => setDraft({ ...draft, [key]: event.target.value })} />
      </label>)}
      <WriteError error={save.error} />
      <div className="form-actions">
        <Button onClick={() => { setEditing(false); setDraft(fieldsFrom(session)) }}>Cancel</Button>
        <button type="submit" className="button primary" disabled={save.isPending}>Save</button>
      </div>
    </form>
  }
  return <>
    <dl className="facts">
      {fields.filter(([, value]) => value.trim() !== '').map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
    </dl>
    {editable && <Button className="icon-button" onClick={() => setEditing(true)}>Edit notes</Button>}
  </>
}

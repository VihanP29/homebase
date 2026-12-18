// Owner: Agent K (M4). Learning workspace: Topic library, Queue, Continue
// learning and Paths; `#learning/<topicId>` opens a topic page.
import { useState, type FormEvent } from 'react'
import { href, navigate, useLocation } from '../../app/routes'
import { Button } from '../../components/ui'
import { Dialog } from '../home/Dialog'
import { learningClient } from './client'
import { topicStates, type LearningOverview, type TopicState, type TopicSummary } from './contracts'
import { Failed, StateChip, Tabs, TopicProgress, WriteError } from './parts'
import { PathsView } from './PathsView'
import { useLearning, useLearningWrite } from './query'
import {
  filterCounts, lastSessionLabel, learningViews, libraryFilters, moveInQueue, parseLearningParam, parseLearningView,
  stateLabels, stoppingPoint, topicsInFilter, type LearningView, type LibraryFilter,
} from './rules'
import { SessionBar, StartSessionButton } from './SessionPanel'
import { fieldsValid, TopicFields, TopicView } from './TopicView'
import '../home/home.css'
import './learning.css'

export default function LearningPage() {
  const { param } = useLocation()
  const target = parseLearningParam(param)
  if (target) return <TopicView key={target.topicId} topicId={target.topicId} initialTab={target.tab} />
  return <LearningOverviewPage key={param ?? ''} initialView={parseLearningView(param) ?? 'library'} />
}

export function LearningOverviewPage({ initialView = 'library' }: { initialView?: LearningView }) {
  const query = useLearning()
  const [view, setView] = useState<LearningView>(initialView)
  const [creating, setCreating] = useState(false)
  const select = (next: LearningView) => {
    setView(next)
    history.replaceState(null, '', href('learning', next === 'library' ? null : next))
  }
  const data = query.data
  const counts = data ? { library: data.topics.filter(t => t.archivedAt === null).length, queue: data.queue.length,
    continue: data.continueLearning.length, paths: data.paths.filter(p => p.archivedAt === null).length } : undefined

  return <section className="learning-page" aria-labelledby="learning-title">
    <header className="learning-header">
      <h1 id="learning-title" tabIndex={-1}>Learning</h1>
      <Button className="primary" onClick={() => setCreating(true)}>+ Topic</Button>
    </header>
    {data?.openSession && <SessionBar session={data.openSession} />}
    <Tabs tabs={learningViews} selected={view} onSelect={select} label="Learning views" idPrefix="learning-view"
      panelId="learning-panel" counts={counts} />
    <div id="learning-panel" role="tabpanel" aria-labelledby={`learning-view-${view}`}>
      {!data
        ? query.error
          ? <Failed error={query.error} retry={() => void query.refetch()} />
          : <p role="status" className="muted" aria-busy="true">Loading learning…</p>
        : <>
          {view === 'library' && <TopicLibrary learning={data} onCreate={() => setCreating(true)} />}
          {view === 'queue' && <QueueView learning={data} />}
          {view === 'continue' && <ContinueView learning={data} />}
          {view === 'paths' && <PathsView learning={data} />}
        </>}
    </div>
    {creating && <NewTopicDialog state={view === 'queue' ? 'queued' : 'curious'} onClose={() => setCreating(false)} />}
  </section>
}

// ---- Topic library ----

function TopicLibrary({ learning, onCreate }: { learning: LearningOverview; onCreate: () => void }) {
  const [filter, setFilter] = useState<LibraryFilter>('all')
  const counts = filterCounts(learning.topics)
  const shown = topicsInFilter(learning.topics, filter)
  const now = Date.now()
  return <>
    <div className="filter-bar" role="group" aria-label="Topic state">
      {libraryFilters.map(item => <Button key={item.id} aria-pressed={filter === item.id} onClick={() => setFilter(item.id)}>
        {item.label}<span className="tab-count"> {counts[item.id]}</span>
      </Button>)}
    </div>
    <ul className="topic-grid" aria-label={`${libraryFilters.find(item => item.id === filter)!.label} topics`}>
      {shown.map(topic => <li key={topic.id}><TopicCard topic={topic} showProgress={learning.settings.showProgress} now={now} /></li>)}
      {filter !== 'archived' && filter !== 'completed' && <li>
        <button type="button" className="topic-card new-topic" onClick={onCreate}>
          <span aria-hidden="true" className="new-mark">+</span>
          <span>Add topic</span>
        </button>
      </li>}
      {shown.length === 0 && (filter === 'archived' || filter === 'completed') && <li className="empty-state muted">
        {filter === 'archived' ? 'No archived topics.' : 'No completed topics yet, and that’s fine.'}
      </li>}
    </ul>
  </>
}

export function TopicCard({ topic, showProgress, now }: { topic: TopicSummary; showProgress: boolean; now: number }) {
  return <a className="topic-card" href={href('learning', topic.id)}
    aria-label={`${topic.title}, ${topic.archivedAt !== null ? 'archived' : stateLabels[topic.state]}`}>
    <span className="topic-mark" aria-hidden="true">{topic.title.trim().charAt(0).toUpperCase()}</span>
    <h2>{topic.title}</h2>
    {topic.description && <p className="topic-description">{topic.description}</p>}
    <TopicProgress topic={topic} show={showProgress} />
    <StateChip state={topic.state} archived={topic.archivedAt !== null} />
    <p className="small muted">
      {lastSessionLabel(topic.lastSessionAt, now)}
      {topic.openQuestions > 0 && ` · ${topic.openQuestions} open question${topic.openQuestions === 1 ? '' : 's'}`}
    </p>
  </a>
}

// ---- Queue ----

function QueueView({ learning }: { learning: LearningOverview }) {
  const reorder = useLearningWrite(learningClient.reorderQueue)
  const remove = useLearningWrite(learningClient.setQueued)
  const add = useLearningWrite(learningClient.setQueued)
  const [adding, setAdding] = useState('')
  const topics = new Map(learning.topics.map(topic => [topic.id, topic]))
  const candidates = learning.topics.filter(topic => topic.archivedAt === null && topic.queuePosition === null && topic.state !== 'completed')
  const move = (id: string, delta: number) => reorder.mutate({ ids: moveInQueue(learning.queue, id, delta) })
  return <div className="topic-overview">
    <section className="card topic-panel" aria-labelledby="queue-title">
      <h2 id="queue-title">Up next</h2>
      <p className="small muted">Topics you’d like to look into soon, in the order you choose. No dates attached.</p>
      {learning.queue.length === 0 ? <p className="muted">The queue is empty. Add a topic below or from its page.</p>
        : <ol className="learning-list" aria-label="Learning queue">{learning.queue.map((id, index) => {
          const topic = topics.get(id)!
          return <li key={id}>
            <span className="position">{index + 1}</span>
            <span className="grow">
              <a href={href('learning', id)}>{topic.title}</a>
              <span className="small muted">{stateLabels[topic.state]}{stoppingPoint(topic) && ` · ${stoppingPoint(topic)}`}</span>
            </span>
            <Button className="icon-button" aria-label={`Move ${topic.title} up`} disabled={index === 0 || reorder.isPending}
              onClick={() => move(id, -1)}>↑</Button>
            <Button className="icon-button" aria-label={`Move ${topic.title} down`}
              disabled={index === learning.queue.length - 1 || reorder.isPending} onClick={() => move(id, 1)}>↓</Button>
            <Button className="icon-button" aria-label={`Remove ${topic.title} from the queue`} disabled={remove.isPending}
              onClick={() => remove.mutate({ id, queued: false })}>×</Button>
          </li>
        })}</ol>}
      {candidates.length > 0 && <form className="inline-add" onSubmit={(event: FormEvent) => {
        event.preventDefault()
        if (adding) add.mutate({ id: adding, queued: true }, { onSuccess: () => setAdding('') })
      }}>
        <select aria-label="Add a topic to the queue" value={adding} onChange={event => setAdding(event.target.value)}>
          <option value="">Choose a topic…</option>
          {candidates.map(topic => <option key={topic.id} value={topic.id}>{topic.title}</option>)}
        </select>
        <Button type="submit" disabled={!adding || add.isPending}>Add to queue</Button>
      </form>}
      <WriteError error={reorder.error ?? remove.error ?? add.error} />
    </section>
    <section className="card topic-panel" aria-labelledby="queue-resources">
      <h2 id="queue-resources">Resources to look at</h2>
      {learning.queueResources.length === 0
        ? <p className="muted small">Unfinished resources of queued topics appear here.</p>
        : <ul className="learning-list">{learning.queueResources.map(resource => <li key={resource.resourceId}>
          <span className="grow">
            <a href={href('library', resource.resourceId)}>{resource.title}</a>
            <span className="small muted">{resource.contentType} · for {topics.get(resource.topicId)?.title}</span>
          </span>
        </li>)}</ul>}
    </section>
  </div>
}

// ---- Continue learning ----

function ContinueView({ learning }: { learning: LearningOverview }) {
  const topics = new Map(learning.topics.map(topic => [topic.id, topic]))
  const now = Date.now()
  if (learning.continueLearning.length === 0) {
    return <p className="muted empty-state">Nothing in progress. Start a session from any topic and your stopping point shows up here.</p>
  }
  return <ul className="topic-grid" aria-label="Continue learning">
    {learning.continueLearning.map(id => {
      const topic = topics.get(id)!
      const point = stoppingPoint(topic)
      return <li key={id}><section className="card topic-panel continue-card" aria-labelledby={`continue-${id}`}>
        <StateChip state={topic.state} />
        <h3 id={`continue-${id}`}><a href={href('learning', id)}>{topic.title}</a></h3>
        <p className={point ? '' : 'muted'}>{point || 'No stopping point saved.'}</p>
        <div className="footer">
          <span className="small muted">{lastSessionLabel(topic.lastSessionAt, now)}</span>
          <StartSessionButton topic={topic} openSession={learning.openSession} resume={topic.latestSession !== null} />
        </div>
      </section></li>
    })}
  </ul>
}

// ---- New topic ----

function NewTopicDialog({ state, onClose }: { state: TopicState; onClose: () => void }) {
  const create = useLearningWrite(learningClient.create)
  // A stable id across retries of the same draft: a lost reply never makes two topics.
  const [id] = useState(() => crypto.randomUUID())
  const [draft, setDraft] = useState({
    title: '', description: '', motivation: '', category: '', state,
    interestLevel: null as number | null, estimatedMinutes: null as number | null,
  })
  const change = (patch: Partial<typeof draft>) => setDraft(current => ({ ...current, ...patch }))
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!fieldsValid(draft) || create.isPending) return
    create.mutate({ id, ...draft, title: draft.title.trim() }, {
      onSuccess: topic => { onClose(); navigate('learning', topic.id) },
    })
  }
  return <Dialog title="New topic" onClose={onClose}>
    <form className="topic-form" onSubmit={submit}>
      <TopicFields draft={draft} change={change} />
      <label>State
        <select value={draft.state} onChange={event => change({ state: event.target.value as TopicState })}>
          {topicStates.filter(value => value !== 'completed').map(value => <option key={value} value={value}>{stateLabels[value]}</option>)}
        </select>
      </label>
      <p className="small muted">No deadline. Add questions, resources and a knowledge board from the topic page.</p>
      <WriteError error={create.error} />
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={!fieldsValid(draft) || create.isPending}>
          {create.isPending ? 'Creating…' : 'Create topic'}
        </button>
      </div>
    </form>
  </Dialog>
}

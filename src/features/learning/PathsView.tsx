// Structured paths (owner: Agent K, M4): ordered collections of topics with
// each topic's state and exercises. The next topic is derived in Rust.
import { useState, type FormEvent } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { Dialog } from '../home/Dialog'
import { learningClient } from './client'
import { limits, type LearningOverview, type PathSummary, type TopicSummary } from './contracts'
import { StateChip, WriteError } from './parts'
import { useLearningWrite } from './query'
import { moveInQueue } from './rules'

export function PathsView({ learning }: { learning: LearningOverview }) {
  const [editing, setEditing] = useState<PathSummary | 'new' | null>(null)
  const [showArchived, setShowArchived] = useState(false)
  const topics = new Map(learning.topics.map(topic => [topic.id, topic]))
  const shown = learning.paths.filter(path => (path.archivedAt !== null) === showArchived)
  const archivedCount = learning.paths.filter(path => path.archivedAt !== null).length
  return <div className="paths-view">
    <div className="form-actions">
      <Button className="primary" onClick={() => setEditing('new')}>+ Path</Button>
      {(archivedCount > 0 || showArchived) && <Button aria-pressed={showArchived} onClick={() => setShowArchived(!showArchived)}>
        Archived paths <span className="tab-count">{archivedCount}</span>
      </Button>}
    </div>
    {shown.length === 0
      ? <p className="muted empty-state">{showArchived ? 'No archived paths.'
        : 'No paths yet. A path puts topics in a learning order, like a syllabus you can change any time.'}</p>
      : <ul className="topic-grid" aria-label={showArchived ? 'Archived paths' : 'Paths'}>
        {shown.map(path => <li key={path.id}><PathCard path={path} topics={topics} onEdit={() => setEditing(path)} /></li>)}
      </ul>}
    {editing && <PathDialog path={editing === 'new' ? null : editing} topics={learning.topics} onClose={() => setEditing(null)} />}
  </div>
}

function PathCard({ path, topics, onEdit }: { path: PathSummary; topics: Map<string, TopicSummary>; onEdit: () => void }) {
  const archive = useLearningWrite(learningClient.setPathArchived)
  const archived = path.archivedAt !== null
  return <section className="card path-card" aria-labelledby={`path-${path.id}`}>
    <div className="panel-heading">
      <h2 id={`path-${path.id}`}>{path.title}</h2>
      <span className="topic-actions">
        {!archived && <Button className="icon-button" onClick={onEdit} aria-label={`Edit path ${path.title}`}>Edit</Button>}
        <Button className="icon-button" disabled={archive.isPending}
          onClick={() => archive.mutate({ id: path.id, expectedRevision: path.revision, archived: !archived })}>
          {archived ? 'Restore' : 'Archive'}
        </Button>
      </span>
    </div>
    {path.description && <p className="muted small">{path.description}</p>}
    {path.topicIds.length === 0 ? <p className="muted small">No topics yet.</p>
      : <ol>{path.topicIds.map(id => {
        const topic = topics.get(id)
        if (!topic) return null
        const next = id === path.nextTopicId
        return <li key={id} className={next ? 'next' : ''}>
          <a href={href('learning', id)}>{topic.title}</a>{' '}
          <StateChip state={topic.state} archived={topic.archivedAt !== null} />
          {topic.exercisesTotal > 0 && <span className="small muted"> · {topic.exercisesTotal} exercise{topic.exercisesTotal === 1 ? '' : 's'}</span>}
          {next && <span className="small"> · next up</span>}
        </li>
      })}</ol>}
    {path.topicIds.length > 0 && path.nextTopicId === null && <p className="small muted">Every topic on this path is completed.</p>}
    <WriteError error={archive.error} />
  </section>
}

function PathDialog({ path, topics, onClose }: { path: PathSummary | null; topics: TopicSummary[]; onClose: () => void }) {
  const [id] = useState(() => path?.id ?? crypto.randomUUID())
  const [title, setTitle] = useState(path?.title ?? '')
  const [description, setDescription] = useState(path?.description ?? '')
  const [order, setOrder] = useState<string[]>(path?.topicIds ?? [])
  const [adding, setAdding] = useState('')
  const create = useLearningWrite(learningClient.createPath)
  const edit = useLearningWrite(learningClient.editPath)
  const byId = new Map(topics.map(topic => [topic.id, topic]))
  const options = topics.filter(topic => topic.archivedAt === null && !order.includes(topic.id))
  const pending = create.isPending || edit.isPending
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!title.trim() || pending) return
    if (path) edit.mutate({ id, expectedRevision: path.revision, title: title.trim(), description, topicIds: order }, { onSuccess: onClose })
    else create.mutate({ id, title: title.trim(), description, topicIds: order }, { onSuccess: onClose })
  }
  return <Dialog title={path ? 'Edit path' : 'New path'} onClose={onClose}>
    <form className="topic-form path-editor" onSubmit={submit}>
      <label>Title
        <input value={title} maxLength={limits.pathTitle} required autoFocus onChange={event => setTitle(event.target.value)} />
      </label>
      <label>Description <span className="muted small">(optional)</span>
        <textarea rows={2} maxLength={limits.pathDescription} value={description} onChange={event => setDescription(event.target.value)} />
      </label>
      <fieldset className="choice-list">
        <legend>Topics in order</legend>
        {order.length === 0 ? <p className="muted small">Add topics below.</p>
          : <ol>{order.map((topicId, index) => <li key={topicId}>
            <span>{index + 1}. {byId.get(topicId)?.title ?? 'Missing topic'}</span>
            <Button className="icon-button" aria-label={`Move ${byId.get(topicId)?.title ?? 'topic'} up`} disabled={index === 0}
              onClick={() => setOrder(moveInQueue(order, topicId, -1))}>↑</Button>
            <Button className="icon-button" aria-label={`Move ${byId.get(topicId)?.title ?? 'topic'} down`} disabled={index === order.length - 1}
              onClick={() => setOrder(moveInQueue(order, topicId, 1))}>↓</Button>
            <Button className="icon-button" aria-label={`Remove ${byId.get(topicId)?.title ?? 'topic'} from path`}
              onClick={() => setOrder(order.filter(other => other !== topicId))}>×</Button>
          </li>)}</ol>}
      </fieldset>
      {options.length > 0 && <div className="inline-add">
        <select aria-label="Add a topic to the path" value={adding} onChange={event => setAdding(event.target.value)}>
          <option value="">Choose a topic…</option>
          {options.map(topic => <option key={topic.id} value={topic.id}>{topic.title}</option>)}
        </select>
        <Button disabled={!adding} onClick={() => { setOrder([...order, adding]); setAdding('') }}>Add</Button>
      </div>}
      <WriteError error={create.error ?? edit.error} />
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={!title.trim() || pending}>{pending ? 'Saving…' : 'Save path'}</button>
      </div>
    </form>
  </Dialog>
}

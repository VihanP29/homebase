// Topic page (owner: Agent K, M4): every PROJECT_BRIEF §10 property, the
// session panel, resources, notes, session history and the knowledge board.
import { useState, type FormEvent } from 'react'
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { openExternal } from '../../lib/native'
import { ConfirmDialog, Dialog } from '../home/Dialog'
import { useProjects } from '../projects/query'
import { ResourcePicker } from '../resources/ResourcePicker'
import { useTasks } from '../tasks/query'
import { learningClient } from './client'
import {
  limits, topicStates, type ItemKind, type LearningItem, type LearningOverview, type LinkKind, type TopicDetail,
  type TopicRef, type TopicState, type TopicSummary,
} from './contracts'
import { Failed, StateChip, Tabs, TopicProgress, WriteError } from './parts'
import { useLearning, useLearningWrite, useTopic } from './query'
import {
  dayLabel, editFrom, itemLabels, itemsOf, lastSessionLabel, minutesLabel, optionalNumber, stateLabels, stoppingPoint,
  topicParam, topicTabs, validOptional, type TopicTab,
} from './rules'
import { SessionBar, SessionEntry, SessionPanel, StartSessionButton } from './SessionPanel'
import '../home/home.css'
import './learning.css'

export function TopicView({ topicId, initialTab }: { topicId: string; initialTab: TopicTab }) {
  const query = useTopic(topicId)
  const overview = useLearning()
  const [tab, setTab] = useState<TopicTab>(initialTab)
  if (!query.data || !overview.data) {
    const error = query.error ?? overview.error
    return <section className="topic-page" aria-labelledby="topic-title">
      <h1 id="topic-title" tabIndex={-1}><a href={href('learning')}>Learning</a> <span aria-hidden="true">/</span> Topic</h1>
      {error
        ? <Failed error={error} retry={() => { void query.refetch(); void overview.refetch() }}>
          {' '}<a className="button" href={href('learning')}>All topics</a>
        </Failed>
        : <p role="status" className="muted">Loading topic…</p>}
    </section>
  }
  const detail = query.data
  const topic = detail.summary
  const learning = overview.data
  const archived = topic.archivedAt !== null
  const open = learning.openSession
  const select = (next: TopicTab) => {
    setTab(next)
    history.replaceState(null, '', href('learning', topicParam(topic.id, next)))
  }

  return <section className="topic-page" aria-labelledby="topic-title">
    <header className="topic-header">
      <div className="topic-heading">
        <h1 id="topic-title" tabIndex={-1}><a href={href('learning')}>Learning</a> <span aria-hidden="true">/</span> {topic.title}</h1>
        {topic.description && <p className="muted">{topic.description}</p>}
      </div>
      <div className="topic-actions">
        {!archived && <StartSessionButton topic={topic} openSession={open} resume={topic.sessionCount > 0} />}
        <TopicActions topic={topic} />
      </div>
    </header>
    {archived && <p className="notice" role="note">This topic is archived and read-only. Restore it to make changes.</p>}
    {open && open.topicId === topic.id && <SessionPanel key={open.id} session={open} topics={learning.topics} resources={detail.resources} />}
    {open && open.topicId !== topic.id && <SessionBar session={open} />}
    <Tabs tabs={topicTabs} selected={tab} onSelect={select} label="Topic sections" idPrefix="topic-tab" panelId="topic-panel" />
    <div id="topic-panel" role="tabpanel" aria-labelledby={`topic-tab-${tab}`}>
      {tab === 'overview' && <OverviewTab detail={detail} learning={learning} onShow={select} />}
      {tab === 'resources' && <ResourcesTab detail={detail} />}
      {tab === 'notes' && <NotesTab detail={detail} />}
      {tab === 'sessions' && <SessionsTab detail={detail} />}
      {tab === 'board' && <BoardTab topic={topic} />}
    </div>
  </section>
}

// ---- Header actions ----

function TopicActions({ topic }: { topic: TopicSummary }) {
  const [editing, setEditing] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const state = useLearningWrite(learningClient.setState)
  const queue = useLearningWrite(learningClient.setQueued)
  const archive = useLearningWrite(learningClient.setArchived, ['boards'])
  const archived = topic.archivedAt !== null
  const toggle = () => archive.mutate({ id: topic.id, expectedRevision: topic.revision, archived: !archived }, {
    onSuccess: () => setConfirming(false),
  })
  if (archived) return <>
    <Button className="primary" disabled={archive.isPending} onClick={toggle}>Restore</Button>
    <WriteError error={archive.error} />
  </>
  return <>
    <label className="inline-field">State{' '}
      <select value={topic.state} disabled={state.isPending}
        onChange={event => state.mutate({ id: topic.id, expectedRevision: topic.revision, state: event.target.value as TopicState })}>
        {topicStates.map(value => <option key={value} value={value}>{stateLabels[value]}</option>)}
      </select>
    </label>
    <Button disabled={queue.isPending} aria-pressed={topic.queuePosition !== null}
      onClick={() => queue.mutate({ id: topic.id, queued: topic.queuePosition === null })}>
      {topic.queuePosition !== null ? 'In queue ✓' : 'Add to queue'}
    </Button>
    <Button onClick={() => setEditing(true)}>Edit topic</Button>
    <Button onClick={() => setConfirming(true)}>Archive</Button>
    <WriteError error={state.error ?? queue.error ?? (confirming ? null : archive.error)} />
    {editing && <EditTopicDialog topic={topic} onClose={() => setEditing(false)} />}
    {confirming && <ConfirmDialog title={`Archive ${topic.title}?`} confirm="Archive topic" cancel="Cancel"
      message={<>
        <p>The topic and its knowledge board leave the library, queue and search. Questions, sessions and links are kept, and you can restore it from Archived.</p>
        <WriteError error={archive.error} />
      </>}
      onConfirm={toggle} onClose={() => { setConfirming(false); archive.reset() }} />}
  </>
}

type FieldDraft = {
  title: string; description: string; motivation: string; category: string
  interestLevel: number | null; estimatedMinutes: number | null
}

export function TopicFields<D extends FieldDraft>({ draft, change }: { draft: D; change: (patch: Partial<FieldDraft>) => void }) {
  return <>
    <label>Name
      <input value={draft.title} maxLength={limits.title} required autoFocus onChange={event => change({ title: event.target.value })} />
    </label>
    <label>Description <span className="muted small">(optional)</span>
      <textarea rows={2} maxLength={limits.description} value={draft.description} onChange={event => change({ description: event.target.value })} />
    </label>
    <label>Why learn this? <span className="muted small">(optional)</span>
      <textarea rows={2} maxLength={limits.motivation} value={draft.motivation} onChange={event => change({ motivation: event.target.value })} />
    </label>
    <div className="form-pair">
      <label>Category <span className="muted small">(optional)</span>
        <input value={draft.category} maxLength={limits.category} onChange={event => change({ category: event.target.value })} />
      </label>
      <label>Interest <span className="muted small">(1–5, optional)</span>
        <input type="number" min={1} max={5} step={1} value={draft.interestLevel ?? ''}
          aria-invalid={!validOptional(draft.interestLevel, 1, 5)}
          onChange={event => change({ interestLevel: optionalNumber(event.target.value) })} />
      </label>
      <label>Estimated minutes <span className="muted small">(optional)</span>
        <input type="number" min={1} max={100000} step={5} value={draft.estimatedMinutes ?? ''}
          aria-invalid={!validOptional(draft.estimatedMinutes, 1, 100_000)}
          onChange={event => change({ estimatedMinutes: optionalNumber(event.target.value) })} />
      </label>
    </div>
  </>
}

export const fieldsValid = (draft: { title: string; interestLevel: number | null; estimatedMinutes: number | null }) =>
  draft.title.trim() !== '' && validOptional(draft.interestLevel, 1, 5) && validOptional(draft.estimatedMinutes, 1, 100_000)

function EditTopicDialog({ topic, onClose }: { topic: TopicSummary; onClose: () => void }) {
  const tasks = useTasks()
  const edit = useLearningWrite(learningClient.edit, ['boards'])
  const [draft, setDraft] = useState(() => editFrom(topic))
  const change = (patch: Partial<typeof draft>) => setDraft(current => ({ ...current, ...patch }))
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (fieldsValid(draft)) edit.mutate(draft, { onSuccess: onClose })
  }
  return <Dialog title="Edit topic" onClose={onClose}>
    <form className="topic-form" onSubmit={submit}>
      <TopicFields draft={draft} change={change} />
      <label>Current understanding
        <textarea rows={3} maxLength={limits.understanding} value={draft.understanding} onChange={event => change({ understanding: event.target.value })} />
      </label>
      <label>Next step
        <input value={draft.nextStep} maxLength={limits.nextStep} onChange={event => change({ nextStep: event.target.value })} />
      </label>
      <label>Area <span className="muted small">(optional)</span>
        <select value={draft.areaId ?? ''} onChange={event => change({ areaId: event.target.value || null })}>
          <option value="">None</option>
          {tasks.data?.areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
          {draft.areaId && tasks.data && !tasks.data.areas.some(area => area.id === draft.areaId) && <option value={draft.areaId}>Archived area</option>}
        </select>
      </label>
      <WriteError error={edit.error} />
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={!fieldsValid(draft) || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</button>
      </div>
    </form>
  </Dialog>
}

// ---- Overview ----

function OverviewTab({ detail, learning, onShow }: { detail: TopicDetail; learning: LearningOverview; onShow: (tab: TopicTab) => void }) {
  const topic = detail.summary
  const editable = topic.archivedAt === null
  const finished = detail.sessions.filter(session => session.endedAt !== null)
  return <div className="topic-overview">
    <div className="topic-overview-column">
      <ContinueCard topic={topic} learning={learning} />
      <ItemsCard topic={topic} items={detail.items} kind="question" editable={editable} />
      <ItemsCard topic={topic} items={detail.items} kind="exercise" editable={editable} />
      <ItemsCard topic={topic} items={detail.items} kind="milestone" editable={editable} />
    </div>
    <div className="topic-overview-column">
      <AboutCard detail={detail} />
      <section className="card topic-panel" aria-labelledby="saved-resources">
        <div className="panel-heading"><h2 id="saved-resources">Saved resources</h2>
          <Button className="icon-button" onClick={() => onShow('resources')}>All resources</Button></div>
        {detail.resources.length === 0
          ? <p className="muted small">No resources yet. Link a video, article or book from the Library.</p>
          : <ul className="link-chips">{detail.resources.slice(0, 4).map(resource => <li key={resource.id}>
            <span aria-hidden="true">{resource.contentType === 'video' ? '▷' : '▤'}</span>
            <a href={href('library', resource.id)}>{resource.title}</a>
            <span className="small muted">{resource.readingStatus.replace('_', ' ')}</span>
          </li>)}</ul>}
      </section>
      <TopicLinks detail={detail} topics={learning.topics} editable={editable} />
    </div>
    <div className="topic-overview-column">
      <section className="card topic-panel" aria-labelledby="session-history">
        <h2 id="session-history">Session history</h2>
        {finished.length === 0
          ? <p className="muted small">No sessions yet. Start one whenever you like; there’s no schedule to keep.</p>
          : <ul className="session-history">{finished.slice(0, 3).map(session => <li key={session.id}>
            <strong>{dayLabel(session.startedAt)} · {minutesLabel(session.minutes ?? 0)}</strong>
            <span className="small muted">{session.nextStep || session.notes.split('\n')[0] || 'No notes'}</span>
          </li>)}</ul>}
        <Button className="icon-button" onClick={() => onShow('sessions')}>Open history</Button>
      </section>
      <ProjectsCard detail={detail} editable={editable} />
      <PreferencesCard topic={topic} learning={learning} />
    </div>
  </div>
}

function ContinueCard({ topic, learning }: { topic: TopicSummary; learning: LearningOverview }) {
  const point = stoppingPoint(topic)
  const latest = topic.latestSession
  return <section className="card topic-panel continue-card" aria-labelledby="continue-learning">
    <h2 id="continue-learning">Continue learning</h2>
    <StateChip state={topic.state} archived={topic.archivedAt !== null} />
    <TopicProgress topic={topic} show={learning.settings.showProgress} />
    {point
      ? <><h3>Next step</h3><p>{point}</p></>
      : <p className="muted">No next step yet. Add one while editing the topic or when you finish a session.</p>}
    <div className="footer">
      <span className="small muted">{latest ? `Last session · ${minutesLabel(latest.minutes)} · ${dayLabel(latest.endedAt)}` : 'No sessions yet'}</span>
      {topic.archivedAt === null && <StartSessionButton topic={topic} openSession={learning.openSession} resume={latest !== null} />}
    </div>
  </section>
}

function AboutCard({ detail }: { detail: TopicDetail }) {
  const topic = detail.summary
  const facts: [string, string][] = [
    ['Why learn this?', topic.motivation], ['Current understanding', topic.understanding], ['Category', topic.category],
    ['Interest', topic.interestLevel === null ? '' : `${topic.interestLevel} of 5`],
    ['Estimated time', topic.estimatedMinutes === null ? '' : minutesLabel(topic.estimatedMinutes)],
  ]
  const shown = facts.filter(([, value]) => value.trim() !== '')
  return <section className="card topic-panel" aria-labelledby="about-topic">
    <h2 id="about-topic">About this topic</h2>
    {shown.length === 0
      ? <p className="muted small">Add why it interests you and what you already know with Edit topic.</p>
      : <dl className="facts">{shown.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>}
    {detail.paths.length > 0 && <p className="small">Part of {detail.paths.map((path, index) => <span key={path.id}>
      {index > 0 && ', '}<a href={href('learning', 'paths')}>{path.title}</a></span>)}</p>}
  </section>
}

function ItemsCard({ topic, items, kind, editable }: { topic: TopicSummary; items: LearningItem[]; kind: ItemKind; editable: boolean }) {
  const labels = itemLabels[kind]
  const shown = itemsOf(items, kind)
  const [text, setText] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const create = useLearningWrite(learningClient.createItem)
  const edit = useLearningWrite(learningClient.editItem)
  const remove = useLearningWrite(learningClient.deleteItem)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!text.trim() || create.isPending) return
    create.mutate({ id, topicId: topic.id, kind, text: text.trim() }, { onSuccess: () => { setText(''); setId(crypto.randomUUID()) } })
  }
  const headingId = `items-${kind}`
  return <section className="card topic-panel" aria-labelledby={headingId}>
    <h2 id={headingId}>{labels.title}{kind !== 'question' && <span className="muted small"> · optional, no deadline</span>}</h2>
    {shown.length === 0 && <p className="muted small">{kind === 'question' ? 'Nothing to investigate yet.' : 'None yet.'}</p>}
    {shown.length > 0 && <ul className="item-list">{shown.map(item => <li key={item.id} className={item.doneAt !== null ? 'done' : ''}>
      <input type="checkbox" checked={item.doneAt !== null} disabled={!editable || edit.isPending}
        aria-label={`${labels.done}: ${item.text}`}
        onChange={event => edit.mutate({ id: item.id, expectedRevision: item.revision, text: item.text, details: item.details, done: event.target.checked })} />
      <span className="item-text">
        <span className="item-label">{item.text}</span>
        {item.details && <span className="small muted">{item.details}</span>}
      </span>
      {editable && <Button className="icon-button" aria-label={`Remove ${item.text}`} disabled={remove.isPending}
        onClick={() => remove.mutate({ id: item.id, expectedRevision: item.revision })}>×</Button>}
    </li>)}</ul>}
    {editable && <form className="inline-add" onSubmit={submit}>
      <input aria-label={labels.add} placeholder={`${labels.add}…`} value={text} maxLength={limits.itemText}
        onChange={event => setText(event.target.value)} />
      <Button type="submit" disabled={!text.trim() || create.isPending}>Add</Button>
    </form>}
    <WriteError error={create.error ?? edit.error ?? remove.error} />
  </section>
}

const linkSections: { kind: LinkKind; key: 'prerequisites' | 'related'; title: string; empty: string }[] = [
  { kind: 'prerequisite', key: 'prerequisites', title: 'Builds on', empty: 'No prerequisites.' },
  { kind: 'related', key: 'related', title: 'Related topics', empty: 'No related topics.' },
]

function TopicLinks({ detail, topics, editable }: { detail: TopicDetail; topics: TopicSummary[]; editable: boolean }) {
  const topic = detail.summary
  const link = useLearningWrite(learningClient.linkTopic)
  const [choice, setChoice] = useState<Record<LinkKind, string>>({ prerequisite: '', related: '' })
  const candidates = (linked: TopicRef[]) =>
    topics.filter(other => other.id !== topic.id && other.archivedAt === null && !linked.some(ref => ref.id === other.id))
  return <section className="card topic-panel" aria-labelledby="topic-links">
    <h2 id="topic-links">Prerequisites and related</h2>
    {linkSections.map(section => {
      const linked = detail[section.key]
      const options = candidates(linked)
      return <div key={section.kind}>
        <p className="section-label">{section.title}</p>
        {linked.length === 0 ? <p className="muted small">{section.empty}</p>
          : <ul className="link-chips">{linked.map(ref => <li key={ref.id}>
            <span aria-hidden="true">◈</span>
            <a href={href('learning', ref.id)}>{ref.title}</a>
            <span className="small muted">{ref.archived ? 'Archived' : stateLabels[ref.state]}</span>
            {editable && <Button className="icon-button" aria-label={`Unlink ${ref.title}`} disabled={link.isPending}
              onClick={() => link.mutate({ topicId: topic.id, otherId: ref.id, kind: section.kind, linked: false })}>×</Button>}
          </li>)}</ul>}
        {editable && options.length > 0 && <form className="inline-add" onSubmit={event => {
          event.preventDefault()
          const other = choice[section.kind]
          if (other) link.mutate({ topicId: topic.id, otherId: other, kind: section.kind, linked: true },
            { onSuccess: () => setChoice(current => ({ ...current, [section.kind]: '' })) })
        }}>
          <select aria-label={`Add to ${section.title.toLowerCase()}`} value={choice[section.kind]}
            onChange={event => setChoice(current => ({ ...current, [section.kind]: event.target.value }))}>
            <option value="">Choose a topic…</option>
            {options.map(other => <option key={other.id} value={other.id}>{other.title}</option>)}
          </select>
          <Button type="submit" disabled={!choice[section.kind] || link.isPending}>Link</Button>
        </form>}
      </div>
    })}
    {detail.dependents.length > 0 && <div>
      <p className="section-label">Leads to</p>
      <ul className="link-chips">{detail.dependents.map(ref => <li key={ref.id}>
        <span aria-hidden="true">→</span><a href={href('learning', ref.id)}>{ref.title}</a>
      </li>)}</ul>
    </div>}
    <WriteError error={link.error} />
  </section>
}

function ProjectsCard({ detail, editable }: { detail: TopicDetail; editable: boolean }) {
  const topic = detail.summary
  const projects = useProjects()
  const link = useLearningWrite(learningClient.linkProject, ['projects'])
  const [choice, setChoice] = useState('')
  const options = projects.data?.projects.filter(project => project.archivedAt === null && !detail.projects.some(ref => ref.id === project.id)) ?? []
  return <section className="card topic-panel" aria-labelledby="topic-projects">
    <h2 id="topic-projects">Projects</h2>
    {detail.projects.length === 0 ? <p className="muted small">Not linked to a project.</p>
      : <ul className="link-chips">{detail.projects.map(project => <li key={project.id}>
        <span aria-hidden="true">◈</span>
        <a href={href('projects', project.id)}>{project.name}</a>
        {project.archived && <span className="small muted">Archived</span>}
        {editable && <Button className="icon-button" aria-label={`Unlink ${project.name}`} disabled={link.isPending}
          onClick={() => link.mutate({ topicId: topic.id, projectId: project.id, linked: false })}>×</Button>}
      </li>)}</ul>}
    {editable && options.length > 0 && <form className="inline-add" onSubmit={event => {
      event.preventDefault()
      if (choice) link.mutate({ topicId: topic.id, projectId: choice, linked: true }, { onSuccess: () => setChoice('') })
    }}>
      <select aria-label="Link a project" value={choice} onChange={event => setChoice(event.target.value)}>
        <option value="">Choose a project…</option>
        {options.map(project => <option key={project.id} value={project.id}>{project.name}</option>)}
      </select>
      <Button type="submit" disabled={!choice || link.isPending}>Link</Button>
    </form>}
    {projects.error && <p className="small muted">Projects couldn’t load, so new links are unavailable.</p>}
    <WriteError error={link.error} />
  </section>
}

function PreferencesCard({ topic, learning }: { topic: TopicSummary; learning: LearningOverview }) {
  const settings = useLearningWrite(learningClient.editSettings)
  const show = learning.settings.showProgress
  return <section className="card topic-panel" aria-labelledby="learning-preferences">
    <h2 id="learning-preferences">Learning preferences</h2>
    <label className="check-row"><span>Show progress <span className="muted small">(optional, all topics)</span></span>
      <input type="checkbox" checked={show} disabled={settings.isPending}
        onChange={event => settings.mutate({ expectedRevision: learning.settings.revision, showProgress: event.target.checked })} />
    </label>
    <div className="check-row"><span>Queue</span><span className="small">{topic.queuePosition !== null ? 'In your queue' : 'Not queued'}</span></div>
    <div className="check-row"><span>Deadline</span><span className="small muted">None. Learning here has no due dates.</span></div>
    <WriteError error={settings.error} />
  </section>
}

// ---- Resources ----

function ResourcesTab({ detail }: { detail: TopicDetail }) {
  const topic = detail.summary
  const editable = topic.archivedAt === null
  const [picking, setPicking] = useState(false)
  const [openFailed, setOpenFailed] = useState(false)
  const link = useLearningWrite(learningClient.linkResource, ['resources'])
  return <section className="card topic-panel" aria-labelledby="topic-resources">
    <div className="panel-heading"><h2 id="topic-resources">Resources</h2>
      {editable && !picking && <Button onClick={() => setPicking(true)}>+ Link resource</Button>}</div>
    {picking && <ResourcePicker label="Link a Library resource" autoFocus exclude={detail.resources.map(resource => resource.id)}
      onCancel={() => setPicking(false)}
      onPick={resourceId => link.mutate({ topicId: topic.id, resourceId, linked: true }, { onSuccess: () => setPicking(false) })} />}
    {detail.resources.length === 0
      ? <p className="muted">No resources linked. A resource can belong to many topics and projects without being copied.</p>
      : <ul className="learning-list">{detail.resources.map(resource => <li key={resource.id}>
        <span className="grow">
          <a href={href('library', resource.id)}>{resource.title}</a>
          <span className="small muted">{resource.contentType} · {resource.readingStatus.replace('_', ' ')}{resource.archived ? ' · archived' : ''}</span>
        </span>
        {resource.url && <Button onClick={() => { setOpenFailed(false); openExternal(resource.url!).catch(() => setOpenFailed(true)) }}>Open ↗</Button>}
        {editable && <Button aria-label={`Unlink ${resource.title}`} disabled={link.isPending}
          onClick={() => link.mutate({ topicId: topic.id, resourceId: resource.id, linked: false })}>Unlink</Button>}
      </li>)}</ul>}
    {openFailed && <p role="alert" className="small danger-text">That link couldn’t be opened.</p>}
    <WriteError error={link.error} />
  </section>
}

// ---- Notes ----

function NotesTab({ detail }: { detail: TopicDetail }) {
  const topic = detail.summary
  const editable = topic.archivedAt === null
  const [text, setText] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const capture = useLearningWrite(learningClient.captureNote, ['capture'])
  const link = useLearningWrite(learningClient.linkNote, ['capture'])
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!text.trim() || capture.isPending) return
    capture.mutate({ id, topicId: topic.id, text }, { onSuccess: () => { setText(''); setId(crypto.randomUUID()) } })
  }
  return <section className="card topic-panel" aria-labelledby="topic-notes">
    <h2 id="topic-notes">Notes</h2>
    {editable && <form className="topic-form" onSubmit={submit}>
      <label>New note
        <textarea rows={3} value={text} maxLength={limits.noteText} onChange={event => setText(event.target.value)} />
      </label>
      <div className="form-actions"><Button type="submit" disabled={!text.trim() || capture.isPending}>{capture.isPending ? 'Saving…' : 'Add note'}</Button></div>
    </form>}
    {detail.notes.length === 0 ? <p className="muted">No notes yet. Notes made here also appear in Notes.</p>
      : <ul className="learning-list">{detail.notes.map(note => <li key={note.id}>
        <span className="grow">
          <a href={href('notes', note.id)}>{note.title}</a>
          {note.excerpt && <span className="small muted">{note.excerpt.slice(0, 160)}</span>}
        </span>
        {editable && <Button aria-label={`Unlink note ${note.title}`} disabled={link.isPending}
          onClick={() => link.mutate({ topicId: topic.id, noteId: note.id, linked: false })}>Unlink</Button>}
      </li>)}</ul>}
    <WriteError error={capture.error ?? link.error} />
  </section>
}

// ---- Sessions ----

function SessionsTab({ detail }: { detail: TopicDetail }) {
  const finished = detail.sessions.filter(session => session.endedAt !== null)
  const editable = detail.summary.archivedAt === null
  return <section className="card topic-panel" aria-labelledby="topic-sessions">
    <h2 id="topic-sessions">Sessions</h2>
    <p className="small muted">{lastSessionLabel(detail.summary.lastSessionAt, Date.now())}</p>
    {finished.length === 0 ? <p className="muted">No finished sessions yet.</p>
      : <ul className="session-history">{finished.map(session => <li key={session.id}>
        <strong>{dayLabel(session.startedAt)} · {minutesLabel(session.minutes ?? 0)}
          {session.topicId !== detail.summary.id && <span className="muted"> · during {session.topicTitle}</span>}</strong>
        <SessionEntry session={session} editable={editable && session.topicId === detail.summary.id} />
      </li>)}</ul>}
  </section>
}

// ---- Knowledge board ----

function BoardTab({ topic }: { topic: TopicSummary }) {
  const [boardId] = useState(() => crypto.randomUUID())
  const create = useLearningWrite(learningClient.createBoard, ['boards'])
  return <section className="card topic-panel" aria-labelledby="topic-board">
    <h2 id="topic-board">Knowledge board</h2>
    {topic.boardId
      ? <>
        <p className="muted">A spatial canvas for this topic’s concepts, questions and resources.</p>
        <a className="button primary" href={href('boards', topic.boardId)}>Open knowledge board ↗</a>
      </>
      : <>
        <p className="muted">Map concepts, questions and resources on a board of their own. The board is kept with this topic.</p>
        {topic.archivedAt === null && <Button className="primary" disabled={create.isPending}
          onClick={() => create.mutate({ topicId: topic.id, boardId })}>{create.isPending ? 'Creating…' : 'Create knowledge board'}</Button>}
      </>}
    {create.error && <ErrorNotice error={create.error} />}
  </section>
}

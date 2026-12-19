// Owner: Agent K (M4). Ready-to-mount learning pieces for other workspaces,
// wired by the lead (see docs/handoff/M4_K_STATUS.md):
// - <ConvertToTopicButton item={item} /> in the Inbox conversion grid turns a
//   capture into a learning topic (a link or file also becomes a linked
//   Library resource); the capture is kept as provenance.
// - <ProjectTopics projectId={id} archived={archived} /> on a project page
//   lists linked topics and links or unlinks them without duplicates.
import { useState, type FormEvent } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import type { InboxItem } from '../capture/contracts'
import { Dialog } from '../home/Dialog'
import { learningClient } from './client'
import { limits, topicStates, type InboxTopicConversion, type TopicState } from './contracts'
import { Failed, StateChip, WriteError } from './parts'
import { useInboxTopic, useLearning, useLearningWrite, useProjectTopics } from './query'
import { stateLabels } from './rules'
import './learning.css'

/** Whether a capture can still become a topic. */
export const canConvertToTopic = (item: Pick<InboxItem, 'state' | 'conversion'>) =>
  item.state === 'inbox' && item.conversion === null

/** The suggested topic title: the first non-empty line of a standard capture. */
export function suggestedTitle(item: Pick<InboxItem, 'text' | 'url' | 'privacy'>): string {
  if (item.privacy === 'private') return ''
  const line = item.text?.split('\n').map(part => part.trim()).find(part => part !== '')
  return (line ?? item.url ?? '').slice(0, limits.title)
}

export function ConvertToTopicButton({ item, onConverted }: { item: InboxItem; onConverted?: (result: InboxTopicConversion) => void }) {
  const [open, setOpen] = useState(false)
  const [done, setDone] = useState<InboxTopicConversion>()
  return <>
    <Button disabled={!canConvertToTopic(item)} onClick={() => setOpen(true)}>Learning topic…</Button>
    {done?.topicId && <p role="status" className="small">Saved as a learning topic. <a href={href('learning', done.topicId)}>Open topic</a></p>}
    {open && <ConvertDialog item={item} onClose={() => setOpen(false)}
      onConverted={result => { setDone(result); setOpen(false); onConverted?.(result) }} />}
  </>
}

function ConvertDialog({ item, onClose, onConverted }: {
  item: InboxItem; onClose: () => void; onConverted: (result: InboxTopicConversion) => void
}) {
  // Kept for the dialog's life, so a retry after a lost reply returns the same topic.
  const [ids] = useState(() => ({ operationId: crypto.randomUUID(), topicId: crypto.randomUUID() }))
  const [title, setTitle] = useState(() => suggestedTitle(item))
  const [state, setState] = useState<TopicState>('curious')
  const convert = useLearningWrite(learningClient.convertInbox, ['capture', 'resources'])
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!title.trim() || convert.isPending) return
    convert.mutate({ itemId: item.id, ...ids, title: title.trim(), state }, { onSuccess: onConverted })
  }
  return <Dialog title="Save as a learning topic" onClose={onClose}>
    <form className="topic-form" onSubmit={submit}>
      <label>Topic name
        <input value={title} maxLength={limits.title} required autoFocus onChange={event => setTitle(event.target.value)} />
      </label>
      {item.privacy === 'private' && <p className="small muted">This capture is private, so its text stays in the Inbox. Name the topic yourself.</p>}
      <label>State
        <select value={state} onChange={event => setState(event.target.value as TopicState)}>
          {topicStates.filter(value => value !== 'completed').map(value => <option key={value} value={value}>{stateLabels[value]}</option>)}
        </select>
      </label>
      {(item.url || item.attachment) && <p className="small muted">The link or file is saved to the Library and linked to the topic.</p>}
      <WriteError error={convert.error} />
      <div className="form-actions home-dialog-actions">
        <Button onClick={onClose}>Cancel</Button>
        <button type="submit" className="button primary" disabled={!title.trim() || convert.isPending}>
          {convert.isPending ? 'Saving…' : 'Create topic'}
        </button>
      </div>
    </form>
  </Dialog>
}

export function ProjectTopics({ projectId, archived = false }: { projectId: string; archived?: boolean }) {
  const linked = useProjectTopics(projectId)
  const learning = useLearning()
  const link = useLearningWrite(learningClient.linkProject, ['projects'])
  const [choice, setChoice] = useState('')
  const mutate = (topicId: string, linkedNow: boolean) => link.mutate({ topicId, projectId, linked: linkedNow }, {
    onSuccess: () => setChoice(''),
  })
  if (!linked.data) return linked.error
    ? <Failed error={linked.error} retry={() => void linked.refetch()} />
    : <p role="status" className="muted small">Loading topics…</p>
  const options = learning.data?.topics.filter(topic => topic.archivedAt === null && !linked.data.some(ref => ref.id === topic.id)) ?? []
  return <section className="card project-panel-card topic-panel" aria-labelledby={`project-topics-${projectId}`}>
    <h2 id={`project-topics-${projectId}`}>Learning topics</h2>
    {linked.data.length === 0 ? <p className="muted small">No learning topics linked.</p>
      : <ul className="link-chips">{linked.data.map(topic => <li key={topic.id}>
        <a href={href('learning', topic.id)}>{topic.title}</a>
        <StateChip state={topic.state} />
        {!archived && <Button className="icon-button" aria-label={`Unlink ${topic.title}`} disabled={link.isPending}
          onClick={() => mutate(topic.id, false)}>×</Button>}
      </li>)}</ul>}
    {!archived && options.length > 0 && <form className="inline-add" onSubmit={event => { event.preventDefault(); if (choice) mutate(choice, true) }}>
      <select aria-label="Link a learning topic" value={choice} onChange={event => setChoice(event.target.value)}>
        <option value="">Choose a topic…</option>
        {options.map(topic => <option key={topic.id} value={topic.id}>{topic.title}</option>)}
      </select>
      <Button type="submit" disabled={!choice || link.isPending}>Link</Button>
    </form>}
    <WriteError error={link.error} />
  </section>
}

/** On a converted capture: which learning topic it became, with a link. */
export function TopicConversionInfo({ itemId }: { itemId: string }) {
  const topicId = useInboxTopic(itemId).data
  const learning = useLearning()
  if (!topicId) return null
  const topic = learning.data?.topics.find(entry => entry.id === topicId)
  return <p className="conversion-info">
    Turned into a learning topic.{' '}
    <a href={href('learning', topicId)}>{topic ? `Open “${topic.title}”` : 'Open the topic'}</a>
  </p>
}

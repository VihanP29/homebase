// Owner: Agent B. Detail inspector for one capture: preview, tags, privacy,
// conversion to task or note, archive and restore.
import { ConvertToTopicButton, TopicConversionInfo } from '../learning/wiring'
import { ConvertToShoppingButton, ShoppingConversionInfo } from '../shopping/InboxConversion'
import { ConvertToExploreButton, ExploreConversionInfo } from '../explore/InboxConversion'
import { useState, type FormEvent } from 'react'
import { Button } from '../../components/ui'
import { canConvertToResource, ConvertToResourceButton, ResourceConversionInfo } from '../resources/InboxConversion'
import { openExternal } from '../../lib/native'
import { href } from '../../app/routes'
import { AttachmentPreview } from '../capture/Attachments'
import type { CaptureError } from '../capture/client'
import type { InboxItem, ListDestination, Target } from '../capture/contracts'
import { parseTags } from '../capture/logic'
import { useArchiveItems, useConvert, useItemPrivacy, useTagItems } from '../capture/query'
import { CaptureTagAssistant } from './TagAssistant'
import { itemTitle, sourceLabels, stateLabels, urlHost } from './filters'

export function inboxMessage(error: CaptureError): string {
  if (error.code === 'conflict') return 'This capture changed elsewhere or was already converted. The latest version is loading.'
  if (error.field === 'listId') return 'That list is no longer available. Choose another list.'
  if (error.field === 'tags' || error.field === 'add') return 'Tags must be 1–60 characters without commas, at most 20 per capture.'
  if (error.code === 'not_found') return 'This capture no longer exists.'
  if (error.code === 'unavailable') return 'Homebase couldn’t reach its local database. Try again.'
  return 'That didn’t save. Try again.'
}

function ConversionInfo({ item }: { item: InboxItem }) {
  const conversion = item.conversion
  if (!conversion) return null
  const when = new Date(conversion.convertedAt).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
  const target = conversion.targetType === 'task' ? conversion.taskId : conversion.noteId
  return <p className="conversion-info">
    Converted to a {conversion.targetType} on {when}.{' '}
    {target
      ? <a href={href(conversion.targetType === 'task' ? 'tasks' : 'notes', target)}>Open {conversion.targetType}</a>
      : <span className="muted">That {conversion.targetType} was later deleted; this capture keeps the record.</span>}
  </p>
}

function ConvertSection({ item, lists }: { item: InboxItem; lists: ListDestination[] }) {
  const convert = useConvert()
  const [listId, setListId] = useState('')
  const [title, setTitle] = useState(() => itemTitle(item).slice(0, 500))
  // Stable until success so a retry returns the same target.
  const [operations] = useState(() => ({ task: crypto.randomUUID(), note: crypto.randomUUID() }))
  const list = listId || lists[0]?.id
  const run = (target: Target) => convert.mutate({
    target,
    ...(target === 'task' && list ? { listId: list } : {}),
    items: [{ itemId: item.id, operationId: operations[target], ...(title.trim() ? { title: title.trim() } : {}) }],
  })
  return <section className="inspector-section" aria-label="Convert">
    <h3 className="section-label">Convert to…</h3>
    <label className="stacked-field">Title<input value={title} maxLength={500} onChange={event => setTitle(event.target.value)} /></label>
    <label className="stacked-field">Task list
      <select value={list ?? ''} onChange={event => setListId(event.target.value)} disabled={lists.length === 0}>
        {lists.length === 0 && <option value="">Loading lists…</option>}
        {lists.map(option => <option key={option.id} value={option.id}>{option.areaName} · {option.name}</option>)}
      </select>
    </label>
    <div className="convert-grid">
      <Button disabled={convert.isPending} onClick={() => run('task')}><span aria-hidden="true">☑</span> Task</Button>
      <Button disabled={convert.isPending} onClick={() => run('note')}><span aria-hidden="true">✎</span> Note</Button>
      {canConvertToResource(item) && <ConvertToResourceButton item={item} />}
      <ConvertToExploreButton item={item} />
      <ConvertToShoppingButton key={item.id} item={item} />
      <ConvertToTopicButton item={item} />
    </div>
    {item.privacy === 'private' && <p className="muted small">Tasks don’t have a privacy setting yet, so a task’s title shows in task views and widgets. Notes keep this capture’s privacy.</p>}
    {convert.isPending && <p className="muted small" role="status">Converting…</p>}
    {convert.error && <p className="field-error" role="alert">{inboxMessage(convert.error)}</p>}
  </section>
}

function TagEditor({ item }: { item: InboxItem }) {
  const tag = useTagItems()
  const [draft, setDraft] = useState('')
  const revisioned = [{ id: item.id, expectedRevision: item.revision }]
  const add = (event: FormEvent) => {
    event.preventDefault()
    const names = parseTags(draft)
    if (names.length === 0 || tag.isPending) return
    tag.mutate({ items: revisioned, add: names, remove: [] }, { onSuccess: () => setDraft('') })
  }
  return <section className="inspector-section" aria-label="Tags">
    <h3 className="section-label">Tags</h3>
    <div className="tag-list">
      {item.tags.length === 0 && <span className="muted small">No tags yet.</span>}
      {item.tags.map(entry => <span key={entry.id} className="chip tag-chip">{entry.name}
        <button type="button" className="chip-remove" aria-label={`Remove tag ${entry.name}`} disabled={tag.isPending}
          onClick={() => tag.mutate({ items: revisioned, add: [], remove: [entry.id] })}>×</button></span>)}
    </div>
    <form className="tag-add" onSubmit={add}>
      <input aria-label="Add tags" placeholder="Add tags, comma separated" value={draft} maxLength={1300}
        onChange={event => { setDraft(event.target.value); tag.reset() }} />
      <Button type="submit" disabled={!draft.trim() || tag.isPending}>Add</Button>
    </form>
    <CaptureTagAssistant item={item} onChoose={name => setDraft(text => {
      const names = parseTags(text)
      return [...new Set([...names, name])].join(', ')
    })} />
    {tag.error && <p className="field-error" role="alert">{inboxMessage(tag.error)}</p>}
  </section>
}

export function InboxInspector({ item, lists, onClose }: { item: InboxItem; lists: ListDestination[]; onClose: () => void }) {
  const [revealed, setRevealed] = useState(item.privacy === 'standard')
  const archive = useArchiveItems()
  const privacy = useItemPrivacy()
  const [linkError, setLinkError] = useState(false)
  const hidden = item.privacy === 'private' && !revealed
  const captured = new Date(item.capturedAt).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
  const host = urlHost(item.url)
  const archived = item.state === 'archived'

  return <aside className="inspector card inbox-inspector" aria-label="Capture details">
    <div className="widget-header">
      <h2>{hidden ? 'Private capture' : itemTitle(item)}</h2>
      <Button aria-label="Close capture details" onClick={onClose}>Close</Button>
    </div>
    <p className="muted small">{sourceLabels[item.source]} · {captured} · {stateLabels[item.state]}</p>
    {hidden
      ? <div className="private-gate"><p className="muted">Content is hidden for this private capture.</p>
        <Button onClick={() => setRevealed(true)}>Show content</Button></div>
      : <section className="inspector-section capture-preview" aria-label="Preview">
        {item.attachment && <AttachmentPreview attachment={item.attachment} />}
        {item.text && <p className="capture-text">{item.text}</p>}
        {item.url && <div className="link-preview">
          <span className="muted small">{host}</span>
          <span className="link-url">{item.url}</span>
          <Button onClick={() => { setLinkError(false); openExternal(item.url!).catch(() => setLinkError(true)) }}>Open link ↗</Button>
          {linkError && <span className="field-error" role="alert">The link couldn’t be opened in your browser.</span>}
          <span className="muted small">Page details aren’t fetched; the link is saved as entered.</span>
        </div>}
      </section>}
    <TagEditor item={item} />
    <label className="check-row">
      <span>Private capture</span>
      <input type="checkbox" checked={item.privacy === 'private'} disabled={privacy.isPending}
        onChange={event => privacy.mutate({ id: item.id, expectedRevision: item.revision, privacy: event.currentTarget.checked ? 'private' : 'standard' })} />
    </label>
    {privacy.error && <p className="field-error" role="alert">{inboxMessage(privacy.error)}</p>}
    <ConversionInfo item={item} />
    {item.state !== 'inbox' && item.conversion === null && <ResourceConversionInfo itemId={item.id} />}
    {item.state !== 'inbox' && item.conversion === null && <ExploreConversionInfo itemId={item.id} />}
    {item.state !== 'inbox' && item.conversion === null && <TopicConversionInfo itemId={item.id} />}
    {item.state !== 'inbox' && item.conversion === null && <ShoppingConversionInfo itemId={item.id} />}
    {item.state === 'inbox' && <ConvertSection item={item} lists={lists} />}
    <div className="form-actions">
      <Button disabled={archive.isPending}
        onClick={() => archive.mutate({ items: [{ id: item.id, expectedRevision: item.revision }], archived: !archived })}>
        {archive.isPending ? 'Saving…' : archived ? 'Restore' : 'Archive'}
      </Button>
    </div>
    {archive.error && <p className="field-error" role="alert">{inboxMessage(archive.error)}</p>}
  </aside>
}

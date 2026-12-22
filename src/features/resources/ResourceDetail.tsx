// Owner: Agent J (M3). Resource inspector: open, edit title/URL/type/tags/
// notes, favorite, reading status, user-marked broken links, project links,
// archive and restore.
import { ResourceEnrichment } from '../library/ResourceEnrichment'
import { useState, type FormEvent } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { openExternal } from '../../lib/native'
import { captureClient } from '../capture/client'
import { useAttachmentUrl } from '../capture/query'
import { contentTypes, readingStatuses, type ContentType, type Library, type Resource } from './contracts'
import { formatDay, parseTags, projectName, resourceMessage, statusLabels, subtitle, typeLabels } from './logic'
import {
  useArchiveResource, useEditResource, useLinkProject, useRecordOpened, useResourceFlags, useUnlinkProject,
} from './query'

import { githubRepository } from './github'

type Draft = { title: string; url: string; contentType: ContentType; tags: string; notes: string }

const draftOf = (resource: Resource): Draft => ({
  title: resource.title, url: resource.url ?? '', contentType: resource.contentType,
  tags: resource.tags.map(tag => tag.name).join(', '), notes: resource.notes,
})

const sameDraft = (a: Draft, b: Draft) =>
  a.title === b.title && a.url === b.url && a.contentType === b.contentType && a.tags === b.tags && a.notes === b.notes

export function ResourceDetail({ resource, library, onClose }: { resource: Resource; library: Library; onClose: () => void }) {
  const [draft, setDraft] = useState(() => draftOf(resource))
  const [base, setBase] = useState(() => draftOf(resource))
  const edit = useEditResource()
  const flags = useResourceFlags()
  const archive = useArchiveResource()
  const opened = useRecordOpened()
  const [openError, setOpenError] = useState<string>()
  const archived = resource.archivedAt !== null
  const repository = githubRepository(resource.url)
  const dirty = !sameDraft(draft, base)
  // Another window saved while this draft was untouched: show the new values.
  const saved = draftOf(resource)
  if (!dirty && !sameDraft(saved, base)) { setBase(saved); setDraft(saved) }

  const set = <K extends keyof Draft>(key: K, value: Draft[K]) => setDraft(current => ({ ...current, [key]: value }))
  const save = (event: FormEvent) => {
    event.preventDefault()
    if (!dirty || edit.isPending) return
    edit.mutate({
      id: resource.id, expectedRevision: resource.revision, title: draft.title, notes: draft.notes,
      contentType: draft.contentType, tags: parseTags(draft.tags),
      ...(resource.kind === 'link' && draft.url.trim() !== resource.url ? { url: draft.url.trim() } : {}),
    }, { onSuccess: next => { const fresh = draftOf(next); setBase(fresh); setDraft(fresh) } })
  }
  const flag = (change: { favorite?: boolean; readingStatus?: Resource['readingStatus']; linkBroken?: boolean }) =>
    flags.mutate({ id: resource.id, expectedRevision: resource.revision, ...change })

  const open = async () => {
    setOpenError(undefined)
    try {
      if (resource.kind === 'link' && resource.url) {
        await openExternal(resource.url)
      } else if (resource.attachment) {
        // Managed files open as a downloaded copy; the stored file is never moved.
        const bytes = await captureClient.readAttachment(resource.attachment.id)
        const url = URL.createObjectURL(new Blob([bytes], { type: resource.attachment.mimeType }))
        const anchor = document.createElement('a')
        anchor.href = url
        anchor.download = resource.attachment.name
        anchor.click()
        setTimeout(() => URL.revokeObjectURL(url), 10_000)
      }
      opened.mutate(resource.id)
    } catch {
      setOpenError(resource.kind === 'link'
        ? 'Homebase couldn’t open the link in your browser. Copy it from the URL field instead.'
        : 'Homebase couldn’t read this file. It may be missing or damaged; restore a backup to recover it.')
    }
  }

  const preview = useAttachmentUrl(resource.attachment)
  const failure = edit.error ?? flags.error ?? archive.error

  return <aside className="card inspector resource-detail" aria-labelledby="resource-detail-title">
    <div className="resource-detail-head">
      <h2 id="resource-detail-title">{resource.title}</h2>
      <Button aria-label="Close resource" onClick={onClose}>✕</Button>
    </div>
    {preview.url && <img className="resource-preview" src={preview.url} alt={`Preview of ${resource.title}`} />}
    <p className="muted small resource-detail-meta">
      {typeLabels[resource.contentType]} · {subtitle(resource)}
      <br />Saved {formatDay(resource.createdAt)}
      {resource.lastOpenedAt !== null && <> · Opened {formatDay(resource.lastOpenedAt)}</>}
    </p>
    {archived && <p className="notice" role="status">Archived. Restore it to edit or link it.</p>}
    {resource.linkBrokenAt !== null && <p className="resource-broken" role="status">
      You marked this link as broken on {formatDay(resource.linkBrokenAt)}. Fix the URL or mark it as working.</p>}

    <div className="form-actions">
      <Button className="primary" onClick={() => void open()}>{resource.kind === 'link' ? 'Open link' : 'Save a copy'}</Button>
      <Button aria-pressed={resource.favorite} disabled={archived || flags.isPending}
        onClick={() => flag({ favorite: !resource.favorite })}>
        <span aria-hidden="true">{resource.favorite ? '★' : '☆'}</span> Favorite</Button>
      {resource.kind === 'link' && <Button disabled={archived || flags.isPending}
        onClick={() => flag({ linkBroken: resource.linkBrokenAt === null })}>
        {resource.linkBrokenAt === null ? 'Mark link broken' : 'Mark link working'}</Button>}
    </div>
    {repository && <section aria-label="GitHub repository links">
      <p className="muted small">{repository.label} · {repository.name}</p>
      <div className="form-actions">
        {([
          ['Repository', repository.root], ['Issues', repository.issues], ['Pull requests', repository.pulls],
        ] as const).map(([label, url]) => <Button key={label} onClick={() => {
          setOpenError(undefined)
          void openExternal(url).catch(() => setOpenError('Homebase couldn’t open GitHub in your browser.'))
        }}>{label} ↗</Button>)}
      </div>
    </section>}
    {openError && <p className="field-error" role="alert">{openError}</p>}

    <label className="resource-field">
      <span className="resource-field-label">Status</span>
      <select value={resource.readingStatus} disabled={archived || flags.isPending}
        onChange={event => flag({ readingStatus: event.target.value as Resource['readingStatus'] })}>
        {readingStatuses.map(status => <option key={status} value={status}>{statusLabels[status]}</option>)}
      </select>
    </label>

    <form className="resource-edit" onSubmit={save} aria-label="Edit resource">
      <label className="resource-field">
        <span className="resource-field-label">Title</span>
        <input value={draft.title} maxLength={300} disabled={archived} required
          onChange={event => set('title', event.target.value)} />
      </label>
      {resource.kind === 'link' && <label className="resource-field">
        <span className="resource-field-label">URL</span>
        <input type="url" value={draft.url} maxLength={2048} disabled={archived} required
          onChange={event => set('url', event.target.value)} />
      </label>}
      <label className="resource-field">
        <span className="resource-field-label">Type</span>
        <select value={draft.contentType} disabled={archived}
          onChange={event => set('contentType', event.target.value as ContentType)}>
          {contentTypes.map(type => <option key={type} value={type}>{typeLabels[type]}</option>)}
        </select>
      </label>
      <label className="resource-field">
        <span className="resource-field-label">Tags</span>
        <input value={draft.tags} disabled={archived} placeholder="Comma separated"
          onChange={event => set('tags', event.target.value)} />
      </label>
      <label className="resource-field">
        <span className="resource-field-label">Notes</span>
        <textarea rows={6} value={draft.notes} maxLength={20000} disabled={archived}
          placeholder="Why it matters, key points, where you left off…"
          onChange={event => set('notes', event.target.value)} />
      </label>
      {!archived && <div className="form-actions">
        <Button type="submit" className="primary" disabled={!dirty || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
        {dirty && <Button onClick={() => setDraft(base)}>Discard changes</Button>}
      </div>}
    </form>
    {failure && <p className="field-error" role="alert">{resourceMessage(failure)}</p>}

    <ProjectLinks resource={resource} library={library} />
    <ResourceEnrichment resource={resource} />

    {resource.sourceInboxItemId && <p className="muted small">
      From an <a href={href('inbox', resource.sourceInboxItemId)}>Inbox capture</a>.</p>}
    <div className="form-actions resource-detail-footer">
      <Button disabled={archive.isPending}
        onClick={() => archive.mutate({ id: resource.id, expectedRevision: resource.revision, archived: !archived })}>
        {archived ? 'Restore' : 'Archive'}</Button>
    </div>
  </aside>
}

function ProjectLinks({ resource, library }: { resource: Resource; library: Library }) {
  const link = useLinkProject()
  const unlink = useUnlinkProject()
  const [choice, setChoice] = useState('')
  const available = library.projects.filter(project => !project.archived && !resource.projectIds.includes(project.id))
  const archived = resource.archivedAt !== null
  const repository = githubRepository(resource.url)
  const failure = link.error ?? unlink.error

  return <section className="resource-projects" aria-labelledby="resource-projects-label">
    <h3 id="resource-projects-label" className="resource-field-label">Projects</h3>
    {resource.projectIds.length === 0
      ? <p className="muted small">Not linked to a project.</p>
      : <ul className="resource-project-chips">
        {resource.projectIds.map(id => <li key={id} className="chip resource-project-chip">
          <a href={href('projects', id)}>{projectName(library, id)}</a>
          <button type="button" className="resource-chip-remove" aria-label={`Unlink from ${projectName(library, id)}`}
            disabled={unlink.isPending} onClick={() => unlink.mutate({ resourceId: resource.id, projectId: id })}>×</button>
        </li>)}
      </ul>}
    {!archived && (library.projects.length === 0
      ? <p className="muted small">Create a project to link this resource to it.</p>
      : available.length > 0 && <form className="resource-add-row" aria-label="Link to a project" onSubmit={event => {
        event.preventDefault()
        if (choice) link.mutate({ resourceId: resource.id, projectId: choice }, { onSuccess: () => setChoice('') })
      }}>
        <label className="resource-hidden-label" htmlFor={`link-${resource.id}`}>Project</label>
        <select id={`link-${resource.id}`} value={choice} onChange={event => setChoice(event.target.value)}>
          <option value="">Choose a project…</option>
          {available.map(project => <option key={project.id} value={project.id}>{project.name}</option>)}
        </select>
        <Button type="submit" disabled={!choice || link.isPending}>Link</Button>
      </form>)}
    {failure && <p className="field-error" role="alert">{resourceMessage(failure)}</p>}
  </section>
}

// Owner: Agent N (M4). One collection at `#library/collection/<id>`: rename,
// describe, archive or restore, and an ordered list of its resources with
// keyboard-friendly reordering, removal and adding through the shared
// ResourcePicker. Resources stay canonical: removing one from a collection
// never deletes it.
import { useState, type FormEvent } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { Resource } from '../resources/contracts'
import { iconFor, subtitle, typeLabels } from '../resources/logic'
import { useLibrary } from '../resources/query'
import { ResourcePicker } from '../resources/ResourcePicker'
import { libraryLimits, type Collection, type Overview } from './contracts'
import { countLabel, LibraryCollections } from './LibraryCollections'
import { detailsFor, formatMinutes, libraryMessage, moveItem, resourceHref } from './logic'
import {
  useAddToCollection, useArchiveCollection, useEditCollection, useLibraryOverview, useRemoveFromCollection,
  useReorderCollection,
} from './query'
import './library.css'

export function CollectionView({ collectionId }: { collectionId: string | null }) {
  const overview = useLibraryOverview()
  const library = useLibrary()
  const collection = overview.data?.collections.find(candidate => candidate.id === collectionId)
  const error = overview.error ?? library.error

  return <div className="page-column wide collection-view">
    <nav className="muted small collection-breadcrumb" aria-label="Breadcrumb">
      <a href="#library">Library</a> <span aria-hidden="true">/</span> {collection?.title ?? 'Collection'}
    </nav>
    {!overview.data || !library.data ? error
      ? <ErrorNotice error={error}><Button onClick={() => { void overview.refetch(); void library.refetch() }}>Retry</Button></ErrorNotice>
      : <p role="status">Loading collection…</p>
      : !collection
        ? <Card className="empty-state">
          <p className="muted">This collection no longer exists.</p>
          <a href="#library">Back to the Library</a>
        </Card>
        : <CollectionBody key={collection.id} collection={collection} overview={overview.data} resources={library.data.resources} />}
    {overview.data && <LibraryCollections activeId={collectionId} />}
  </div>
}

function CollectionBody({ collection, overview, resources }: { collection: Collection; overview: Overview; resources: Resource[] }) {
  const [editing, setEditing] = useState(false)
  const [adding, setAdding] = useState(false)
  const archive = useArchiveCollection()
  const add = useAddToCollection()
  const remove = useRemoveFromCollection()
  const reorder = useReorderCollection()
  const archived = collection.archivedAt !== null
  const byId = new Map(resources.map(resource => [resource.id, resource]))
  const members = collection.resourceIds.flatMap(id => byId.get(id) ?? [])
  const failure = archive.error ?? add.error ?? remove.error ?? reorder.error
  const move = (index: number, delta: number) => {
    if (reorder.isPending) return
    reorder.mutate({ collectionId: collection.id, resourceIds: moveItem(collection.resourceIds, index, delta) })
  }

  return <>
    <header className="page-header library-header">
      <div>
        <h1 tabIndex={-1}>{collection.title}</h1>
        {collection.description && <p className="muted">{collection.description}</p>}
        <p className="muted small">{countLabel(collection)}</p>
      </div>
      <div className="form-actions">
        {!archived && <Button aria-expanded={editing} onClick={() => setEditing(value => !value)}>{editing ? 'Close' : 'Rename'}</Button>}
        {!archived && <Button className="primary" aria-expanded={adding} onClick={() => setAdding(value => !value)}>
          {adding ? 'Close' : '+ Add resource'}</Button>}
        <Button disabled={archive.isPending}
          onClick={() => archive.mutate({ id: collection.id, expectedRevision: collection.revision, archived: !archived })}>
          {archived ? 'Restore' : 'Archive'}</Button>
      </div>
    </header>
    {archived && <p className="notice" role="status">Archived. Restore it to change its resources. Its resources stay in the Library.</p>}
    {editing && !archived && <Card className="library-add"><CollectionEditForm collection={collection} onDone={() => setEditing(false)} /></Card>}
    {adding && !archived && <Card className="library-add">
      <ResourcePicker label="Add a resource to this collection" autoFocus exclude={collection.resourceIds}
        onCancel={() => setAdding(false)}
        onPick={resourceId => add.mutate({ collectionId: collection.id, resourceId })} />
    </Card>}
    {failure && <p className="field-error" role="alert">{libraryMessage(failure)}</p>}
    {members.length === 0
      ? <Card className="empty-state">
        <p className="muted">{archived ? 'This archived collection is empty.' : 'This collection is empty. Add resources from your Library or a new link or file.'}</p>
        {!archived && !adding && <Button className="primary" onClick={() => setAdding(true)}>Add a resource</Button>}
      </Card>
      : <ol className="resource-list collection-members" aria-label={`Resources in ${collection.title}`}>
        {members.map((resource, index) => {
          const details = detailsFor(overview, resource.id)
          return <li key={resource.id} className="resource-row">
            <span className={`resource-icon type-${resource.contentType}`} aria-hidden="true">{iconFor(resource.contentType)}</span>
            <span className="resource-row-main">
              <a className="resource-row-title" href={resourceHref(resource.id)}>{resource.title}</a>
              <span className="muted small resource-row-sub">{subtitle(resource)}</span>
            </span>
            <span className="task-meta">
              {resource.archivedAt !== null && <span className="chip">Archived</span>}
              {details?.estimatedMinutes != null && <span className="chip">{formatMinutes(details.estimatedMinutes)}</span>}
              {details?.resumePosition && <span className="chip">At {details.resumePosition}</span>}
              <span className={`chip resource-type-chip type-${resource.contentType}`}>{typeLabels[resource.contentType]}</span>
            </span>
            {!archived && <span className="collection-row-actions">
              <button type="button" className="library-icon-button" aria-label={`Move ${resource.title} up`}
                disabled={index === 0 || reorder.isPending} onClick={() => move(collection.resourceIds.indexOf(resource.id), -1)}>↑</button>
              <button type="button" className="library-icon-button" aria-label={`Move ${resource.title} down`}
                disabled={index === members.length - 1 || reorder.isPending}
                onClick={() => move(collection.resourceIds.indexOf(resource.id), 1)}>↓</button>
              <button type="button" className="library-icon-button" aria-label={`Remove ${resource.title} from ${collection.title}`}
                disabled={remove.isPending} onClick={() => remove.mutate({ collectionId: collection.id, resourceId: resource.id })}>×</button>
            </span>}
          </li>
        })}
      </ol>}
  </>
}

function CollectionEditForm({ collection, onDone }: { collection: Collection; onDone: () => void }) {
  const edit = useEditCollection()
  const [title, setTitle] = useState(collection.title)
  const [description, setDescription] = useState(collection.description)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!title.trim() || edit.isPending) return
    edit.mutate({ id: collection.id, expectedRevision: collection.revision, title, description }, { onSuccess: onDone })
  }
  return <form className="library-inline-form" aria-label="Edit collection" onSubmit={submit}>
    <label className="resource-field">
      <span className="resource-field-label">Title</span>
      <input value={title} maxLength={libraryLimits.collectionTitleChars} required autoFocus
        onChange={event => setTitle(event.target.value)} />
    </label>
    <label className="resource-field">
      <span className="resource-field-label">Description</span>
      <textarea rows={3} value={description} maxLength={libraryLimits.collectionDescriptionChars}
        onChange={event => setDescription(event.target.value)} />
    </label>
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={!title.trim() || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
      <Button onClick={onDone}>Cancel</Button>
    </div>
    {edit.error && <p className="field-error" role="alert">{libraryMessage(edit.error)}</p>}
  </form>
}

// Owner: Agent N (M4). Collections strip for the Library page: open, create,
// reorder (Move earlier/later buttons, so it works from the keyboard) and
// restore archived collections. Each opens at `#library/collection/<id>`.
import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { libraryLimits, type Collection } from './contracts'
import { activeCollections, archivedCollections, collectionHref, libraryMessage, moveItem } from './logic'
import { useArchiveCollection, useCreateCollection, useLibraryOverview, useReorderCollections } from './query'
import './library.css'

export function LibraryCollections({ activeId = null }: { activeId?: string | null }) {
  const overview = useLibraryOverview()
  const reorder = useReorderCollections()
  const restore = useArchiveCollection()
  const [creating, setCreating] = useState(false)
  const [showArchived, setShowArchived] = useState(false)
  const active = activeCollections(overview.data)
  const archived = archivedCollections(overview.data)
  const move = (index: number, delta: number) => {
    if (reorder.isPending) return
    reorder.mutate(moveItem(active, index, delta).map(collection => collection.id))
  }
  const failure = reorder.error ?? restore.error

  return <section className="library-collections" aria-labelledby="library-collections-title">
    <div className="library-collections-head">
      <h2 id="library-collections-title" className="library-section-title">Collections</h2>
      <Button aria-expanded={creating} onClick={() => setCreating(value => !value)}>
        {creating ? 'Close' : '+ New collection'}</Button>
    </div>
    {creating && <NewCollectionForm autoFocus onDone={() => setCreating(false)} />}
    {!overview.data ? overview.error
      ? <ErrorNotice error={overview.error}><Button onClick={() => void overview.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading collections…</p>
      : active.length === 0
        ? !creating && <p className="muted small">No collections yet. Group related resources, like a reading list or a course, into a collection.</p>
        : <ul className="collection-strip" aria-label="Collections">
          {active.map((collection, index) => <li key={collection.id}
            className={`collection-tile${collection.id === activeId ? ' selected' : ''}`}>
            <a href={collectionHref(collection.id)} aria-current={collection.id === activeId ? 'page' : undefined}>
              <span className="collection-tile-title">{collection.title}</span>
              <span className="muted small">{countLabel(collection)}</span>
            </a>
            {active.length > 1 && <span className="collection-tile-move">
              <button type="button" className="library-icon-button" aria-label={`Move ${collection.title} earlier`}
                disabled={index === 0 || reorder.isPending} onClick={() => move(index, -1)}>←</button>
              <button type="button" className="library-icon-button" aria-label={`Move ${collection.title} later`}
                disabled={index === active.length - 1 || reorder.isPending} onClick={() => move(index, 1)}>→</button>
            </span>}
          </li>)}
        </ul>}
    {archived.length > 0 && <div className="library-archived-collections">
      <Button aria-expanded={showArchived} onClick={() => setShowArchived(value => !value)}>
        Archived collections <span className="muted">{archived.length}</span></Button>
      {showArchived && <ul className="library-plain-list" aria-label="Archived collections">
        {archived.map(collection => <li key={collection.id}>
          <a href={collectionHref(collection.id)}>{collection.title}</a>
          <span className="muted small"> {countLabel(collection)}</span>
          <Button disabled={restore.isPending}
            onClick={() => restore.mutate({ id: collection.id, expectedRevision: collection.revision, archived: false })}>
            Restore</Button>
        </li>)}
      </ul>}
    </div>}
    {failure && <p className="field-error" role="alert">{libraryMessage(failure)}</p>}
  </section>
}

export const countLabel = (collection: Collection) =>
  `${collection.resourceIds.length} resource${collection.resourceIds.length === 1 ? '' : 's'}`

export function NewCollectionForm({ onDone, onCreated, autoFocus = false }: {
  onDone?: () => void; onCreated?: (collection: Collection) => void; autoFocus?: boolean
}) {
  const create = useCreateCollection()
  const [title, setTitle] = useState('')
  const [description, setDescription] = useState('')
  // One id per attempt, so a retry after a lost reply returns the same collection.
  const [id, setId] = useState(() => crypto.randomUUID())
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!title.trim() || create.isPending) return
    create.mutate({ id, title: title.trim(), description: description.trim() }, {
      onSuccess: collection => {
        setTitle(''); setDescription(''); setId(crypto.randomUUID())
        onCreated?.(collection)
        onDone?.()
      },
    })
  }
  return <form className="library-inline-form" aria-label="New collection" onSubmit={submit}>
    <label className="resource-field">
      <span className="resource-field-label">Title</span>
      <input value={title} maxLength={libraryLimits.collectionTitleChars} required autoFocus={autoFocus}
        placeholder="Database internals" onChange={event => { setTitle(event.target.value); setId(crypto.randomUUID()) }} />
    </label>
    <label className="resource-field">
      <span className="resource-field-label">Description (optional)</span>
      <input value={description} maxLength={libraryLimits.collectionDescriptionChars}
        onChange={event => { setDescription(event.target.value); setId(crypto.randomUUID()) }} />
    </label>
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={!title.trim() || create.isPending}>
        {create.isPending ? 'Creating…' : 'Create collection'}</Button>
      {onDone && <Button onClick={onDone}>Cancel</Button>}
    </div>
    {create.error && <p className="field-error" role="alert">{libraryMessage(create.error)}</p>}
  </form>
}

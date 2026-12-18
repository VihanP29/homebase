// Owner: Agent N (M4). Body for a board's `collection` card: title, size and
// the first resources, read from the same collection and resource rows as
// the Library. The board owns the card frame, position and selection.
import { useLibrary } from '../resources/query'
import { iconFor } from '../resources/logic'
import { countLabel } from './LibraryCollections'
import { collectionHref, resourceHref } from './logic'
import { useLibraryOverview } from './query'
import './library.css'

export function CollectionCardBody({ collectionId, preview = 3 }: { collectionId: string | null; preview?: number }) {
  const overview = useLibraryOverview()
  const library = useLibrary()
  if (!overview.data || !library.data) return overview.error || library.error
    ? <p className="muted small" role="alert">Couldn’t load this collection.</p>
    : <p className="muted small" role="status">Loading collection…</p>
  const collection = overview.data.collections.find(candidate => candidate.id === collectionId)
  if (!collection) return <p className="muted small">This collection was deleted.</p>
  const byId = new Map(library.data.resources.map(resource => [resource.id, resource]))
  const first = collection.resourceIds.slice(0, preview).flatMap(id => byId.get(id) ?? [])
  return <div className="collection-card">
    <a className="collection-card-title" href={collectionHref(collection.id)}>
      <span aria-hidden="true">▤</span> {collection.title}</a>
    <span className="muted small">{countLabel(collection)}{collection.archivedAt !== null && ' · archived'}</span>
    {first.length > 0 && <ul className="library-plain-list">
      {first.map(resource => <li key={resource.id}>
        <span aria-hidden="true">{iconFor(resource.contentType)}</span> <a href={resourceHref(resource.id)}>{resource.title}</a>
      </li>)}
    </ul>}
  </div>
}

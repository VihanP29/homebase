// Owner: Agent N (M4). Resources a note refers to, for the note editor or
// inspector: list them, open them in the Library, add one through the shared
// ResourcePicker and remove a reference. The resource itself is never copied.
import { useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { subtitle } from '../resources/logic'
import { useLibrary } from '../resources/query'
import { ResourcePicker } from '../resources/ResourcePicker'
import { libraryMessage, resourceHref, resourceIdsForNote } from './logic'
import { useLibraryOverview, useLinkNote, useUnlinkNote } from './query'
import './library.css'

export function NoteResources({ noteId, readOnly = false }: { noteId: string; readOnly?: boolean }) {
  const overview = useLibraryOverview()
  const library = useLibrary()
  const link = useLinkNote()
  const unlink = useUnlinkNote()
  const [adding, setAdding] = useState(false)
  if (!overview.data || !library.data) {
    const error = overview.error ?? library.error
    return error
      ? <ErrorNotice error={error}><Button onClick={() => { void overview.refetch(); void library.refetch() }}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading referenced resources…</p>
  }
  const ids = resourceIdsForNote(overview.data, noteId)
  const byId = new Map(library.data.resources.map(resource => [resource.id, resource]))
  const resources = ids.flatMap(id => byId.get(id) ?? [])
  const failure = link.error ?? unlink.error
  return <section className="library-block" aria-labelledby={`note-resources-${noteId}`}>
    <h3 id={`note-resources-${noteId}`} className="resource-field-label">Resources</h3>
    {resources.length === 0 ? <p className="muted small">This note doesn’t reference any resources.</p>
      : <ul className="library-plain-list">
        {resources.map(resource => <li key={resource.id}>
          <a href={resourceHref(resource.id)}>{resource.title}</a>
          <span className="muted small"> · {subtitle(resource)}</span>
          {!readOnly && <button type="button" className="resource-chip-remove" aria-label={`Remove reference to ${resource.title}`}
            disabled={unlink.isPending} onClick={() => unlink.mutate({ noteId, resourceId: resource.id })}>×</button>}
        </li>)}
      </ul>}
    {!readOnly && (adding
      ? <ResourcePicker label="Reference a resource" autoFocus exclude={ids} onCancel={() => setAdding(false)}
        onPick={resourceId => link.mutate({ noteId, resourceId }, { onSuccess: () => setAdding(false) })} />
      : <Button onClick={() => setAdding(true)}>+ Reference a resource</Button>)}
    {failure && <p className="field-error" role="alert">{libraryMessage(failure)}</p>}
  </section>
}

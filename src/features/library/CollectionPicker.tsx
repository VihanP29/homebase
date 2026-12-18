// Owner: Agent N (M4). Reusable collection picker for boards (and any other
// surface that places a collection): search active collections or create
// one, and get back its id. Keyboard: type to search, ↑/↓ to move, Enter to
// pick, Escape to clear or cancel.
import { useId, useState, type KeyboardEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Collection } from './contracts'
import { countLabel, NewCollectionForm } from './LibraryCollections'
import { collectionResults } from './logic'
import { useLibraryOverview } from './query'
import './library.css'

export type CollectionPickerProps = {
  onPick: (collectionId: string, collection: Collection) => void
  /** Collections already placed, hidden from the results. */
  exclude?: readonly string[]
  label?: string
  autoFocus?: boolean
  onCancel?: () => void
}

export function CollectionPicker({ onPick, exclude = [], label = 'Find a collection', autoFocus = false, onCancel }: CollectionPickerProps) {
  const overview = useLibraryOverview()
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(0)
  const [creating, setCreating] = useState(false)
  const id = useId()
  const results = overview.data ? collectionResults(overview.data.collections, query, exclude) : []
  const current = Math.min(active, Math.max(results.length - 1, 0))
  const pick = (collection: Collection) => onPick(collection.id, collection)
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown') { event.preventDefault(); setActive(Math.min(current + 1, results.length - 1)) }
    else if (event.key === 'ArrowUp') { event.preventDefault(); setActive(Math.max(current - 1, 0)) }
    else if (event.key === 'Enter' && results[current]) { event.preventDefault(); pick(results[current]) }
    else if (event.key === 'Escape') {
      if (query) { event.preventDefault(); setQuery('') } else onCancel?.()
    }
  }

  return <div className="resource-picker collection-picker">
    <label className="resource-field-label" htmlFor={`${id}-search`}>{label}</label>
    <input id={`${id}-search`} type="search" role="combobox" autoComplete="off" autoFocus={autoFocus}
      placeholder="Search collections" value={query}
      aria-expanded={results.length > 0} aria-controls={`${id}-results`}
      aria-activedescendant={results[current] ? `${id}-option-${results[current].id}` : undefined}
      onChange={event => { setQuery(event.target.value); setActive(0) }} onKeyDown={onKeyDown} />
    {!overview.data ? overview.error
      ? <ErrorNotice error={overview.error}><Button onClick={() => void overview.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading collections…</p>
      : results.length === 0
        ? <p className="muted small" role="status">
          {query ? 'No matching collections. Create one below.' : 'No collections to place yet. Create one below.'}</p>
        : <ul id={`${id}-results`} role="listbox" className="resource-picker-results" aria-label="Matching collections">
          {results.map((collection, index) => <li key={collection.id} id={`${id}-option-${collection.id}`} role="option"
            aria-selected={index === current} className={index === current ? 'active' : undefined}
            onMouseEnter={() => setActive(index)} onMouseDown={event => event.preventDefault()}
            onClick={() => pick(collection)}>
            <span className="resource-picker-title">{collection.title}</span>
            <span className="muted small">{countLabel(collection)}{collection.description && ` · ${collection.description}`}</span>
          </li>)}
        </ul>}
    <div className="resource-picker-footer">
      <Button aria-expanded={creating} onClick={() => setCreating(value => !value)}>
        {creating ? 'Hide new collection' : '+ New collection'}</Button>
      {onCancel && <Button onClick={onCancel}>Cancel</Button>}
    </div>
    {creating && <NewCollectionForm onCreated={pick} />}
  </div>
}

// Owner: Agent J (M3). Reusable resource picker for projects and boards:
// search existing Library resources, or add one from a link or file, and get
// back the canonical resource id. Keyboard: type to search, ↑/↓ to move,
// Enter to pick, Escape to clear.
import { useId, useState, type KeyboardEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { AddResource } from './AddResource'
import type { CreateResult, Resource } from './contracts'
import { pickerResults, subtitle, typeLabels } from './logic'
import { useLibrary } from './query'
import './resources.css'

export type ResourcePickerProps = {
  /** Called with the picked or newly added resource. */
  onPick: (resourceId: string, resource: Resource) => void
  /** Resources already linked or placed, hidden from the results. */
  exclude?: readonly string[]
  /** New resources are linked to this project in the same transaction. */
  projectId?: string
  label?: string
  autoFocus?: boolean
  onCancel?: () => void
}

export function ResourcePicker({ onPick, exclude = [], projectId, label = 'Find a resource', autoFocus = false, onCancel }: ResourcePickerProps) {
  const library = useLibrary()
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(0)
  const [adding, setAdding] = useState(false)
  const id = useId()
  const results = library.data ? pickerResults(library.data.resources, query, exclude) : []
  const current = Math.min(active, Math.max(results.length - 1, 0))

  const pick = (resource: Resource) => onPick(resource.id, resource)
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown') { event.preventDefault(); setActive(Math.min(current + 1, results.length - 1)) }
    else if (event.key === 'ArrowUp') { event.preventDefault(); setActive(Math.max(current - 1, 0)) }
    else if (event.key === 'Enter' && results[current]) { event.preventDefault(); pick(results[current]) }
    else if (event.key === 'Escape') {
      if (query) { event.preventDefault(); setQuery('') } else onCancel?.()
    }
  }
  const created = (result: CreateResult) => {
    if (result.resource.archivedAt === null) pick(result.resource)
  }

  return <div className="resource-picker">
    <label className="resource-field-label" htmlFor={`${id}-search`}>{label}</label>
    <input id={`${id}-search`} type="search" role="combobox" autoComplete="off" autoFocus={autoFocus}
      placeholder="Search by title, site, tag or notes" value={query}
      aria-expanded={results.length > 0} aria-controls={`${id}-results`}
      aria-activedescendant={results[current] ? `${id}-option-${results[current].id}` : undefined}
      onChange={event => { setQuery(event.target.value); setActive(0) }} onKeyDown={onKeyDown} />
    {!library.data ? library.error
      ? <ErrorNotice error={library.error}><Button onClick={() => void library.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted small" role="status">Loading resources…</p>
      : results.length === 0
        ? <p className="muted small" role="status">
          {query ? 'No matching resources. Add it below.' : 'Your Library is empty. Add a link or file below.'}</p>
        : <ul id={`${id}-results`} role="listbox" className="resource-picker-results" aria-label="Matching resources">
          {results.map((resource, index) => <li key={resource.id} id={`${id}-option-${resource.id}`} role="option"
            aria-selected={index === current} className={index === current ? 'active' : undefined}
            onMouseEnter={() => setActive(index)} onMouseDown={event => event.preventDefault()}
            onClick={() => pick(resource)}>
            <span className="resource-picker-title">{resource.title}</span>
            <span className="muted small">{typeLabels[resource.contentType]} · {subtitle(resource)}</span>
          </li>)}
        </ul>}
    <div className="resource-picker-footer">
      <Button aria-expanded={adding} onClick={() => setAdding(value => !value)}>
        {adding ? 'Hide new resource' : '+ New link or file'}</Button>
      {onCancel && <Button onClick={onCancel}>Cancel</Button>}
    </div>
    {adding && <AddResource compact projectId={projectId} onCreated={created} />}
  </div>
}

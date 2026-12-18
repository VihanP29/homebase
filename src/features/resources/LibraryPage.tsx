// Owner: Agent J (M3). Basic Library: every canonical resource with type tabs,
// search, project/favorite/status filters, sorting and an inspector.
// `#library/<resourceId>` opens a resource.
import { CollectionView } from '../library/CollectionView'
import { ContinueShelf, ResourceRowMeta } from '../library/ContinueShelf'
import { LibraryCollections } from '../library/LibraryCollections'
import { collectionIdFrom, isCollectionParam } from '../library/logic'
import { useMemo, useState } from 'react'
import { navigate, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { AddResource } from './AddResource'
import { readingStatuses, type ReadingStatus, type Resource } from './contracts'
import {
  activeFilterCount, defaultFilter, filterResources, formatDay, groupCounts, iconFor, statusLabels, subtitle,
  typeGroups, typeLabels, type LibraryFilter, type LibrarySort,
} from './logic'
import { useLibrary } from './query'
import { ResourceDetail } from './ResourceDetail'
import './resources.css'

/** `#library/collection/<id>` opens a collection (Agent N); anything else is the Library. */
export default function LibraryPage() {
  const { param } = useLocation()
  return isCollectionParam(param) ? <CollectionView collectionId={collectionIdFrom(param)} /> : <LibraryWorkspace />
}

function LibraryWorkspace() {
  const query = useLibrary()
  const { param } = useLocation()
  const [filter, setFilter] = useState<LibraryFilter>(defaultFilter)
  const [adding, setAdding] = useState(false)
  const library = query.data
  const resources = library?.resources
  const visible = useMemo(() => resources ? filterResources(resources, filter) : [], [resources, filter])
  const counts = useMemo(() => resources ? groupCounts(resources, filter) : null, [resources, filter])
  const archivedCount = resources?.filter(resource => resource.archivedAt !== null).length ?? 0
  const active = resources?.find(resource => resource.id === param)
  const update = (patch: Partial<LibraryFilter>) => setFilter(current => ({ ...current, ...patch }))
  const filtersOn = activeFilterCount(filter) > 0 || filter.query.trim() !== ''

  return <div className={`tasks-layout library-layout${active && library ? ' with-inspector' : ''}`}>
    <div className="page-column wide">
      <header className="page-header library-header">
        <h1 tabIndex={-1}>Library</h1>
        <Button className="primary" aria-expanded={adding} onClick={() => setAdding(value => !value)}>
          {adding ? 'Close' : '+ Add'}</Button>
      </header>
      {adding && <Card className="library-add">
        <AddResource autoFocus onCreated={result => navigate('library', result.resource.id)} />
      </Card>}
      <ContinueShelf />
      <LibraryCollections />

      <nav className="library-tabs" aria-label="Resource types">
        {typeGroups.map(group => <Button key={group.id} aria-pressed={filter.group === group.id}
          onClick={() => update({ group: group.id })}>
          {group.label}{counts && <span className="muted"> {counts[group.id]}</span>}
        </Button>)}
      </nav>

      <div className="library-filters" role="search">
        <label className="resource-hidden-label" htmlFor="library-search">Search library</label>
        <input id="library-search" type="search" placeholder="Search library…" value={filter.query}
          onChange={event => update({ query: event.target.value })} />
        <label className="library-filter">
          <span className="resource-hidden-label">Project</span>
          <select aria-label="Project" value={filter.projectId ?? ''} onChange={event => update({ projectId: event.target.value || null })}>
            <option value="">All projects</option>
            {library?.projects.map(project => <option key={project.id} value={project.id}>
              {project.name}{project.archived ? ' (archived)' : ''}</option>)}
          </select>
        </label>
        <label className="library-filter">
          <span className="resource-hidden-label">Status</span>
          <select aria-label="Status" value={filter.status}
            onChange={event => update({ status: event.target.value as ReadingStatus | 'any' })}>
            <option value="any">Any status</option>
            {readingStatuses.map(status => <option key={status} value={status}>{statusLabels[status]}</option>)}
          </select>
        </label>
        <Button aria-pressed={filter.favorites} onClick={() => update({ favorites: !filter.favorites })}>
          <span aria-hidden="true">★</span> Favorites</Button>
        <label className="library-filter">
          <span className="resource-hidden-label">Sort</span>
          <select aria-label="Sort" value={filter.sort} onChange={event => update({ sort: event.target.value as LibrarySort })}>
            <option value="recent">Sort: Recent</option>
            <option value="opened">Sort: Last opened</option>
            <option value="title">Sort: Title</option>
          </select>
        </label>
        <Button aria-pressed={filter.archived} onClick={() => update({ archived: !filter.archived })}>
          Archived <span className="muted">{archivedCount}</span></Button>
        {filtersOn && <Button onClick={() => setFilter({ ...defaultFilter, group: filter.group, archived: filter.archived, sort: filter.sort })}>
          Clear filters</Button>}
      </div>

      {!library ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading library…</p>
        : visible.length === 0
          ? <Card className="empty-state"><p className="muted">{emptyMessage(library.resources.length, filter, filtersOn)}</p>
            {library.resources.length === 0 && !adding && <Button className="primary" onClick={() => setAdding(true)}>Add a link or file</Button>}
          </Card>
          : <ul className="resource-list" aria-label="Resources">
            {visible.map(resource => <ResourceRow key={resource.id} resource={resource} selected={resource.id === param} />)}
          </ul>}
      {param && library && !active && <p className="notice" role="alert">That resource no longer exists.</p>}
    </div>
    {active && library && <ResourceDetail key={active.id} resource={active} library={library} onClose={() => navigate('library')} />}
  </div>
}

function emptyMessage(total: number, filter: LibraryFilter, filtersOn: boolean): string {
  if (total === 0) return 'Your Library is empty. Add a link or file, or convert an Inbox capture into a resource.'
  if (filter.archived && !filtersOn) return 'No archived resources.'
  return 'No resources match these filters.'
}

function ResourceRow({ resource, selected }: { resource: Resource; selected: boolean }) {
  const when = resource.lastOpenedAt !== null ? `Opened ${formatDay(resource.lastOpenedAt)}` : `Saved ${formatDay(resource.createdAt)}`
  return <li className={`resource-row${selected ? ' selected' : ''}`}>
    <span className={`resource-icon type-${resource.contentType}`} aria-hidden="true">{iconFor(resource.contentType)}</span>
    <span className="resource-row-main">
      <button type="button" className="resource-row-title" aria-current={selected ? 'true' : undefined}
        onClick={() => navigate('library', resource.id)}>{resource.title}</button>
      <span className="muted small resource-row-sub">{subtitle(resource)} · {when}</span>
    </span>
    <span className="task-meta">
      <ResourceRowMeta resourceId={resource.id} />
      {resource.favorite && <span className="resource-star" title="Favorite"><span aria-hidden="true">★</span>
        <span className="resource-hidden-label">Favorite</span></span>}
      {resource.linkBrokenAt !== null && <span className="chip resource-broken-chip">Broken link</span>}
      {resource.readingStatus !== 'unread' && <span className="chip">{statusLabels[resource.readingStatus]}</span>}
      {resource.projectIds.length > 0 && <span className="chip">{resource.projectIds.length} project{resource.projectIds.length === 1 ? '' : 's'}</span>}
      <span className={`chip resource-type-chip type-${resource.contentType}`}>{typeLabels[resource.contentType]}</span>
    </span>
  </li>
}

// Owner: Agent L (M4). Explore workspace (PROJECT_BRIEF §11, explore mock):
// category tabs (All / Watch / Read / Eat / Visit / Try / Ideas), quick add,
// filters (category, duration, cost, setting, medium, interest, tag), a card
// grid and the item inspector at `#explore/<itemId>`. No deadlines, no
// overdue states and no failure language anywhere.
import { useMemo, useState } from 'react'
import { navigate, useLocation } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { media, settings, type Category, type CostLevel, type Medium, type Setting } from './contracts'
import { ExploreCard } from './ExploreCard'
import { ExploreDetail } from './ExploreDetail'
import {
  activeFilterCount, categoryLabels, costNames, defaultFilter, durationBuckets, filterItems, groupCounts, groups,
  mediumLabels, settingLabels, showLabels, type DurationBucket, type ExploreFilter, type ShowFilter,
} from './logic'
import { useExplore } from './query'
import { QuickAdd } from './QuickAdd'
import './explore.css'

const shows: ShowFilter[] = ['saved', 'bookmarked', 'experienced', 'archived']

export default function ExplorePage() {
  const query = useExplore()
  const { param } = useLocation()
  const [filter, setFilter] = useState<ExploreFilter>(defaultFilter)
  const [adding, setAdding] = useState(false)
  const [now] = useState(() => Date.now())
  const overview = query.data
  const items = overview?.items
  const visible = useMemo(() => items ? filterItems(items, filter) : [], [items, filter])
  const counts = useMemo(() => items ? groupCounts(items, filter) : null, [items, filter])
  const active = items?.find(item => item.id === param)
  const update = (patch: Partial<ExploreFilter>) => setFilter(current => ({ ...current, ...patch }))
  const group = groups.find(entry => entry.id === filter.group)!
  const filtersOn = activeFilterCount(filter) > 0 || filter.query.trim() !== ''

  return <div className={`tasks-layout explore-layout${active ? ' with-inspector' : ''}`}>
    <div className="page-column wide">
      <header className="page-header explore-header">
        <h1 tabIndex={-1}><span className="explore-title-glyph" aria-hidden="true">✦</span> Explore</h1>
        <Button className="primary" aria-expanded={adding} onClick={() => setAdding(value => !value)}>
          {adding ? 'Close' : '+ Add'}</Button>
      </header>
      {adding && <Card className="explore-add-card">
        <QuickAdd autoFocus defaultCategory={group.categories[0] ?? 'try'}
          onCreated={result => navigate('explore', result.item.id)} />
      </Card>}

      <nav className="explore-tabs" aria-label="Explore categories">
        {groups.map(entry => <Button key={entry.id} aria-pressed={filter.group === entry.id}
          onClick={() => update({ group: entry.id, category: null })}>
          {entry.label}{counts && <span className="muted"> {counts[entry.id]}</span>}
        </Button>)}
      </nav>

      <div className="explore-filters" role="search">
        <label className="explore-hidden-label" htmlFor="explore-search">Search Explore</label>
        <input id="explore-search" type="search" placeholder="Search Explore…" value={filter.query}
          onChange={event => update({ query: event.target.value })} />
        <select aria-label="Show" value={filter.show} onChange={event => update({ show: event.target.value as ShowFilter })}>
          {shows.map(show => <option key={show} value={show}>{showLabels[show]}</option>)}
        </select>
        {group.categories.length > 1 && <select aria-label="Category" value={filter.category ?? ''}
          onChange={event => update({ category: (event.target.value || null) as Category | null })}>
          <option value="">Every {group.label.toLowerCase()} category</option>
          {group.categories.map(category => <option key={category} value={category}>{categoryLabels[category]}</option>)}
        </select>}
        <select aria-label="Duration" value={filter.duration} onChange={event => update({ duration: event.target.value as DurationBucket })}>
          {durationBuckets.map(bucket => <option key={bucket.id} value={bucket.id}>{bucket.label}</option>)}
        </select>
        <select aria-label="Cost" value={filter.maxCost ?? ''}
          onChange={event => update({ maxCost: event.target.value === '' ? null : Number(event.target.value) as CostLevel })}>
          <option value="">Any cost</option>
          {([0, 1, 2] as CostLevel[]).map(level => <option key={level} value={level}>{level === 0 ? 'Free only' : `Up to ${costNames[level].toLowerCase()}`}</option>)}
        </select>
        <select aria-label="Setting" value={filter.setting ?? ''} onChange={event => update({ setting: (event.target.value || null) as Setting | null })}>
          <option value="">Indoor or outdoor</option>
          {settings.filter(entry => entry !== 'either').map(entry => <option key={entry} value={entry}>{settingLabels[entry]}</option>)}
        </select>
        <select aria-label="Medium" value={filter.medium ?? ''} onChange={event => update({ medium: (event.target.value || null) as Medium | null })}>
          <option value="">Digital or physical</option>
          {media.filter(entry => entry !== 'either').map(entry => <option key={entry} value={entry}>{mediumLabels[entry]}</option>)}
        </select>
        <select aria-label="Interest" value={filter.minInterest ?? ''}
          onChange={event => update({ minInterest: event.target.value === '' ? null : Number(event.target.value) })}>
          <option value="">Any interest</option>
          {[3, 4, 5].map(level => <option key={level} value={level}>Interest {level}+</option>)}
        </select>
        {overview && overview.tags.length > 0 && <select aria-label="Tag" value={filter.tag ?? ''}
          onChange={event => update({ tag: event.target.value || null })}>
          <option value="">Any tag</option>
          {overview.tags.map(tag => <option key={tag.id} value={tag.id}>{tag.name}</option>)}
        </select>}
        {filtersOn && <Button onClick={() => setFilter({ ...defaultFilter, group: filter.group, show: filter.show })}>Clear filters</Button>}
      </div>

      {!overview ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading Explore…</p>
        : visible.length === 0
          ? <Card className="empty-state">
            <p className="muted">{emptyMessage(overview.items.length, filter, filtersOn)}</p>
            {overview.items.length === 0 && !adding && <Button className="primary" onClick={() => setAdding(true)}>Save your first idea</Button>}
          </Card>
          : <ul className="explore-grid" aria-label="Explore items">
            {visible.map(item => <ExploreCard key={item.id} item={item} selected={item.id === param} now={now} />)}
          </ul>}
      {param && overview && !active && <p className="notice" role="alert">That item no longer exists.</p>}
    </div>
    {active && <ExploreDetail key={active.id} item={active} onClose={() => navigate('explore')} />}
  </div>
}

export function emptyMessage(total: number, filter: ExploreFilter, filtersOn: boolean): string {
  if (total === 0) return 'Nothing saved yet. Keep movies, books, places, recipes and ideas here for whenever you feel like it.'
  if (filtersOn) return 'Nothing matches these filters.'
  switch (filter.show) {
    case 'archived': return 'No archived items.'
    case 'bookmarked': return 'No bookmarks here yet. Bookmark the ones you most want to get to.'
    case 'experienced': return 'Nothing marked experienced here yet.'
    default: return 'Nothing saved in this category yet.'
  }
}

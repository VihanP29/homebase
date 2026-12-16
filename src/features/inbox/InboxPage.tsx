// Owner: Agent B. Inbox workspace: capture bar, filtered queue, bulk actions
// and the detail inspector. `#inbox/<id>` selects a capture.
import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { navigate, useLocation } from '../../app/routes'
import { CaptureForm } from '../capture/CaptureForm'
import { sources, type InboxItem, type ItemState } from '../capture/contracts'
import { parseTags } from '../capture/logic'
import { useArchiveItems, useCaptureEvents, useConvert, useDestinations, useInbox, useTagItems } from '../capture/query'
import {
  activeFilterCount, countByState, defaultFilter, filterItems, itemKind, itemTitle, kindGlyph, kindLabel,
  relativeTime, sourceLabels, stateLabels, urlHost, visibleSelection, type InboxFilter,
} from './filters'
import { InboxInspector, inboxMessage } from './InboxInspector'
import './inbox.css'

function useNow(interval = 60_000) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), interval)
    return () => window.clearInterval(timer)
  }, [interval])
  return now
}

function InboxRow({ item, now, selected, checked, onToggle }: {
  item: InboxItem; now: number; selected: boolean; checked: boolean; onToggle: (checked: boolean) => void
}) {
  const kind = itemKind(item)
  const hidden = item.privacy === 'private'
  const title = hidden ? 'Private capture' : itemTitle(item)
  const detail = hidden ? null : kind === 'link' ? urlHost(item.url) : kind === 'text' ? null : kindLabel[kind]
  return <li className={`inbox-row${selected ? ' selected' : ''}`}>
    <input type="checkbox" checked={checked} aria-label={`Select ${title}`} onChange={event => onToggle(event.currentTarget.checked)} />
    <span className={`kind-icon kind-${kind}`} aria-hidden="true">{kindGlyph[kind]}</span>
    <span className="inbox-row-main">
      <button type="button" className="inbox-title" aria-current={selected ? 'true' : undefined}
        onClick={() => navigate('inbox', item.id)}>{title}</button>
      <span className="muted small">
        {detail && <>{detail} · </>}{sourceLabels[item.source]} · <time dateTime={new Date(item.capturedAt).toISOString()}>{relativeTime(item.capturedAt, now)}</time>
      </span>
    </span>
    <span className="task-meta">
      {item.tags.slice(0, 3).map(tag => <span key={tag.id} className="chip">{tag.name}</span>)}
      {item.tags.length > 3 && <span className="chip">+{item.tags.length - 3}</span>}
      {item.conversion && <span className="chip converted">{item.conversion.targetType === 'task' ? 'Task' : 'Note'}</span>}
    </span>
  </li>
}

function BulkBar({ items, lists, onDone }: {
  items: InboxItem[]; lists: { id: string; areaName: string; name: string }[]; onDone: () => void
}) {
  const convert = useConvert()
  const archive = useArchiveItems()
  const tag = useTagItems()
  const [listId, setListId] = useState('')
  const [tags, setTags] = useState('')
  // One operation id per item, kept until the conversion succeeds.
  const operations = useRef(new Map<string, string>())
  const convertible = items.filter(item => item.state === 'inbox')
  const archived = items.every(item => item.state === 'archived')
  const revisioned = items.map(item => ({ id: item.id, expectedRevision: item.revision }))
  const busy = convert.isPending || archive.isPending || tag.isPending
  const error = convert.error ?? archive.error ?? tag.error
  const list = listId || lists[0]?.id

  const run = (target: 'task' | 'note') => {
    const requestItems = convertible.map(item => {
      const operationId = operations.current.get(item.id) ?? crypto.randomUUID()
      operations.current.set(item.id, operationId)
      return { itemId: item.id, operationId }
    })
    convert.mutate({ target, ...(target === 'task' && list ? { listId: list } : {}), items: requestItems }, {
      onSuccess: () => { operations.current.clear(); onDone() },
    })
  }
  const addTags = (event: FormEvent) => {
    event.preventDefault()
    const names = parseTags(tags)
    if (names.length) tag.mutate({ items: revisioned, add: names, remove: [] }, { onSuccess: () => setTags('') })
  }

  return <div className="bulk-bar" role="region" aria-label="Bulk actions">
    <strong>{items.length} selected</strong>
    {convertible.length > 0 && <>
      <select aria-label="List for new tasks" value={list ?? ''} onChange={event => setListId(event.target.value)}>
        {lists.map(option => <option key={option.id} value={option.id}>{option.areaName} · {option.name}</option>)}
      </select>
      <Button disabled={busy} onClick={() => run('task')}>Convert {convertible.length} to tasks</Button>
      <Button disabled={busy} onClick={() => run('note')}>Convert {convertible.length} to notes</Button>
    </>}
    <form className="tag-add" onSubmit={addTags}>
      <input aria-label="Tags for selected captures" placeholder="Add tags" value={tags} maxLength={1300}
        onChange={event => { setTags(event.target.value); tag.reset() }} />
      <Button type="submit" disabled={busy || !tags.trim()}>Tag</Button>
    </form>
    <Button disabled={busy} onClick={() => archive.mutate({ items: revisioned, archived: !archived }, { onSuccess: onDone })}>
      {archived ? 'Restore' : 'Archive'}
    </Button>
    <Button onClick={onDone} disabled={busy}>Clear selection</Button>
    {busy && <span className="muted small" role="status">Saving…</span>}
    {error && <p className="field-error bulk-error" role="alert">{inboxMessage(error)} Nothing was changed.</p>}
  </div>
}

const stateOrder: ItemState[] = ['inbox', 'converted', 'archived']

export default function InboxPage() {
  useCaptureEvents()
  const query = useInbox()
  const destinations = useDestinations()
  const { param } = useLocation()
  const now = useNow()
  const [filter, setFilter] = useState<InboxFilter>(defaultFilter)
  const [selected, setSelected] = useState<Set<string>>(() => new Set())
  const items = query.data?.items
  const visible = useMemo(() => items ? filterItems(items, filter) : [], [items, filter])
  const counts = useMemo(() => countByState(items ?? []), [items])
  const chosen = visibleSelection(selected, visible)
  const active = items?.find(item => item.id === param)
  const lists = destinations.data?.lists ?? []

  // A deep link to a capture in another state switches to that state's view.
  // Only when the link changes, so archiving the open item doesn't jump views.
  const handled = useRef<string | null>(null)
  useEffect(() => {
    if (!active || handled.current === active.id) return
    handled.current = active.id
    if (active.state !== filter.state) setFilter(current => ({ ...current, state: active.state }))
  }, [active, filter.state])

  const set = (patch: Partial<InboxFilter>) => { setFilter(current => ({ ...current, ...patch })); setSelected(new Set()) }
  const toggle = (id: string, on: boolean) => setSelected(current => {
    const next = new Set(current)
    if (on) next.add(id)
    else next.delete(id)
    return next
  })
  const allChecked = visible.length > 0 && chosen.length === visible.length

  return <div className={`tasks-layout${active ? ' with-inspector' : ''}`}>
    <div className="page-column wide">
      <header className="page-header inbox-header">
        <h1 tabIndex={-1}>Inbox</h1>
        <p className="muted">{counts.inbox === 1 ? '1 capture to sort' : `${counts.inbox} captures to sort`}</p>
      </header>
      <Card className="inbox-capture">
        <CaptureForm source="inbox" showTags compact />
      </Card>
      <nav className="filter-bar" aria-label="Capture state">
        {stateOrder.map(state => <Button key={state} aria-pressed={filter.state === state} onClick={() => set({ state })}>
          {stateLabels[state]} <span className="muted">{counts[state]}</span>
        </Button>)}
      </nav>
      <div className="inbox-filters" role="group" aria-label="Filters">
        <label className="inline-field">Source
          <select value={filter.source} onChange={event => set({ source: event.target.value as InboxFilter['source'] })}>
            <option value="all">All sources</option>
            {sources.map(source => <option key={source} value={source}>{sourceLabels[source]}</option>)}
          </select>
        </label>
        <label className="inline-field">Tag
          <select value={filter.tagId} onChange={event => set({ tagId: event.target.value })}>
            <option value="all">All tags</option>
            {query.data?.tags.map(tag => <option key={tag.id} value={tag.id}>{tag.name}</option>)}
          </select>
        </label>
        <label className="inline-field">From<input type="date" value={filter.from} max={filter.to || undefined}
          onChange={event => set({ from: event.target.value })} /></label>
        <label className="inline-field">To<input type="date" value={filter.to} min={filter.from || undefined}
          onChange={event => set({ to: event.target.value })} /></label>
        {activeFilterCount(filter) > 0 && <Button onClick={() => set({ ...defaultFilter, state: filter.state })}>Clear filters</Button>}
      </div>
      {chosen.length > 0 && <BulkBar items={chosen} lists={lists} onDone={() => setSelected(new Set())} />}
      {!query.data ? query.error
        ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status">Loading Inbox…</p>
        : visible.length === 0
          ? <Card className="empty-state">
            {activeFilterCount(filter) > 0
              ? <><p className="muted">No captures match these filters.</p>
                <Button onClick={() => set({ ...defaultFilter, state: filter.state })}>Clear filters</Button></>
              : <p className="muted">{filter.state === 'inbox'
                ? 'Inbox is clear. Capture a thought above, or use the Quick Capture shortcut from any app while Homebase runs.'
                : filter.state === 'converted' ? 'Converted captures appear here with links to what they became.'
                  : 'Nothing archived.'}</p>}
          </Card>
          : <>
            <label className="select-all muted small">
              <input type="checkbox" checked={allChecked}
                onChange={event => setSelected(event.currentTarget.checked ? new Set(visible.map(item => item.id)) : new Set())} />
              Select all {visible.length}
            </label>
            <ul className="task-list inbox-list">
              {visible.map(item => <InboxRow key={item.id} item={item} now={now} selected={item.id === param}
                checked={selected.has(item.id)} onToggle={on => toggle(item.id, on)} />)}
            </ul>
          </>}
      {param && query.data && !active && <p className="notice" role="alert">That capture no longer exists.</p>}
    </div>
    {active && <InboxInspector key={active.id} item={active} lists={lists} onClose={() => navigate('inbox')} />}
  </div>
}

import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { areaColors, type Area, type AreaColor, type CommandError, type TaskList } from '../../lib/contracts'
import { taskClient } from '../../lib/native'
import { Menu } from './Menu'
import { useTasksWrite } from './query'
import { draggedTask, QuickAdd, taskDragType } from './TaskRow'
import { TaskRows, type RowContext } from './TaskRows'
import type { AreaGroup, ViewId } from './views'

export const colorNames: Record<AreaColor, string> = {
  classes: 'Classes (lavender)', personal: 'Personal (peach)', career: 'Career (blue)',
  projects: 'Projects (green)', learning: 'Learning (teal)', life_admin: 'Life admin (sand)',
}

const archiveMessages: Record<string, string> = {
  lastList: 'Keep at least one active list so new tasks have a destination.',
  areaId: 'Restore the area first.',
  name: 'A list with this name already exists in that area, possibly archived.',
}

export function ContainerError({ error }: { error: CommandError }) {
  const detail = error.field ? archiveMessages[error.field] : undefined
  return <ErrorNotice error={error}>{detail && <p className="muted">{detail}</p>}</ErrorNotice>
}

function move<T>(items: T[], index: number, by: number): T[] {
  const next = items.slice()
  const [item] = next.splice(index, 1)
  next.splice(index + by, 0, item)
  return next
}

/** Name and color form shared by new and edited areas. */
function AreaForm({ initial, submitLabel, pending, onSubmit, onCancel }: {
  initial: { name: string; color: AreaColor | null }; submitLabel: string; pending: boolean
  onSubmit: (value: { name: string; color: AreaColor | null }) => void; onCancel: () => void
}) {
  const [name, setName] = useState(initial.name)
  const [color, setColor] = useState<AreaColor | ''>(initial.color ?? '')
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (name.trim()) onSubmit({ name: name.trim(), color: color || null })
  }
  return <form className="inline-form" onSubmit={submit} onKeyDown={event => { if (event.key === 'Escape') onCancel() }}>
    <input aria-label="Area name" value={name} maxLength={120} autoFocus onChange={e => setName(e.target.value)} />
    <select aria-label="Area color" value={color} onChange={e => setColor(e.target.value as AreaColor | '')}>
      <option value="">No color</option>
      {areaColors.map(key => <option key={key} value={key}>{colorNames[key]}</option>)}
    </select>
    <Button type="submit" className="primary" disabled={!name.trim() || pending}>{submitLabel}</Button>
    <Button onClick={onCancel}>Cancel</Button>
  </form>
}

function NameForm({ label, initial, submitLabel, pending, onSubmit, onCancel, children }: {
  label: string; initial: string; submitLabel: string; pending: boolean
  onSubmit: (name: string) => void; onCancel: () => void; children?: ReactNode
}) {
  const [name, setName] = useState(initial)
  return <form className="inline-form" onKeyDown={event => { if (event.key === 'Escape') onCancel() }}
    onSubmit={event => { event.preventDefault(); if (name.trim()) onSubmit(name.trim()) }}>
    <input aria-label={label} value={name} maxLength={120} autoFocus onChange={e => setName(e.target.value)} />
    {children}
    <Button type="submit" className="primary" disabled={!name.trim() || pending}>{submitLabel}</Button>
    <Button onClick={onCancel}>Cancel</Button>
  </form>
}

export function NewArea() {
  const [open, setOpen] = useState(false)
  const [id, setId] = useState(() => crypto.randomUUID())
  const create = useTasksWrite(taskClient.createArea)
  if (!open) return <Button onClick={() => setOpen(true)}>+ New area</Button>
  return <div className="card area-card new-area">
    <AreaForm initial={{ name: '', color: null }} submitLabel="Create area" pending={create.isPending}
      onCancel={() => { setOpen(false); create.reset() }}
      onSubmit={value => create.mutate({ id, ...value }, {
        onSuccess: () => { setOpen(false); setId(crypto.randomUUID()) },
      })} />
    {create.error && <ContainerError error={create.error} />}
  </div>
}

/** One area: header with progress and actions, then its lists as sections. */
export function AreaCard({ group, areas, context, onView, expanded }: {
  group: AreaGroup; areas: Area[]; context: RowContext; onView: (view: ViewId) => void; expanded?: boolean
}) {
  const { area, lists, done, total } = group
  const [editing, setEditing] = useState(false)
  const [adding, setAdding] = useState(false)
  const [listId, setListId] = useState(() => crypto.randomUUID())
  const editArea = useTasksWrite(taskClient.editArea)
  const reorder = useTasksWrite(taskClient.reorderAreas)
  const archive = useTasksWrite(taskClient.setAreaArchived)
  const createList = useTasksWrite(taskClient.createList)
  const index = areas.findIndex(item => item.id === area.id)
  const error = editArea.error ?? reorder.error ?? archive.error ?? createList.error
  const shift = (by: number) => reorder.mutate({ ids: move(areas, index, by).map(item => item.id) })
  const percent = total === 0 ? 0 : Math.round((done / total) * 100)
  return <section className={`card area-card${expanded ? ' expanded' : ''}`} data-color={area.color ?? 'none'}
    aria-label={`${area.name} area`}>
    <header className="area-header">
      {editing
        ? <AreaForm initial={area} submitLabel="Save" pending={editArea.isPending}
          onCancel={() => { setEditing(false); editArea.reset() }}
          onSubmit={value => editArea.mutate({ id: area.id, expectedRevision: area.revision, ...value },
            { onSuccess: () => setEditing(false) })} />
        : <>
          <i className="area-mark" data-color={area.color ?? 'none'} aria-hidden="true" />
          <h2><button type="button" className="link-button" onClick={() => onView(`area:${area.id}`)}>{area.name}</button></h2>
          <span className="chip">{total}</span>
          <span className="spacer" />
          <Menu label={`${area.name} actions`}>
            <button type="button" onClick={() => setEditing(true)}>Rename or recolor</button>
            <button type="button" onClick={() => setAdding(true)}>New list</button>
            <button type="button" disabled={index <= 0 || reorder.isPending} onClick={() => shift(-1)}>Move up</button>
            <button type="button" disabled={index === areas.length - 1 || reorder.isPending} onClick={() => shift(1)}>Move down</button>
            <button type="button" onClick={() => archive.mutate({ id: area.id, expectedRevision: area.revision, archived: true })}>
              Archive area</button>
          </Menu>
          <Button className="icon" aria-label={`New list in ${area.name}`} title="New list" onClick={() => setAdding(true)}>+</Button>
        </>}
    </header>
    <div className="progress-row" aria-label={`${done} of ${total} done`}>
      <span className="progress" aria-hidden="true"><span style={{ width: `${percent}%` }} /></span>
      <span className="muted small">{done} / {total}</span>
    </div>
    {error && <ContainerError error={error} />}
    {adding && <NameForm label="List name" initial="" submitLabel="Create list" pending={createList.isPending}
      onCancel={() => { setAdding(false); createList.reset() }}
      onSubmit={name => createList.mutate({ id: listId, areaId: area.id, name }, {
        onSuccess: () => { setAdding(false); setListId(crypto.randomUUID()) },
      })} />}
    {lists.length === 0 && !adding && <p className="muted small">No lists yet. Add one with +.</p>}
    {lists.map(({ list, tasks }, position) => <ListSection key={list.id} list={list} tasks={tasks} context={context}
      areas={areas} siblings={lists.map(entry => entry.list)} position={position} onView={onView} />)}
  </section>
}

function ListSection({ list, tasks, context, areas, siblings, position, onView }: {
  list: TaskList; tasks: RowContext['overview']['tasks']; context: RowContext; areas: Area[]
  siblings: TaskList[]; position: number; onView: (view: ViewId) => void
}) {
  const [collapsed, setCollapsed] = useState(false)
  const [editing, setEditing] = useState(false)
  const [areaId, setAreaId] = useState(list.areaId)
  const [over, setOver] = useState(false)
  const edit = useTasksWrite(taskClient.editList)
  const reorder = useTasksWrite(taskClient.reorderLists)
  const archive = useTasksWrite(taskClient.setListArchived)
  const error = edit.error ?? reorder.error ?? archive.error
  const shift = (by: number) => reorder.mutate({ areaId: list.areaId, ids: move(siblings, position, by).map(item => item.id) })
  const count = tasks.filter(task => task.parentTaskId === null && task.status === 'open').length
  return <section className={`list-section${over ? ' drop-target' : ''}`} aria-label={`${list.name} list`}
    onDragOver={context.onMove ? event => {
      if (!event.dataTransfer.types.includes(taskDragType)) return
      event.preventDefault()
      setOver(true)
    } : undefined}
    onDragLeave={() => setOver(false)}
    onDrop={context.onMove ? event => {
      const id = draggedTask(event)
      setOver(false)
      if (!id) return
      event.preventDefault()
      context.onMove!(id, list.id)
    } : undefined}>
    {editing
      ? <NameForm label="List name" initial={list.name} submitLabel="Save" pending={edit.isPending}
        onCancel={() => { setEditing(false); setAreaId(list.areaId); edit.reset() }}
        onSubmit={name => edit.mutate({ id: list.id, expectedRevision: list.revision, areaId, name },
          { onSuccess: () => setEditing(false) })}>
        <select aria-label="Area" value={areaId} onChange={e => setAreaId(e.target.value)}>
          {areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
        </select>
      </NameForm>
      : <div className="list-header">
        <button type="button" className="collapse" aria-expanded={!collapsed} aria-label={`${collapsed ? 'Expand' : 'Collapse'} ${list.name}`}
          onClick={() => setCollapsed(value => !value)}>{collapsed ? '▸' : '▾'}</button>
        <h3><button type="button" className="link-button" onClick={() => onView(`list:${list.id}`)}>{list.name}</button></h3>
        <span className="chip">{count}</span>
        <span className="spacer" />
        <Menu label={`${list.name} actions`}>
          <button type="button" onClick={() => setEditing(true)}>Rename or move to area</button>
          <button type="button" disabled={position === 0 || reorder.isPending} onClick={() => shift(-1)}>Move up</button>
          <button type="button" disabled={position === siblings.length - 1 || reorder.isPending} onClick={() => shift(1)}>Move down</button>
          <button type="button" onClick={() => archive.mutate({ id: list.id, expectedRevision: list.revision, archived: true })}>
            Archive list</button>
        </Menu>
      </div>}
    {error && <ContainerError error={error} />}
    {!collapsed && <>
      <TaskRows tasks={tasks} context={{ ...context, hideList: true }}
        empty={<p className="muted small drop-hint">No open tasks{context.onMove ? '. Drop a task here to move it.' : '.'}</p>} />
      <QuickAdd compact label={`Add to ${list.name}`} defaults={{ listId: list.id }} />
    </>}
  </section>
}

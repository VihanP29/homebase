// Card bodies for every board kind (owner: Agent I). The same components
// render inside React Flow nodes and in the expanded view. Live entities
// (tasks) use the canonical record, so every placement shows one state.
import { createContext, memo, useContext, type ReactNode } from 'react'
import { Handle, NodeResizer, Position, type Node, type NodeProps } from '@xyflow/react'
import { AttachmentPreview } from '../capture/Attachments'
import {
  codeContent, decisionLogContent, labelContent, shapeContent, tableContent, type Item,
} from './contracts'
import { cardCount, entityHref, itemStatus, itemTitle, kindGlyphs, kindLabels } from './labels'

export type CardActions = {
  /** Opens the expanded view. */
  open: (item: Item) => void
  toggleTask: (item: Item) => void
  convertInbox: (item: Item, target: 'task' | 'note') => void
  openLink: (url: string) => void
  /** Live resize from a corner handle; `done` commits it. */
  resize: (item: Item, rect: { x: number; y: number; width: number; height: number }, done: boolean) => void
  resizeStart: () => void
  /** Member counts of containers. */
  members: (id: string) => number
  readOnly: boolean
}

const noop = () => {}
export const BoardActions = createContext<CardActions>({
  open: noop, toggleTask: noop, convertInbox: noop, openLink: noop, resize: noop, resizeStart: noop, members: () => 0, readOnly: true,
})

/** Interactive controls inside a node never start a drag or pan. */
const control = 'nodrag nopan'

function TaskBody({ item }: { item: Item }) {
  const actions = useContext(BoardActions)
  const entity = item.entity?.type === 'task' ? item.entity : null
  if (!entity) return null
  const done = entity.status === 'completed'
  const live = item.state === 'ok' && !actions.readOnly
  return <div className="board-task" data-color={entity.areaColor ?? undefined}>
    <input type="checkbox" className={control} checked={done} disabled={!live}
      aria-label={`${done ? 'Reopen' : 'Complete'} ${entity.title}`} onChange={() => actions.toggleTask(item)} />
    <span className={done ? 'board-task-title done' : 'board-task-title'}>{entity.title}</span>
    <span className="board-chips">
      {entity.priority && <span className="chip" aria-label={`Priority ${entity.priority}`}>P{entity.priority}</span>}
      {entity.dueDate && <span className="chip">Due {entity.dueDate}</span>}
    </span>
  </div>
}

function Excerpt({ children }: { children: string }) {
  return children ? <p className="board-excerpt">{children}</p> : null
}

function ReferenceBody({ item }: { item: Item }) {
  const actions = useContext(BoardActions)
  const entity = item.entity
  switch (entity?.type) {
    case 'task': return <TaskBody item={item} />
    case 'note': return entity.private
      ? <p className="muted small"><span aria-hidden="true">🔒︎ </span>Private note. Open it to read.</p>
      : <Excerpt>{entity.excerpt}</Excerpt>
    case 'milestone': return <p className="board-meta">
      <span className="chip">{entity.status === 'done' ? 'Done' : 'Open'}</span>
      {entity.dueDate && <span className="chip">Due {entity.dueDate}</span>}
      <span className="muted small">{entity.projectName}</span>
    </p>
    case 'resource': return <>
      {entity.host && <p className="muted small">{entity.host}</p>}
      <Excerpt>{entity.notes}</Excerpt>
      {entity.url && <button type="button" className={`button small ${control}`} onClick={() => actions.openLink(entity.url!)}>
        Open link <span aria-hidden="true">↗</span></button>}
    </>
    case 'attachment': return <div className="board-attachment"><AttachmentPreview attachment={entity} /></div>
    case 'board': return <p className="board-meta"><span>{cardCount(entity.cardCount)}</span>
      <a className={control} href={`#boards/${entity.id}`}>Open board <span aria-hidden="true">↗</span></a></p>
    case 'project': return <>
      <p className="board-meta"><span className="chip">{entity.status.replace('_', ' ')}</span></p>
      <Excerpt>{entity.description}</Excerpt>
    </>
    case 'inbox_item': return <>
      {entity.url && <p className="muted small">{entity.url}</p>}
      {entity.attachmentName && <p className="muted small">{entity.attachmentName}</p>}
      {entity.state === 'inbox' && !actions.readOnly
        ? <div className="board-row-actions">
          <button type="button" className={`button small ${control}`} onClick={() => actions.convertInbox(item, 'task')}>Make task</button>
          <button type="button" className={`button small ${control}`} onClick={() => actions.convertInbox(item, 'note')}>Make note</button>
        </div>
        : <p className="muted small">{itemStatus(item)}</p>}
    </>
    case 'learning_topic': return <>
      <p className="board-meta"><span className="chip">{itemStatus(item)}</span></p>
      {entity.nextStep && <p className="small"><span className="muted">Next: </span>{entity.nextStep}</p>}
    </>
    case 'explore_item': return <p className="board-meta">
      <span className="chip">{entity.category.replace('_', ' ')}</span><span className="muted small">{itemStatus(item)}</span></p>
    case 'collection': return <p className="board-meta"><span>{itemStatus(item)}</span>
      <a className={control} href={`#library/collection/${entity.id}`}>Open collection <span aria-hidden="true">↗</span></a></p>
    default: return null
  }
}

export function ContentBody({ item }: { item: Item }) {
  const actions = useContext(BoardActions)
  switch (item.kind) {
    case 'label': {
      const label = labelContent(item.content)
      return label?.style === 'heading' ? null : <p className="board-label-text">{label?.text}</p>
    }
    case 'code': {
      const code = codeContent(item.content)
      return <pre className="board-code" tabIndex={-1}><code>{code?.code || '// Empty snippet'}</code></pre>
    }
    case 'table': {
      const table = tableContent(item.content)
      if (!table) return null
      return <div className="board-table-wrap"><table className="board-table">
        <thead><tr>{table.columns.map((column, index) => <th key={index} scope="col">{column}</th>)}</tr></thead>
        <tbody>{table.rows.map((row, index) => <tr key={index}>{row.map((cell, column) => <td key={column}>{cell}</td>)}</tr>)}</tbody>
      </table></div>
    }
    case 'shape': return null
    case 'column': case 'group': {
      const count = actions.members(item.id)
      return count === 0 ? <p className="muted small">Drop cards here</p> : null
    }
    case 'decision_log': {
      const log = decisionLogContent(item.content)
      if (!log || log.entries.length === 0) return <p className="muted small">No decisions yet. Open to record one.</p>
      return <ol className="board-decisions">{log.entries.slice(0, 6).map(entry => <li key={entry.id}>
        <strong>{entry.title}</strong> <span className="chip">{entry.status}</span>
        {entry.detail && <span className="board-decision-detail">{entry.detail}</span>}
      </li>)}</ol>
    }
    default: return null
  }
}

/** The inside of a card: header, then the kind's body or its missing state. */
export function CardFace({ item, header }: { item: Item; header?: ReactNode }) {
  const actions = useContext(BoardActions)
  const title = itemTitle(item)
  const shape = item.kind === 'shape' ? shapeContent(item.content) : undefined
  if (shape) return <div className="board-shape-face"><span>{shape.text || 'Shape'}</span>{header}</div>
  const heading = item.kind === 'label' && labelContent(item.content)?.style === 'heading'
  return <>
    <header className="board-card-head">
      <span className="board-glyph" aria-hidden="true">{kindGlyphs[item.kind]}</span>
      {heading ? <h3 className="board-heading">{title}</h3> : item.kind === 'task' && item.state === 'ok'
        ? <span className="board-sr-only">{kindLabels.task}</span> : <strong className="board-card-title">{title}</strong>}
      {(item.kind === 'column' || item.kind === 'group') && <span className="chip" aria-label={cardCount(actions.members(item.id))}>{actions.members(item.id)}</span>}
      {header}
    </header>
    {item.state === 'missing' || item.state === 'archived'
      ? <div className="board-missing" role="note">
        <p className="small">{item.state === 'missing'
          ? `This ${kindLabels[item.kind].toLowerCase()} was deleted.`
          : 'Archived. Restore it where it lives to show it here again.'}</p>
        {item.state === 'archived' && entityHref(item) && <a className="small nodrag" href={entityHref(item)}>Open</a>}
      </div>
      : item.entity ? <ReferenceBody item={item} /> : <ContentBody item={item} />}
  </>
}

export type CardNode = Node<{ item: Item; connectable: boolean }, 'card'>

/** A React Flow node for one placement. Memoized on the item record. */
export const CardNodeView = memo(function CardNodeView({ data, selected }: NodeProps<CardNode>) {
  const { item, connectable } = data
  const actions = useContext(BoardActions)
  const shape = item.kind === 'shape' ? shapeContent(item.content) : undefined
  const container = item.kind === 'column' || item.kind === 'group'
  return <article className="board-card" data-kind={item.kind} data-state={item.state} data-shape={shape?.shape}
    data-tone={shape?.tone} data-container={container || undefined} aria-label={`${kindLabels[item.kind]}: ${itemTitle(item)}`}
    onDoubleClick={() => actions.open(item)}>
    {!actions.readOnly && <NodeResizer isVisible={selected} minWidth={48} minHeight={32}
      onResizeStart={actions.resizeStart}
      onResize={(_, params) => actions.resize(item, params, false)}
      onResizeEnd={(_, params) => actions.resize(item, params, true)} />}
    <Handle type="target" position={Position.Left} isConnectable={connectable} className={connectable ? 'board-handle live' : 'board-handle'} />
    <CardFace item={item} header={<button type="button" className={`board-open ${control}`} aria-label={`Open ${itemTitle(item)}`}
      onClick={() => actions.open(item)}>⤢</button>} />
    <Handle type="source" position={Position.Right} isConnectable={connectable} className={connectable ? 'board-handle live' : 'board-handle'} />
  </article>
})


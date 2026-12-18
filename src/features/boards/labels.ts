// Text for cards, list rows and accessible names (owner: Agent I). Pure.
import {
  codeContent, decisionLogContent, labelContent, shapeContent, tableContent, titledContent, type Item, type ItemKind,
} from './contracts'

export const kindLabels: Record<ItemKind, string> = {
  task: 'Task', note: 'Note', milestone: 'Milestone', resource: 'Link or resource', attachment: 'Image or file',
  board: 'Sub-board', project: 'Project', inbox_item: 'Inbox capture', code: 'Code snippet', table: 'Table',
  shape: 'Architecture shape', column: 'Kanban column', group: 'Group', label: 'Text label', decision_log: 'Decision log',
  learning_topic: 'Learning topic', explore_item: 'Explore item', collection: 'Collection',
}

export const kindGlyphs: Record<ItemKind, string> = {
  task: '☑', note: '✎', milestone: '◇', resource: '↗', attachment: '▣', board: '▱', project: '◈', inbox_item: '⇣',
  code: '⌘', table: '▦', shape: '▢', column: '▥', group: '⬚', label: 'T', decision_log: '⚖',
  learning_topic: '✦', explore_item: '✧', collection: '❒',
}

const missingNames: Partial<Record<ItemKind, string>> = {
  task: 'task', note: 'note', milestone: 'milestone', resource: 'resource', attachment: 'file', board: 'board',
  project: 'project', inbox_item: 'capture', learning_topic: 'topic', explore_item: 'Explore item', collection: 'collection',
}

/** The card's own title: the entity's for references, the content's otherwise. */
export function itemTitle(item: Item): string {
  if (item.state === 'missing') return `Missing ${missingNames[item.kind] ?? 'item'}`
  const entity = item.entity
  if (entity) {
    switch (entity.type) {
      case 'task': case 'note': case 'milestone': case 'resource': case 'board':
      case 'learning_topic': case 'explore_item': case 'collection': return entity.title
      case 'attachment': return entity.name
      case 'project': return entity.name
      case 'inbox_item': return entity.text || entity.url || entity.attachmentName || 'Inbox capture'
    }
  }
  switch (item.kind) {
    case 'group': case 'column': return titledContent(item.content)?.title ?? kindLabels[item.kind]
    case 'label': return labelContent(item.content)?.text.split('\n')[0] ?? 'Text label'
    case 'code': { const code = codeContent(item.content); return code?.title || (code?.language ? `${code.language} snippet` : 'Code snippet') }
    case 'table': return tableContent(item.content)?.title || 'Table'
    case 'shape': return shapeContent(item.content)?.text || 'Shape'
    case 'decision_log': return decisionLogContent(item.content)?.title ?? 'Decision log'
    default: return kindLabels[item.kind]
  }
}

/** One short status phrase for list rows and screen readers. */
export function itemStatus(item: Item): string {
  if (item.state === 'missing') return 'The original was deleted. Remove this placement or keep it as a reminder.'
  if (item.state === 'archived') return 'Archived'
  const entity = item.entity
  switch (entity?.type) {
    case 'task': return [entity.status === 'completed' ? 'Completed' : 'Open', entity.dueDate && `due ${entity.dueDate}`, entity.listName]
      .filter(Boolean).join(' · ')
    case 'milestone': return [entity.status === 'done' ? 'Done' : 'Open', entity.dueDate && `due ${entity.dueDate}`, entity.projectName]
      .filter(Boolean).join(' · ')
    case 'board': return cardCount(entity.cardCount)
    case 'project': return entity.status.replace('_', ' ')
    case 'resource': return entity.host ?? (entity.kind === 'file' ? 'File' : 'Link')
    case 'inbox_item': return entity.state === 'inbox' ? 'In the Inbox' : entity.state === 'converted' ? 'Converted' : 'Archived'
    case 'note': return entity.private ? 'Private note' : 'Note'
    case 'attachment': return entity.mimeType
    case 'learning_topic': return entity.state.replace('_', ' ')
    case 'explore_item': return entity.state === 'experienced' ? 'Experienced' : 'Saved'
    case 'collection': return `${entity.resourceCount} ${entity.resourceCount === 1 ? 'resource' : 'resources'}`
  }
  switch (item.kind) {
    case 'decision_log': { const count = decisionLogContent(item.content)?.entries.length ?? 0; return `${count} ${count === 1 ? 'decision' : 'decisions'}` }
    case 'table': { const table = tableContent(item.content); return table ? `${table.rows.length} × ${table.columns.length}` : '' }
    default: return kindLabels[item.kind]
  }
}

export const cardCount = (count: number) => `${count} ${count === 1 ? 'card' : 'cards'}`

/** Where the card's canonical record opens, if it has one. */
export function entityHref(item: Item): string | undefined {
  const entity = item.state === 'missing' ? null : item.entity
  switch (entity?.type) {
    case 'task': return `#tasks/${entity.id}`
    case 'note': return `#notes/${entity.id}`
    case 'board': return `#boards/${entity.id}`
    case 'project': return `#projects/${entity.id}`
    case 'milestone': return `#projects/${entity.projectId}`
    case 'resource': return `#library/${entity.id}`
    case 'inbox_item': return `#inbox/${entity.id}`
    case 'learning_topic': return `#learning/${entity.id}`
    case 'explore_item': return `#explore/${entity.id}`
    case 'collection': return `#library/collection/${entity.id}`
    default: return undefined
  }
}

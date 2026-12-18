/** Boards contract (owner: Agent I, mirrors `src-tauri/src/boards/`). */
import { isId, isInstant, isLocalDate, isRevision, nullable, object } from '../../lib/contracts'

export const referenceKinds = ['task', 'note', 'milestone', 'resource', 'attachment', 'board', 'project', 'inbox_item',
  'learning_topic', 'explore_item', 'collection'] as const
export const contentKinds = ['code', 'table', 'shape', 'column', 'group', 'label', 'decision_log'] as const
export const itemKinds = [...referenceKinds, ...contentKinds] as const
export type ReferenceKind = typeof referenceKinds[number]
export type ContentKind = typeof contentKinds[number]
export type ItemKind = typeof itemKinds[number]
export type BoardKind = 'project' | 'space'
export const targetStates = ['content', 'ok', 'archived', 'missing'] as const
export type TargetState = typeof targetStates[number]
export const connectorStyles = ['arrow', 'line', 'dashed'] as const
export type ConnectorStyle = typeof connectorStyles[number]
export const templates = ['blank', 'software_project', 'architecture'] as const
export type Template = typeof templates[number]

export type Crumb = { id: string; title: string }
export type Viewport = { x: number; y: number; zoom: number }

export type BoardSummary = {
  id: string; title: string; parentBoardId: string | null; kind: BoardKind; pinned: boolean
  sortOrder: number; pinOrder: number; projectId: string | null; projectName: string | null
  cardCount: number; childCount: number; updatedAt: number; archivedAt: number | null; revision: number
}

export type EntityView =
  | { type: 'task'; id: string; title: string; status: 'open' | 'completed'; priority: 1 | 2 | 3 | null
    dueDate: string | null; plannedDate: string | null; listName: string; areaColor: string | null; projectId: string | null; revision: number }
  | { type: 'note'; id: string; title: string; excerpt: string; private: boolean; revision: number }
  | { type: 'milestone'; id: string; title: string; dueDate: string | null; status: string; projectId: string; projectName: string }
  | { type: 'resource'; id: string; kind: string; title: string; url: string | null; host: string | null; notes: string; attachmentId: string | null }
  | { type: 'attachment'; id: string; name: string; mimeType: string; byteSize: number; createdAt: number }
  | { type: 'board'; id: string; title: string; cardCount: number }
  | { type: 'project'; id: string; name: string; status: string; description: string }
  | { type: 'inbox_item'; id: string; text: string; url: string | null; state: string; private: boolean; attachmentName: string | null }
  | { type: 'learning_topic'; id: string; title: string; state: string; nextStep: string }
  | { type: 'explore_item'; id: string; title: string; category: string; state: string; imageAttachmentId: string | null }
  | { type: 'collection'; id: string; title: string; resourceCount: number }

export type Item = {
  id: string; boardId: string; kind: ItemKind; targetId: string | null; state: TargetState; entity: EntityView | null
  parentItemId: string | null; content: unknown; x: number; y: number; width: number; height: number; z: number
  createdAt: number; updatedAt: number; revision: number
}
export type ItemGeometry = Pick<Item, 'id' | 'parentItemId' | 'x' | 'y' | 'width' | 'height' | 'z' | 'updatedAt' | 'revision'>

export type Connector = {
  id: string; boardId: string; fromItemId: string; toItemId: string; label: string; style: ConnectorStyle
  createdAt: number; updatedAt: number; revision: number
}

export type BoardView = {
  board: BoardSummary; viewport: Viewport; crumbs: Crumb[]; items: Item[]; connectors: Connector[]; isProjectRoot: boolean
}
export type BoardsOverview = { spaces: BoardSummary[]; pinned: BoardSummary[]; projects: BoardSummary[]; archived: BoardSummary[] }
export type Placeable = { id: string; title: string; subtitle: string }
export type TemplateResult = { applied: boolean }

// ---- Requests ----

export type CardSpot = { itemId: string; x: number; y: number }
export type NewSpace = { id: string; title: string; parentBoardId?: string; card?: CardSpot; template?: Template; operationId?: string }
export type BoardEdit = { id: string; expectedRevision: number; title: string }
export type PinChange = { id: string; expectedRevision: number; pinned: boolean }
export type BoardOrder = { list: 'spaces' | 'pinned'; ids: string[] }
export type BoardMove = { id: string; expectedRevision: number; parentBoardId: string | null; card?: CardSpot }
export type BoardArchive = { id: string; expectedRevision: number; archived: boolean }
export type TemplateApply = { boardId: string; template: Template; operationId: string }
export type NewItem = {
  id: string; boardId: string; kind: ItemKind; x: number; y: number; width: number; height: number
  parentItemId?: string; targetId?: string; content?: unknown
  newTask?: { id: string; title: string; listId?: string; priority?: 1 | 2 | 3; dueDate?: string }
  newNote?: { id: string; title?: string; body?: string }
}
export type ItemChange = {
  id: string; expectedRevision: number; x?: number; y?: number; width?: number; height?: number; z?: number
  /** Absent keeps membership; null leaves the container. */
  parentItemId?: string | null
}
export type ItemsUpdate = { boardId: string; changes: ItemChange[] }
export type ItemContentEdit = { id: string; expectedRevision: number; content: unknown }
export type ItemsRemove = { boardId: string; items: { id: string; expectedRevision: number }[] }
export type TaskStatusChange = { taskId: string; status: 'open' | 'completed'; operationId: string }
export type InboxToCard = {
  boardId: string; itemId: string; inboxItemId: string; target: 'task' | 'note'; operationId: string
  x: number; y: number; width: number; height: number; listId?: string
}
export type PlaceableQuery = { entityType: Exclude<ReferenceKind, 'attachment'>; query: string; boardId?: string }
export type NewConnector = { id: string; boardId: string; fromItemId: string; toItemId: string; label?: string; style?: ConnectorStyle }
export type ConnectorEdit = { id: string; expectedRevision: number; label: string; style: ConnectorStyle }
export type ConnectorDelete = { id: string; expectedRevision: number }

// ---- Content shapes (mirror `boards/content.rs`) ----

export type TitledContent = { title: string }
export type LabelContent = { text: string; style: 'heading' | 'text' }
export type CodeContent = { title: string; language: string; code: string }
export type TableContent = { title: string; columns: string[]; rows: string[][] }
export const shapeForms = ['rectangle', 'rounded', 'ellipse', 'diamond'] as const
export const tones = ['neutral', 'green', 'violet', 'peach', 'blue'] as const
export type ShapeContent = { text: string; shape: typeof shapeForms[number]; tone: typeof tones[number] }
export const decisionStatuses = ['proposed', 'accepted', 'superseded'] as const
export type Decision = { id: string; title: string; detail: string; status: typeof decisionStatuses[number]; date: string | null }
export type DecisionLogContent = { title: string; entries: Decision[] }
export type ReferenceContent = { caption?: string }

export const limits = { title: 200, label: 2000, code: 20_000, columns: 20, rows: 200, cell: 500, decisions: 100, detail: 2000, caption: 500 }

// ---- Validators ----

const text = (value: unknown): value is string => typeof value === 'string'
const int = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)
const bool = (value: unknown): value is boolean => typeof value === 'boolean'
const oneOf = <T extends readonly string[]>(values: T) => (value: unknown): value is T[number] =>
  typeof value === 'string' && (values as readonly string[]).includes(value)
const arrayOf = <T>(check: (value: unknown) => value is T) => (value: unknown): value is T[] =>
  Array.isArray(value) && value.every(check)
const chars = (value: unknown, max: number, required = false): value is string =>
  text(value) && [...value].length <= max && (!required || value.trim() !== '')
const exactKeys = (value: Record<string, unknown>, keys: string[], optional: string[] = []) =>
  keys.every(key => key in value) && Object.keys(value).every(key => keys.includes(key) || optional.includes(key))

export const isItemKind = oneOf(itemKinds)
export const isReferenceKind = oneOf(referenceKinds)
export const isContainerKind = (kind: ItemKind): kind is 'group' | 'column' => kind === 'group' || kind === 'column'

export function isBoardSummary(value: unknown): value is BoardSummary {
  return object(value) && isId(value.id) && text(value.title) && nullable(isId)(value.parentBoardId)
    && (value.kind === 'project' || value.kind === 'space') && bool(value.pinned) && int(value.sortOrder) && int(value.pinOrder)
    && nullable(isId)(value.projectId) && nullable(text)(value.projectName) && int(value.cardCount) && int(value.childCount)
    && isInstant(value.updatedAt) && nullable(isInstant)(value.archivedAt) && isRevision(value.revision)
}

const isPriority = (value: unknown) => value === null || value === 1 || value === 2 || value === 3

export function isEntityView(value: unknown): value is EntityView {
  if (!object(value) || !isId(value.id)) return false
  switch (value.type) {
    case 'task': return text(value.title) && (value.status === 'open' || value.status === 'completed') && isPriority(value.priority)
      && nullable(isLocalDate)(value.dueDate) && nullable(isLocalDate)(value.plannedDate) && text(value.listName)
      && nullable(text)(value.areaColor) && nullable(isId)(value.projectId) && isRevision(value.revision)
    case 'note': return text(value.title) && text(value.excerpt) && bool(value.private) && isRevision(value.revision)
    case 'milestone': return text(value.title) && nullable(isLocalDate)(value.dueDate) && text(value.status)
      && isId(value.projectId) && text(value.projectName)
    case 'resource': return text(value.kind) && text(value.title) && nullable(text)(value.url) && nullable(text)(value.host)
      && text(value.notes) && nullable(isId)(value.attachmentId)
    case 'attachment': return text(value.name) && text(value.mimeType) && int(value.byteSize) && isInstant(value.createdAt)
    case 'board': return text(value.title) && int(value.cardCount)
    case 'project': return text(value.name) && text(value.status) && text(value.description)
    case 'inbox_item': return text(value.text) && nullable(text)(value.url) && text(value.state) && bool(value.private)
      && nullable(text)(value.attachmentName)
    case 'learning_topic': return text(value.title) && text(value.state) && text(value.nextStep)
    case 'explore_item': return text(value.title) && text(value.category) && text(value.state) && nullable(isId)(value.imageAttachmentId)
    case 'collection': return text(value.title) && int(value.resourceCount)
    default: return false
  }
}

const isGeometry = (value: Record<string, unknown>) =>
  int(value.x) && int(value.y) && int(value.width) && int(value.height) && int(value.z)

export function isItem(value: unknown): value is Item {
  if (!object(value) || !isItemKind(value.kind)) return false
  const reference = isReferenceKind(value.kind)
  const state = value.state
  return isId(value.id) && isId(value.boardId) && nullable(isId)(value.targetId) && oneOf(targetStates)(state)
    && (value.entity === null || (isEntityView(value.entity) && value.entity.type === value.kind))
    && nullable(isId)(value.parentItemId) && isGeometry(value) && isInstant(value.createdAt) && isInstant(value.updatedAt)
    && isRevision(value.revision)
    // Content cards never reference; a reference card is missing exactly when its target is gone.
    && (reference ? state !== 'content' && ((state === 'missing') === (value.targetId === null)) : state === 'content' && value.targetId === null)
}

export const isItemGeometry = (value: unknown): value is ItemGeometry =>
  object(value) && isId(value.id) && nullable(isId)(value.parentItemId) && isGeometry(value)
    && isInstant(value.updatedAt) && isRevision(value.revision)

export const isConnector = (value: unknown): value is Connector =>
  object(value) && isId(value.id) && isId(value.boardId) && isId(value.fromItemId) && isId(value.toItemId)
    && value.fromItemId !== value.toItemId && text(value.label) && oneOf(connectorStyles)(value.style)
    && isInstant(value.createdAt) && isInstant(value.updatedAt) && isRevision(value.revision)

const isCrumb = (value: unknown): value is Crumb => object(value) && isId(value.id) && text(value.title)
const isViewport = (value: unknown): value is Viewport =>
  object(value) && finite(value.x) && finite(value.y) && finite(value.zoom) && value.zoom >= .1 && value.zoom <= 4

export function isBoardView(value: unknown): value is BoardView {
  if (!object(value) || !isBoardSummary(value.board) || !arrayOf(isItem)(value.items) || !arrayOf(isConnector)(value.connectors)) return false
  const board = value.board
  const ids = new Set(value.items.map(item => item.id))
  const crumbs = value.crumbs
  return isViewport(value.viewport) && arrayOf(isCrumb)(crumbs) && crumbs.length >= 1 && crumbs.at(-1)?.id === board.id
    && bool(value.isProjectRoot) && ids.size === value.items.length
    && value.items.every(item => item.boardId === board.id)
    && value.connectors.every(connector => ids.has(connector.fromItemId) && ids.has(connector.toItemId))
}

export const isBoardsOverview = (value: unknown): value is BoardsOverview =>
  object(value) && arrayOf(isBoardSummary)(value.spaces) && arrayOf(isBoardSummary)(value.pinned)
    && arrayOf(isBoardSummary)(value.projects) && arrayOf(isBoardSummary)(value.archived)

export const isPlaceables = arrayOf((value: unknown): value is Placeable =>
  object(value) && isId(value.id) && text(value.title) && text(value.subtitle))
export const isItemGeometries = arrayOf(isItemGeometry)
export const isTemplateResult = (value: unknown): value is TemplateResult => object(value) && bool(value.applied)

// ---- Content decoders (return undefined for anything the backend would refuse) ----

export function titledContent(value: unknown): TitledContent | undefined {
  return object(value) && exactKeys(value, ['title']) && chars(value.title, limits.title, true) ? { title: value.title } : undefined
}

export function labelContent(value: unknown): LabelContent | undefined {
  return object(value) && exactKeys(value, ['text', 'style']) && chars(value.text, limits.label, true)
    && (value.style === 'heading' || value.style === 'text') ? { text: value.text, style: value.style } : undefined
}

export function codeContent(value: unknown): CodeContent | undefined {
  return object(value) && exactKeys(value, ['title', 'language', 'code']) && chars(value.title, limits.title)
    && chars(value.language, 40) && chars(value.code, limits.code)
    ? { title: value.title, language: value.language, code: value.code } : undefined
}

export function tableContent(value: unknown): TableContent | undefined {
  if (!object(value) || !exactKeys(value, ['title', 'columns', 'rows']) || !chars(value.title, limits.title)) return
  const { columns, rows } = value
  if (!Array.isArray(columns) || columns.length < 1 || columns.length > limits.columns || !columns.every(column => chars(column, 100))) return
  if (!Array.isArray(rows) || rows.length > limits.rows) return
  if (!rows.every(row => Array.isArray(row) && row.length === columns.length && row.every(cell => chars(cell, limits.cell)))) return
  return { title: value.title, columns: columns as string[], rows: rows as string[][] }
}

export function shapeContent(value: unknown): ShapeContent | undefined {
  return object(value) && exactKeys(value, ['text', 'shape', 'tone']) && chars(value.text, limits.title)
    && oneOf(shapeForms)(value.shape) && oneOf(tones)(value.tone)
    ? { text: value.text, shape: value.shape, tone: value.tone } : undefined
}

const isDecision = (value: unknown): value is Decision =>
  object(value) && exactKeys(value, ['id', 'title', 'status'], ['detail', 'date']) && isId(value.id)
    && chars(value.title, limits.title, true) && (value.detail === undefined || chars(value.detail, limits.detail))
    && oneOf(decisionStatuses)(value.status) && (value.date === undefined || nullable(isLocalDate)(value.date))

export function decisionLogContent(value: unknown): DecisionLogContent | undefined {
  if (!object(value) || !exactKeys(value, ['title', 'entries']) || !chars(value.title, limits.title, true)) return
  const entries = value.entries
  if (!Array.isArray(entries) || entries.length > limits.decisions || !entries.every(isDecision)) return
  if (new Set(entries.map(entry => entry.id)).size !== entries.length) return
  return { title: value.title, entries: entries.map(entry => ({ ...entry, detail: entry.detail ?? '', date: entry.date ?? null })) }
}

export function referenceContent(value: unknown): ReferenceContent | undefined {
  if (!object(value) || !exactKeys(value, [], ['caption'])) return
  if (value.caption !== undefined && !chars(value.caption, limits.caption)) return
  return value.caption ? { caption: value.caption } : {}
}

/** Validates content for a kind like the backend does. */
export function validContent(kind: ItemKind, value: unknown): boolean {
  switch (kind) {
    case 'group': case 'column': return titledContent(value) !== undefined
    case 'label': return labelContent(value) !== undefined
    case 'code': return codeContent(value) !== undefined
    case 'table': return tableContent(value) !== undefined
    case 'shape': return shapeContent(value) !== undefined
    case 'decision_log': return decisionLogContent(value) !== undefined
    default: return referenceContent(value) !== undefined
  }
}

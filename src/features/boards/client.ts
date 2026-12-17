import { isTask, type Task } from '../../lib/contracts'
import { command, isNull } from '../../lib/native'
import {
  isBoardSummary, isBoardView, isBoardsOverview, isConnector, isItem, isItemGeometries, isPlaceables, isTemplateResult,
  type BoardArchive, type BoardEdit, type BoardMove, type BoardOrder, type BoardSummary, type BoardView, type BoardsOverview,
  type Connector, type ConnectorDelete, type ConnectorEdit, type InboxToCard, type Item, type ItemContentEdit, type ItemGeometry,
  type ItemsRemove, type ItemsUpdate, type NewConnector, type NewItem, type NewSpace, type PinChange, type Placeable,
  type PlaceableQuery, type TaskStatusChange, type TemplateApply, type TemplateResult, type Viewport,
} from './contracts'

/** Board commands (owner: Agent I). */
export const boardClient = {
  overview: () => command<BoardsOverview>('get_boards', undefined, isBoardsOverview),
  view: (id: string) => command<BoardView>('get_board', { id }, isBoardView),
  create: (board: NewSpace) => command<BoardSummary>('create_board', { board }, isBoardSummary),
  rename: (edit: BoardEdit) => command<BoardSummary>('rename_board', { edit }, isBoardSummary),
  setPinned: (change: PinChange) => command<BoardSummary>('set_board_pinned', { change }, isBoardSummary),
  reorder: (order: BoardOrder) => command<null>('reorder_boards', { order }, isNull),
  move: (request: BoardMove) => command<BoardSummary>('move_board', { request }, isBoardSummary),
  setArchived: (change: BoardArchive) => command<BoardSummary>('set_board_archived', { change }, isBoardSummary),
  saveViewport: (id: string, viewport: Viewport) => command<null>('save_board_viewport', { id, viewport }, isNull),
  applyTemplate: (request: TemplateApply) => command<TemplateResult>('apply_board_template', { request }, isTemplateResult),
  createItem: (item: NewItem) => command<Item>('create_board_item', { item }, isItem),
  updateItems: (update: ItemsUpdate) => command<ItemGeometry[]>('update_board_items', { update }, isItemGeometries),
  editItem: (edit: ItemContentEdit) => command<Item>('edit_board_item', { edit }, isItem),
  removeItems: (request: ItemsRemove) => command<null>('remove_board_items', { request }, isNull),
  setTaskStatus: (change: TaskStatusChange) => command<Task>('set_board_task_status', { change }, isTask),
  convertInbox: (request: InboxToCard) => command<Item>('convert_inbox_to_card', { request }, isItem),
  placeable: (query: PlaceableQuery) => command<Placeable[]>('get_placeable', { query }, isPlaceables),
  createConnector: (connector: NewConnector) => command<Connector>('create_board_connector', { connector }, isConnector),
  editConnector: (edit: ConnectorEdit) => command<Connector>('edit_board_connector', { edit }, isConnector),
  deleteConnector: (request: ConnectorDelete) => command<null>('delete_board_connector', { request }, isNull),
}

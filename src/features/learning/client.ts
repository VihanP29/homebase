import { isId } from '../../lib/contracts'
import { command } from '../../lib/native'
import {
  isFlag, isInboxTopicConversion, isLearningItem, isLearningOverview, isLearningSettings, isPathSummary, isQueue,
  isSession, isTopicDetail, isTopicRefs, isTopicSummary,
  type InboxToTopic, type InboxTopicConversion, type ItemDelete, type ItemEdit, type KnowledgeBoard, type LearningItem,
  type LearningOverview, type LearningSettings, type NewItem, type NewPath, type NewTopic, type NoteCapture, type NoteLink,
  type PathArchive, type PathEdit, type PathSummary, type ProjectLink, type QueueChange, type QueueOrder,
  type ResourceLink, type Session, type SessionDiscard, type SessionSave, type SessionStart, type SettingsEdit,
  type StateChange, type TopicArchive, type TopicDetail, type TopicEdit, type TopicLink, type TopicRef, type TopicSummary,
} from './contracts'

const isTopicIdOrNull = (value: unknown): value is string | null => value === null || isId(value)

/** Learning commands (owner: Agent K). Every reply is checked by its guard. */
export const learningClient = {
  overview: () => command<LearningOverview>('get_learning', undefined, isLearningOverview),
  detail: (id: string) => command<TopicDetail>('get_learning_topic', { id }, isTopicDetail),
  projectTopics: (projectId: string) => command<TopicRef[]>('get_project_topics', { projectId }, isTopicRefs),
  inboxTopic: (itemId: string) => command<string | null>('get_inbox_topic', { itemId }, isTopicIdOrNull),
  create: (topic: NewTopic) => command<TopicSummary>('create_learning_topic', { topic }, isTopicSummary),
  edit: (edit: TopicEdit) => command<TopicSummary>('edit_learning_topic', { edit }, isTopicSummary),
  setState: (change: StateChange) => command<TopicSummary>('set_learning_topic_state', { change }, isTopicSummary),
  setArchived: (change: TopicArchive) => command<TopicSummary>('set_learning_topic_archived', { change }, isTopicSummary),
  setQueued: (change: QueueChange) => command<string[]>('set_learning_topic_queued', { change }, isQueue),
  reorderQueue: (order: QueueOrder) => command<string[]>('reorder_learning_queue', { order }, isQueue),
  createBoard: (request: KnowledgeBoard) => command<TopicSummary>('create_knowledge_board', { request }, isTopicSummary),
  linkProject: (link: ProjectLink) => command<boolean>('link_learning_topic_project', { link }, isFlag),
  linkResource: (link: ResourceLink) => command<boolean>('link_learning_topic_resource', { link }, isFlag),
  linkTopic: (link: TopicLink) => command<boolean>('link_learning_topics', { link }, isFlag),
  captureNote: (capture: NoteCapture) => command<boolean>('capture_learning_note', { capture }, isFlag),
  linkNote: (link: NoteLink) => command<boolean>('link_learning_note', { link }, isFlag),
  createItem: (item: NewItem) => command<LearningItem>('create_learning_item', { item }, isLearningItem),
  editItem: (edit: ItemEdit) => command<LearningItem>('edit_learning_item', { edit }, isLearningItem),
  deleteItem: (request: ItemDelete) => command<boolean>('delete_learning_item', { request }, isFlag),
  createPath: (path: NewPath) => command<PathSummary>('create_learning_path', { path }, isPathSummary),
  editPath: (edit: PathEdit) => command<PathSummary>('edit_learning_path', { edit }, isPathSummary),
  setPathArchived: (change: PathArchive) => command<PathSummary>('set_learning_path_archived', { change }, isPathSummary),
  startSession: (start: SessionStart) => command<Session>('start_learning_session', { start }, isSession),
  saveSession: (save: SessionSave) => command<Session>('save_learning_session', { save }, isSession),
  finishSession: (finish: SessionSave) => command<Session>('finish_learning_session', { finish }, isSession),
  discardSession: (discard: SessionDiscard) => command<boolean>('discard_learning_session', { discard }, isFlag),
  editSettings: (edit: SettingsEdit) => command<LearningSettings>('edit_learning_settings', { edit }, isLearningSettings),
  convertInbox: (request: InboxToTopic) =>
    command<InboxTopicConversion>('convert_inbox_to_topic', { request }, isInboxTopicConversion),
}

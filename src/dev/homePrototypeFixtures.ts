import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { routes } from '../app/routes'
import type { CalendarEvent, Occurrence } from '../features/calendar/contracts'
import type { InboxItem, NewCapture } from '../features/capture/contracts'
import type { FeedbackInput, Rediscovery } from '../features/freetime/contracts'
import type { Layout, LayoutDraft, LayoutReset, LayoutWidget, Navigation, Rect } from '../features/home/contract'
import type { LearningOverview, SessionStart, TopicSummary } from '../features/learning/contracts'
import type { ProjectSummary } from '../features/projects/contracts'
import type { TimeBlock } from '../features/schedule/contracts'
import type { SearchRequest, SearchResult } from '../features/search/contracts'
import type { WeatherView } from '../features/weather/client'
import type { Area, NewTask, StatusChange, Task, TaskOverview, Theme } from '../lib/contracts'
import { today as localToday } from '../lib/time'
import { widgetType } from '../widgets/catalog'

const id = (index: number) => `be6a5700-0000-4000-8000-${String(index).padStart(12, '0')}`
const rect = (x: number, y: number, w: number, h: number): Rect => ({ x, y, w, h })

function widget(index: number, typeId: string, wide: Rect, compact: Rect, config: Record<string, unknown> = {}): LayoutWidget {
  const type = widgetType(typeId)
  if (!type) throw new Error(`Unknown prototype widget: ${typeId}`)
  return {
    id: id(index), typeId, configVersion: type.version, config: { ...type.defaultConfig(), ...config },
    collapsed: false, pinned: false, placements: { wide, compact },
  }
}

function defaultWidgets() {
  return [
    widget(2, 'today-focus', rect(0, 0, 5, 7), rect(0, 0, 3, 7), { title: 'Today’s focus', limit: 5 }),
    widget(3, 'itinerary', rect(5, 0, 4, 7), rect(3, 0, 3, 7), { title: 'Today’s itinerary' }),
    widget(4, 'weather', rect(9, 0, 3, 5), rect(0, 14, 3, 5), { hourly: false }),
    widget(5, 'quick-capture', rect(9, 5, 3, 4), rect(3, 14, 3, 5)),
    widget(6, 'active-projects', rect(0, 7, 5, 7), rect(0, 7, 3, 7), { limit: 3 }),
    widget(7, 'continue-learning', rect(5, 7, 4, 7), rect(3, 7, 3, 7), { limit: 3 }),
    widget(8, 'rediscovery', rect(9, 9, 3, 5), rect(0, 19, 6, 5), { limit: 1 }),
  ]
}

/** Isolated representative data. Writes last only as long as this browser session stays loaded. */
export function installHomeFixtures(theme: Theme) {
  const today = localToday()
  const now = Date.now()
  const day = 86_400_000
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const instant = (time: string) => new Date(`${today}T${time}`).getTime()
  const timestamps = { createdAt: now - day * 12, updatedAt: now, revision: 0 }

  let layout: Layout = { id: id(1), name: 'Home', revision: 0, widgets: defaultWidgets() }
  let navigation: Navigation = { items: routes.map(route => ({ key: route.id, hidden: false })) }

  const areaData = [
    { name: 'Classes', color: 'classes' }, { name: 'Studio', color: 'projects' },
    { name: 'Personal', color: 'personal' }, { name: 'Life admin', color: 'life_admin' },
  ] as const
  const areas: Area[] = areaData.map((area, i) => ({ ...area, id: id(20 + i), sortOrder: i, revision: 0 }))
  const lists = areas.map((area, i) => ({
    id: id(30 + i), areaId: area.id, areaName: area.name, name: area.name, sortOrder: i, revision: 0,
  }))
  const makeTask = (task: NewTask): Task => ({
    id: task.id, title: task.title, listId: task.listId ?? lists[0].id, notes: task.notes ?? '',
    status: 'open', priority: task.priority ?? null, dueDate: task.dueDate ?? null, plannedDate: task.plannedDate ?? null,
    completedAt: null, ...timestamps, parentTaskId: null, estimateMinutes: null, someday: false, stage: 'todo', tags: [],
  })
  const tasks: TaskOverview = { areas, lists, tags: [], dependencies: [], tasks: [
    makeTask({ id: id(40), listId: lists[0].id, title: 'Submit systems lab', dueDate: today }),
    makeTask({ id: id(41), listId: lists[1].id, title: 'Review trail map sketches', plannedDate: today }),
    makeTask({ id: id(42), listId: lists[2].id, title: 'Pick up climbing shoes', plannedDate: today }),
    { ...makeTask({ id: id(43), listId: lists[3].id, title: 'Send rent payment', dueDate: today }),
      status: 'completed', completedAt: now - 3_600_000 },
  ] }

  const occurrences: Occurrence[] = [
    { title: 'Systems lecture', location: 'Room 204', start: '09:00', end: '10:00', areaId: areas[0].id },
    { title: 'Climbing gym', location: '', start: '17:30', end: '18:30', areaId: areas[2].id },
  ].map((item, i) => ({
    eventId: id(50 + i), occurrenceDate: today, title: item.title, notes: '', location: item.location, areaId: item.areaId,
    taskId: null, allDay: false, timeZone, startDate: today, endDate: today, startTime: item.start, endTime: item.end,
    startMs: instant(item.start), endMs: instant(item.end), recurring: false, overridden: false, revision: 0,
  }))
  const blocks: TimeBlock[] = [
    { title: 'Trail map design', start: '11:00', end: '12:00', areaId: areas[1].id },
    { title: 'Read storage notes', start: '14:00', end: '14:45', areaId: null },
  ].map((item, i) => ({
    id: id(60 + i), title: item.title, taskId: null, areaId: item.areaId, kind: 'focus',
    startMs: instant(item.start), endMs: instant(item.end), timeZone, localDate: today, startTime: item.start,
    durationMinutes: (instant(item.end) - instant(item.start)) / 60_000, notes: '', status: 'planned', revision: 0,
  }))
  const projects: ProjectSummary[] = [
    { name: 'Trail Atlas', action: tasks.tasks[1].title, percent: 68 },
    { name: 'Reading Room', action: 'Outline the collection views', percent: 42 },
    { name: 'Studio portfolio', action: 'Select three case studies', percent: 25 },
  ].map((project, i) => ({
    id: id(72 + i), boardId: id(80 + i), name: project.name, description: '', status: 'active', areaId: areas[1].id,
    coverAttachmentId: null, progressMode: 'manual', manualProgress: project.percent, pinnedTaskId: null,
    sortOrder: i, ...timestamps, archivedAt: null,
    progress: { mode: 'manual', done: 0, total: 0, percent: project.percent }, currentMilestone: null,
    nextAction: { taskId: i === 0 ? tasks.tasks[1].id : id(85 + i), title: project.action, priority: null, dueDate: null, pinned: false },
    openTasks: 1, completedTasks: 0, openMilestones: 0, completedMilestones: 0, resourceCount: 0, lastWorkedAt: now - day,
  }))
  const topics: TopicSummary[] = [
    { title: 'Database internals', nextStep: 'Sketch a B-tree page split', category: 'Engineering' },
    { title: 'Cartographic design', nextStep: 'Compare three contour maps', category: 'Design' },
    { title: 'Field recording', nextStep: 'Try a quiet-room mic test', category: 'Audio' },
  ].map((topic, i) => ({
    ...topic, id: id(90 + i), description: '', motivation: '', state: 'in_progress', understanding: '',
    interestLevel: null, estimatedMinutes: null, boardId: null, areaId: null, queuePosition: null,
    lastSessionAt: now - day * (i + 1), sortOrder: i, ...timestamps, archivedAt: null,
    openQuestions: 0, answeredQuestions: 0, exercisesDone: 0, exercisesTotal: 0, milestonesReached: 0, milestonesTotal: 0,
    resourceCount: 0, projectCount: 0, sessionCount: 1,
    latestSession: { id: id(100 + i), startedAt: now - day * (i + 1) - 1_800_000, endedAt: now - day * (i + 1),
      minutes: 30, nextStep: topic.nextStep },
  }))
  const learning: LearningOverview = {
    topics, queue: [], continueLearning: topics.map(topic => topic.id), queueResources: [],
    paths: [], openSession: null, settings: { showProgress: false, revision: 0 },
  }
  const rediscovery: Rediscovery = {
    enabled: true, frequency: 'sometimes', total: 1, items: [{
      entity: { entityType: 'explore_item', entityId: id(110) }, title: 'Coastal sketching walk',
      description: '', category: 'hobby', categoryLabel: 'Outdoor idea', activity: 'go_out', group: 'ideas',
      minutes: 35, location: null, url: null, costLevel: null, savedAt: now - day * 31, lastSeenAt: null,
      score: 12, reasons: [], why: 'Saved for a free afternoon', revision: 0,
    }],
  }
  const weather: WeatherView = {
    settings: { enabled: true, placeName: 'Portland', latitude: 45.52, longitude: -122.68,
      units: 'imperial', updatedAt: now, revision: 0 },
    status: 'ready', freshness: 'fresh', fetchedAt: now, lastError: null,
    forecast: { current: { time: `${today}T09:00`, temperature: 48, code: 2, apparentTemperature: null,
      windSpeed: null, humidity: null }, hourly: [], daily: [] },
    attribution: { text: 'Weather data by Open-Meteo.com', url: 'https://open-meteo.com/' },
  }
  const inbox: InboxItem[] = []

  // The native shell normally supplies this marker. The adapter below owns every preview command.
  Object.defineProperty(window, 'isTauri', { value: true, configurable: true })
  mockWindows('main')
  mockIPC((command, raw) => {
    const args = raw as Record<string, unknown> | undefined
    switch (command) {
      case 'get_settings': return { theme, recordActivity: false, revision: 0 }
      case 'get_layout': return layout
      case 'save_layout':
      case 'reset_layout': {
        const request = (args?.draft ?? args?.reset) as LayoutDraft | LayoutReset
        if (request.layoutId !== layout.id || request.expectedRevision !== layout.revision) {
          throw { code: 'conflict', retryable: false }
        }
        layout = { ...layout, revision: layout.revision + 1, widgets: 'widgets' in request ? request.widgets : defaultWidgets() }
        return layout
      }
      case 'get_navigation': return navigation
      case 'save_navigation': return navigation = args?.navigation as Navigation
      case 'get_tasks': return { ...tasks, tasks: [...tasks.tasks] }
      case 'create_task': {
        const task = makeTask(args?.task as NewTask)
        tasks.tasks.push(task)
        return task
      }
      case 'set_task_status': {
        const change = args?.change as StatusChange
        const index = tasks.tasks.findIndex(task => task.id === change.id)
        if (index < 0) throw { code: 'not_found', retryable: false }
        const task = tasks.tasks[index]
        const updated = { ...task, status: change.status, completedAt: change.status === 'completed' ? Date.now() : null,
          updatedAt: Date.now(), revision: task.revision + 1 }
        tasks.tasks[index] = updated
        return updated
      }
      case 'get_task_history':
      case 'get_task_time_blocks':
      case 'get_task_calendar_events': return []
      case 'get_calendar_occurrences': return { occurrences, truncated: false }
      case 'get_calendar_event': {
        const event = occurrences.find(item => item.eventId === args?.id)
        if (!event) return null
        const result: CalendarEvent = { ...event, id: event.eventId, recurrence: null, exceptions: [],
          icsUid: null, importedAt: null, ...timestamps }
        return result
      }
      case 'get_time_blocks': return blocks
      case 'get_projects': return { projects }
      case 'get_project': {
        const summary = projects.find(project => project.id === args?.id)
        if (!summary) throw { code: 'not_found', retryable: false }
        return { summary, milestones: [], tasks: [], backlog: [], objectives: [], phases: [], decisions: [],
          notes: [], resources: [], activity: [] }
      }
      case 'search': {
        const request = args?.request as SearchRequest
        const terms = request.query.toLowerCase().split(/\s+/)
        const results: SearchResult[] = []
        const add = (entityType: string, entityId: string, title: string) => {
          if (terms.every(term => title.toLowerCase().includes(term))) {
            results.push({ entityType, entityId, title, titleSegments: [{ text: title, highlight: false }], snippet: null })
          }
        }
        tasks.tasks.forEach(task => add('task', task.id, task.title))
        inbox.forEach(item => add('inbox_item', item.id, item.text ?? item.url ?? 'Capture'))
        projects.forEach(project => add('project', project.id, project.name))
        topics.forEach(topic => add('learning_topic', topic.id, topic.title))
        return results.slice(0, request.limit)
      }
      case 'get_learning': return { ...learning }
      case 'get_learning_topic': {
        const summary = topics.find(topic => topic.id === args?.id)
        if (!summary) throw { code: 'not_found', retryable: false }
        return { summary, items: [], prerequisites: [], dependents: [], related: [], resources: [], projects: [], notes: [], paths: [], sessions: [] }
      }
      case 'start_learning_session': {
        const start = args?.start as SessionStart
        const topic = topics.find(item => item.id === start.topicId)
        if (!topic) throw { code: 'not_found', retryable: false }
        learning.openSession = { id: start.id, topicId: topic.id, topicTitle: topic.title, resumedFromId: topic.latestSession?.id ?? null,
          startingPoint: topic.nextStep, startedAt: Date.now(), endedAt: null, notes: '', insights: '', questionsRemaining: '',
          nextStep: topic.nextStep, topicIds: [], resourceIds: [], ...timestamps, minutes: null }
        return learning.openSession
      }
      case 'get_rediscovery': return { ...rediscovery, items: [...rediscovery.items] }
      case 'record_recommendation_feedback': {
        const feedback = args?.feedback as FeedbackInput
        if (feedback.kind === 'snoozed' || feedback.kind === 'hidden') {
          rediscovery.items = []
          rediscovery.total = 0
        }
        return { changed: true }
      }
      case 'get_weather': return { ...weather }
      case 'refresh_weather': weather.fetchedAt = Date.now(); return true
      case 'get_inbox': return { items: [...inbox], tags: [] }
      case 'get_capture_destinations': return { lists, tags: [] }
      case 'capture_item': {
        const capture = args?.capture as NewCapture
        const capturedAt = Date.now()
        const item: InboxItem = { id: capture.id, text: capture.text ?? null, url: capture.url ?? null,
          attachment: null, source: capture.source, capturedAt, state: 'inbox', privacy: capture.privacy ?? 'standard',
          tags: [], conversion: null, updatedAt: capturedAt, revision: 0 }
        inbox.unshift(item)
        return { item, duplicate: null, created: true }
      }
      default: throw { code: 'unavailable', retryable: false }
    }
  }, { shouldMockEvents: true })
}

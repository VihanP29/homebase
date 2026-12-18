import type { LearningOverview, Session, TopicDetail, TopicSummary } from '../features/learning/contracts'

// Synthetic learning fixtures shared by the learning tests.
export const id = (n: number) => `7a2d3b50-0000-4000-8000-${String(n).padStart(12, '0')}`
export const at = 1_800_000_000_000

export const topic = (n: number, patch: Partial<TopicSummary> = {}): TopicSummary => ({
  id: id(n), title: `Topic ${n}`, description: 'How storage engines lay out pages', motivation: 'Build a database',
  category: 'Systems', state: 'curious', understanding: '', nextStep: '', interestLevel: 4, estimatedMinutes: 120,
  boardId: null, areaId: null, queuePosition: null, lastSessionAt: null, sortOrder: n, createdAt: at, updatedAt: at,
  archivedAt: null, revision: 0, openQuestions: 1, answeredQuestions: 0, exercisesDone: 1, exercisesTotal: 2,
  milestonesReached: 0, milestonesTotal: 2, resourceCount: 1, projectCount: 0, sessionCount: 0, latestSession: null,
  ...patch,
})

export const session = (n: number, patch: Partial<Session> = {}): Session => ({
  id: id(n), topicId: id(1), topicTitle: 'Topic 1', resumedFromId: null, startingPoint: '', startedAt: at,
  endedAt: at + 45 * 60_000, notes: 'Pages and slots', insights: '', questionsRemaining: '', nextStep: 'Compare index types',
  topicIds: [], resourceIds: [], createdAt: at, updatedAt: at, revision: 1, minutes: 45, ...patch,
})

export const overview = (patch: Partial<LearningOverview> = {}): LearningOverview => ({
  topics: [
    topic(1, { state: 'in_progress', lastSessionAt: at, sessionCount: 1, nextStep: 'Compare index types',
      latestSession: { id: id(51), startedAt: at, endedAt: at + 45 * 60_000, minutes: 45, nextStep: 'Resume at clustered indexes' } }),
    topic(2, { state: 'queued', queuePosition: 1, title: 'Vector databases' }),
    topic(3, { state: 'completed', title: 'Go concurrency' }),
    topic(4, { archivedAt: at, title: 'Old interest' }),
  ],
  queue: [id(2)], continueLearning: [id(1)],
  queueResources: [{ resourceId: id(61), title: 'How databases store data', url: 'https://video.example/db', contentType: 'video', readingStatus: 'unread', topicId: id(2) }],
  paths: [{ id: id(71), title: 'Database foundations', description: 'In order', sortOrder: 1, createdAt: at, updatedAt: at,
    archivedAt: null, revision: 0, topicIds: [id(3), id(1)], nextTopicId: id(1) }],
  openSession: null, settings: { showProgress: false, revision: 0 }, ...patch,
})

export const detail = (patch: Partial<TopicDetail> = {}): TopicDetail => ({
  summary: overview().topics[0],
  items: [
    { id: id(81), topicId: id(1), kind: 'question', text: 'How does a buffer pool work?', details: '', doneAt: null, sortOrder: 1, createdAt: at, updatedAt: at, revision: 0 },
    { id: id(82), topicId: id(1), kind: 'exercise', text: 'Implement a page cache', details: 'Measure hits', doneAt: null, sortOrder: 2, createdAt: at, updatedAt: at, revision: 0 },
    { id: id(83), topicId: id(1), kind: 'milestone', text: 'Read chapter 3', details: '', doneAt: at, sortOrder: 3, createdAt: at, updatedAt: at, revision: 1 },
  ],
  prerequisites: [{ id: id(3), title: 'Go concurrency', state: 'completed', archived: false }],
  dependents: [], related: [{ id: id(2), title: 'Vector databases', state: 'queued', archived: false }],
  resources: [{ id: id(61), kind: 'link', title: 'How databases store data', url: 'https://video.example/db', contentType: 'video', readingStatus: 'unread', archived: false }],
  projects: [{ id: id(91), name: 'Storage engine', archived: false }],
  notes: [{ id: id(92), title: 'Slotted pages', excerpt: 'Slotted pages keep offsets', private: false, updatedAt: at }],
  paths: [{ id: id(71), title: 'Database foundations' }],
  sessions: [session(51)], ...patch,
})

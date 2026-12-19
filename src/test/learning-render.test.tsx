import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { learningKey, learningOverviewKey, projectTopicsKey, topicKey } from '../features/learning/query'
import LearningPage, { LearningOverviewPage } from '../features/learning/LearningPage'
import { TopicView } from '../features/learning/TopicView'
import { continueLearningWidget, learningQueueWidget } from '../features/learning/widgets'
import { ConvertToTopicButton, ProjectTopics, TopicConversionInfo } from '../features/learning/wiring'
import type { InboxItem } from '../features/capture/contracts'
import { at, detail, id, overview, session } from './learning-fixtures'

// Render smoke tests: every learning surface renders synthetic data and the
// interactive controls it promises, plus its loading and empty states.
function render(node: ReactNode, seed?: (client: QueryClient) => void) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  seed?.(client)
  return renderToString(<QueryClientProvider client={client}>{node}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

const seeded = (patch = {}) => (client: QueryClient) => {
  client.setQueryData(learningOverviewKey, overview(patch))
  client.setQueryData(topicKey(id(1)), detail())
}

describe('learning surfaces render', () => {
  const saved = globalThis.location
  beforeAll(() => { Object.assign(globalThis, { location: { hash: '#learning' } }) })
  afterAll(() => { Object.assign(globalThis, { location: saved }) })

  it('renders the topic library with filters, cards and the add tile', () => {
    const html = render(<LearningPage />, seeded())
    for (const text of ['Learning', '+ Topic', 'role="tablist"', 'Topic library', 'Queue', 'Continue learning', 'Paths',
      'Topic 1', 'Vector databases', 'Add topic', 'In progress', 'Archived<span class="tab-count"> 1']) {
      expect(html).toContain(text)
    }
    expect(html).toContain(`href="#learning/${id(1)}"`)
    expect(html).not.toContain('Old interest')
    // Progress is opt-in: no bar or percentage by default.
    expect(html).not.toContain('role="progressbar"')
    expect(render(<LearningPage />, seeded({ settings: { showProgress: true, revision: 1 } }))).toContain('role="progressbar"')
  })

  it('renders queue, continue and paths views', () => {
    const queue = render(<LearningOverviewPage initialView="queue" />, seeded())
    for (const text of ['Up next', 'Move Vector databases up', 'Remove Vector databases from the queue', 'Resources to look at',
      'How databases store data', 'Add a topic to the queue']) expect(queue).toContain(text)
    const resume = render(<LearningOverviewPage initialView="continue" />, seeded())
    expect(resume).toContain('Resume at clustered indexes')
    expect(resume).toContain('▶ Resume')
    const paths = render(<LearningOverviewPage initialView="paths" />, seeded())
    for (const text of ['Database foundations', '+ Path', 'next up', 'Edit path Database foundations']) expect(paths).toContain(text)
  })

  it('shows loading, error-free empty states', () => {
    expect(render(<LearningPage />)).toContain('Loading learning…')
    const empty = overview({ topics: [], queue: [], continueLearning: [], queueResources: [], paths: [] })
    const seed = (client: QueryClient) => client.setQueryData(learningOverviewKey, empty)
    expect(render(<LearningOverviewPage initialView="queue" />, seed)).toContain('The queue is empty')
    expect(render(<LearningOverviewPage initialView="continue" />, seed)).toContain('Nothing in progress')
    expect(render(<LearningOverviewPage initialView="paths" />, seed)).toContain('No paths yet')
  })

  it('renders every topic tab with its properties and controls', () => {
    const tab = (initial: Parameters<typeof TopicView>[0]['initialTab'], patch = {}) =>
      render(<TopicView topicId={id(1)} initialTab={initial} />, seeded(patch))
    const page = tab('overview')
    for (const text of ['Learning', 'Topic 1', 'Edit topic', 'Archive', 'Add to queue', 'Continue learning',
      'Resume at clustered indexes', 'Questions to investigate', 'How does a buffer pool work?', 'Add a question', 'Exercises',
      'Implement a page cache', 'Milestones', 'Why learn this?', 'Build a database', 'Saved resources', 'Builds on', 'Go concurrency',
      'Related topics', 'Session history', '45 min', 'Storage engine', 'Learning preferences', 'Deadline', 'no due dates',
      'Database foundations', '▶ Resume']) expect(page).toContain(text)
    expect(tab('resources')).toContain('+ Link resource')
    expect(tab('notes')).toContain('Slotted pages')
    expect(tab('sessions')).toContain('Compare index types')
    expect(tab('board')).toContain('Create knowledge board')
    expect(render(<TopicView topicId={id(1)} initialTab="overview" />)).toContain('Loading topic…')
  })

  it('shows the session panel with a timer while a session is open', () => {
    const open = session(52, { endedAt: null, minutes: null, startingPoint: 'Resume at clustered indexes', resumedFromId: id(51) })
    const html = render(<TopicView topicId={id(1)} initialTab="overview" />, seeded({ openSession: open }))
    for (const text of ['Learning session', 'Resumed from: ', 'Notes', 'Insights', 'Questions remaining', 'Next step',
      'Other topics covered', 'Resources used', 'Finish session', 'Discard…']) expect(html).toContain(text)
    // Another topic's page offers a way back instead of a second session.
    expect(render(<LearningPage />, seeded({ openSession: { ...open, topicId: id(2), topicTitle: 'Vector databases' } })))
      .toContain('Open session')
  })

  it('links a converted capture to the topic it became', () => {
    const capture = id(70)
    const linked = render(<TopicConversionInfo itemId={capture} />, client => {
      seeded()(client)
      client.setQueryData([...learningKey, 'inbox', capture], id(2))
    })
    expect(linked).toContain('Turned into a learning topic.')
    expect(linked).toContain(`href="#learning/${id(2)}"`)
    expect(linked).toContain('Open “Vector databases”')
    const other = render(<TopicConversionInfo itemId={capture} />, client => client.setQueryData([...learningKey, 'inbox', capture], null))
    expect(other).toBe('')
  })

  it('renders the Home widgets and wiring components', () => {
    expect(render(<learningQueueWidget.View config={{ title: 'Q', limit: 5 }} />, seeded())).toContain('Vector databases')
    const resume = render(<continueLearningWidget.View config={{ title: 'C', limit: 3 }} />, seeded())
    expect(resume).toContain('Topic 1')
    expect(resume).toContain('Resume')
    expect(render(<learningQueueWidget.View config={{ title: 'Q', limit: 5 }} />)).toContain('Loading queue…')
    const empty = (client: QueryClient) => client.setQueryData(learningOverviewKey, overview({ queue: [], continueLearning: [] }))
    expect(render(<learningQueueWidget.View config={{ title: 'Q', limit: 5 }} />, empty)).toContain('queue is empty')
    const item = { id: id(41), text: 'Learn CRDTs', url: null, attachment: null, source: 'inbox', capturedAt: at, state: 'inbox',
      privacy: 'standard', tags: [], conversion: null, updatedAt: at, revision: 0 } as InboxItem
    expect(render(<ConvertToTopicButton item={item} />)).toContain('Learning topic…')
    const project = (client: QueryClient) => {
      seeded()(client)
      client.setQueryData(projectTopicsKey(id(91)), [{ id: id(1), title: 'Topic 1', state: 'in_progress', archived: false }])
    }
    const topics = render(<ProjectTopics projectId={id(91)} />, project)
    expect(topics).toContain('Learning topics')
    expect(topics).toContain('Unlink Topic 1')
    expect(topics).toContain('Link a learning topic')
  })
})

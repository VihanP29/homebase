import { describe, expect, it } from 'vitest'
import {
  isInboxTopicConversion, isLearningOverview, isPathSummary, isSession, isTopicDetail, isTopicSummary,
} from '../features/learning/contracts'
import {
  editFrom, elapsedLabel, fieldsFrom, filterCounts, lastSessionLabel, minutesLabel, moveInQueue, optionalProgress,
  parseLearningParam, parseLearningView, sameFields, stoppingPoint, toggle, topicParam, topicsInFilter, validOptional,
} from '../features/learning/rules'
import { canConvertToTopic, suggestedTitle } from '../features/learning/wiring'
import { continueLearningWidget, learningQueueWidget } from '../features/learning/widgets'
import { at, detail, id, overview, session, topic } from './learning-fixtures'

describe('learning contracts', () => {
  it('accepts valid records and rejects drift', () => {
    expect(isTopicSummary(topic(1))).toBe(true)
    expect(isTopicSummary({ ...topic(1), extra: true })).toBe(false)
    expect(isTopicSummary({ ...topic(1), state: 'mastered' })).toBe(false)
    expect(isTopicSummary({ ...topic(1), title: ' ' })).toBe(false)
    expect(isTopicSummary({ ...topic(1), interestLevel: 6 })).toBe(false)
    expect(isTopicSummary({ ...topic(1), exercisesDone: 3 })).toBe(false)
    expect(isTopicSummary({ ...topic(1), dueDate: '2027-01-01' })).toBe(false)
    expect(isSession(session(1))).toBe(true)
    expect(isSession(session(1, { endedAt: null }))).toBe(false)
    expect(isSession(session(1, { endedAt: null, minutes: null }))).toBe(true)
    expect(isSession(session(1, { endedAt: at - 1 }))).toBe(false)
    expect(isPathSummary(overview().paths[0])).toBe(true)
    expect(isPathSummary({ ...overview().paths[0], nextTopicId: id(9) })).toBe(false)
    expect(isLearningOverview(overview())).toBe(true)
    expect(isLearningOverview(overview({ queue: [id(99)] }))).toBe(false)
    expect(isTopicDetail(detail())).toBe(true)
    expect(isTopicDetail(detail({ items: [{ ...detail().items[0], topicId: id(2) }] }))).toBe(false)
    expect(isTopicDetail(detail({ resources: [{ ...detail().resources[0], url: null }] }))).toBe(false)
    expect(isInboxTopicConversion({ itemId: id(1), operationId: id(2), topicId: id(3), convertedAt: at, topic: topic(3), created: true })).toBe(true)
    expect(isInboxTopicConversion({ itemId: id(1), operationId: id(2), topicId: 'x', convertedAt: at, topic: null, created: true })).toBe(false)
  })
})

describe('learning rules', () => {
  const topics = overview().topics

  it('filters the library by state and keeps archived topics apart', () => {
    expect(topicsInFilter(topics, 'all').map(t => t.id)).toEqual([id(1), id(2), id(3)])
    expect(topicsInFilter(topics, 'archived').map(t => t.id)).toEqual([id(4)])
    expect(topicsInFilter(topics, 'queued').map(t => t.id)).toEqual([id(2)])
    expect(filterCounts(topics)).toMatchObject({ all: 3, in_progress: 1, completed: 1, archived: 1, curious: 0 })
  })

  it('parses topic and view routes', () => {
    expect(parseLearningParam(null)).toBeNull()
    expect(parseLearningParam('queue')).toBeNull()
    expect(parseLearningView('paths')).toBe('paths')
    expect(parseLearningView('library')).toBeNull()
    expect(parseLearningParam(id(1))).toEqual({ topicId: id(1), tab: 'overview' })
    expect(parseLearningParam(`${id(1)}/sessions`)).toEqual({ topicId: id(1), tab: 'sessions' })
    expect(parseLearningParam(`${id(1)}/bogus`)).toEqual({ topicId: id(1), tab: 'overview' })
    expect(topicParam(id(1))).toBe(id(1))
    expect(topicParam(id(1), 'board')).toBe(`${id(1)}/board`)
  })

  it('moves topics within the queue and clamps at the ends', () => {
    expect(moveInQueue(['a', 'b', 'c'], 'c', -1)).toEqual(['a', 'c', 'b'])
    expect(moveInQueue(['a', 'b', 'c'], 'a', -1)).toEqual(['a', 'b', 'c'])
    expect(moveInQueue(['a', 'b', 'c'], 'a', 5)).toEqual(['b', 'c', 'a'])
    expect(moveInQueue(['a'], 'missing', 1)).toEqual(['a'])
  })

  it('formats timers and durations without pressure', () => {
    expect(elapsedLabel(0, 65_000)).toBe('1:05')
    expect(elapsedLabel(0, 3_725_000)).toBe('1:02:05')
    expect(elapsedLabel(10_000, 0)).toBe('0:00')
    expect(minutesLabel(0)).toBe('under a minute')
    expect(minutesLabel(45)).toBe('45 min')
    expect(minutesLabel(120)).toBe('2 h')
    expect(minutesLabel(80)).toBe('1 h 20 min')
    const now = new Date(2027, 0, 10, 12).getTime()
    expect(lastSessionLabel(null, now)).toBe('No sessions yet')
    expect(lastSessionLabel(new Date(2027, 0, 10, 8).getTime(), now)).toBe('Last session today')
    expect(lastSessionLabel(new Date(2027, 0, 9, 23).getTime(), now)).toBe('Last session yesterday')
    expect(lastSessionLabel(new Date(2027, 0, 5).getTime(), now)).toBe('Last session 5 days ago')
    for (const label of [lastSessionLabel(new Date(2026, 5, 1).getTime(), now)]) expect(label).not.toMatch(/overdue|streak|behind/i)
  })

  it('computes optional progress only from milestones and exercises', () => {
    expect(optionalProgress(topic(1))).toEqual({ done: 1, total: 4, percent: 25 })
    expect(optionalProgress(topic(1, { exercisesTotal: 0, exercisesDone: 0, milestonesTotal: 0 }))).toBeNull()
  })

  it('prefers the latest stopping point and round-trips edits', () => {
    expect(stoppingPoint(topics[0])).toBe('Resume at clustered indexes')
    expect(stoppingPoint(topic(2, { nextStep: ' Read the paper ' }))).toBe('Read the paper')
    expect(editFrom(topic(1))).toMatchObject({ id: id(1), expectedRevision: 0, title: 'Topic 1', interestLevel: 4 })
    const fields = fieldsFrom(session(1, { topicIds: [id(2)] }))
    expect(sameFields(fields, { ...fields, topicIds: [id(2)] })).toBe(true)
    expect(sameFields(fields, { ...fields, nextStep: 'Other' })).toBe(false)
    expect(toggle([id(1)], id(1))).toEqual([])
    expect(toggle([], id(1))).toEqual([id(1)])
    expect(validOptional(null, 1, 5)).toBe(true)
    expect(validOptional(Number.NaN, 1, 5)).toBe(false)
    expect(validOptional(6, 1, 5)).toBe(false)
  })

  it('suggests a topic from a capture without leaking private text', () => {
    expect(suggestedTitle({ text: '\n Learn CRDTs \nmore', url: null, privacy: 'standard' })).toBe('Learn CRDTs')
    expect(suggestedTitle({ text: null, url: 'https://papers.example/crdt', privacy: 'standard' })).toBe('https://papers.example/crdt')
    expect(suggestedTitle({ text: 'secret', url: null, privacy: 'private' })).toBe('')
    expect(canConvertToTopic({ state: 'inbox', conversion: null })).toBe(true)
    expect(canConvertToTopic({ state: 'converted', conversion: null })).toBe(false)
  })

  it('declares versioned widgets that decode their configs', () => {
    for (const widget of [learningQueueWidget, continueLearningWidget]) {
      expect(widget.decode(1, widget.defaultConfig())).toEqual(widget.defaultConfig())
      expect(widget.decode(1, { title: 'x', limit: 0 })).toBeUndefined()
      expect(widget.workspace).toBe('learning')
    }
  })
})

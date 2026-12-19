import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/journal.json'
import {
  isCreateResult, isDayActivity, isEntry, isEntrySummary, isJournalMonth, isJournalStatus, isLinkTarget, isSearchHit,
  isTemplate, type Entry,
} from '../features/journal/contracts'
import {
  applyMarkdown, blankDraft, draftOf, draftProblem, editOf, insertBlock, journalMessage, linkHref, monthGrid,
  newEntryOf, parseJournalParam, parseTags, promptFor, prompts, relativeDay, sameDraft, shiftMonth,
} from '../features/journal/logic'
import { parseBlocks, parseInline } from '../features/journal/Markdown'
import { decodeJournalWidget, journalWidget } from '../features/journal/widgets'

// Synthetic data only.
const entry = fixtures.entry as Entry

describe('journal contracts', () => {
  it('accepts the shared fixtures', () => {
    expect(isEntry(entry)).toBe(true)
    expect(isCreateResult({ entry, created: true })).toBe(true)
    expect(isJournalMonth(fixtures.month)).toBe(true)
    expect(isEntrySummary(fixtures.month.entries[0])).toBe(true)
    expect(isJournalStatus(fixtures.status)).toBe(true)
    expect(isSearchHit(fixtures.searchHit)).toBe(true)
    expect(isTemplate(fixtures.template)).toBe(true)
    expect(isLinkTarget(fixtures.linkTarget)).toBe(true)
    expect(isDayActivity(fixtures.dayActivity)).toBe(true)
  })

  it('rejects invalid shapes', () => {
    for (const patch of [
      { entryType: 'dream' }, { privacy: 'public' }, { mood: 0 }, { energy: 6 }, { title: '' }, { localDate: '2026-02-30' },
      { allowRediscovery: 1 }, { links: [{ ...entry.links[0], targetType: 'note' }] }, { revision: -1 },
    ]) {
      expect(isEntry({ ...entry, ...patch }), JSON.stringify(patch)).toBe(false)
    }
    const { body: _body, ...missing } = entry
    expect(isEntry(missing)).toBe(false)
    expect(isEntry({ ...entry, extra: true })).toBe(false)
    // A month only holds its own entries.
    expect(isJournalMonth({ ...fixtures.month, month: '2026-11' })).toBe(false)
    // The widget status never carries text fields.
    expect(isJournalStatus({ ...fixtures.status, title: 'Reflections' })).toBe(false)
    expect(isDayActivity({ ...fixtures.dayActivity, markdown: '' })).toBe(false)
    expect(isSearchHit({ ...fixtures.searchHit, matched: [] })).toBe(false)
  })
})

describe('journal logic', () => {
  it('parses Journal routes', () => {
    expect(parseJournalParam(null)).toEqual({ kind: 'none' })
    expect(parseJournalParam(entry.id)).toEqual({ kind: 'entry', id: entry.id })
    expect(parseJournalParam('day/2026-12-15')).toEqual({ kind: 'day', date: '2026-12-15' })
    for (const bad of ['day/2026-02-30', 'day/x', 'nope', '2026-12-15']) expect(parseJournalParam(bad).kind).toBe('invalid')
  })

  it('builds month grids, shifts months and labels days', () => {
    const december = monthGrid('2026-12')
    expect(december.every(week => week.length === 7)).toBe(true)
    // December 1, 2026 is a Tuesday: one blank Monday first.
    expect(december[0].slice(0, 2)).toEqual([null, '2026-12-01'])
    expect(december.flat().filter(Boolean)).toHaveLength(31)
    expect(shiftMonth('2026-12', 1)).toBe('2027-01')
    expect(shiftMonth('2026-01', -1)).toBe('2025-12')
    expect(relativeDay('2026-12-15', '2026-12-15')).toBe('Today')
    expect(relativeDay('2026-12-14', '2026-12-15')).toBe('Yesterday')
  })

  it('picks a stable prompt per day', () => {
    expect(promptFor('2026-12-15')).toBe(promptFor('2026-12-15'))
    expect(prompts).toContain(promptFor('2026-12-16'))
    const week = new Set(Array.from({ length: 7 }, (_, day) => promptFor(`2026-12-${String(10 + day)}`)))
    expect(week.size).toBeGreaterThan(1)
  })

  it('links open the right workspace', () => {
    expect(linkHref('task', entry.id, null)).toBe(`#tasks/${entry.id}`)
    expect(linkHref('milestone', entry.id, 'p')).toBe('#projects/p')
    expect(linkHref('calendar_event', entry.id, '2026-12-15')).toBe('#calendar/2026-12-15')
    expect(linkHref('goal', entry.id, null)).toBe(`#goals/${entry.id}`)
    expect(linkHref('resource', entry.id, null)).toBe(`#library/${entry.id}`)
  })

  it('round-trips drafts into create and edit requests', () => {
    const draft = draftOf(entry)
    expect(sameDraft(draft, draftOf(entry))).toBe(true)
    const request = editOf(entry, draft)
    expect(request).toMatchObject({ id: entry.id, expectedRevision: 2, tags: ['Quarter'], title: 'Reflections on the quarter' })
    expect(request.attachmentIds).toEqual([entry.attachments[0].id])
    expect(request.links).toEqual(entry.links.map(({ targetType, targetId }) => ({ targetType, targetId })))
    const blank = blankDraft('2026-12-15')
    expect(blank.privacy).toBe('private')
    expect(blank.allowRediscovery).toBe(false)
    const created = newEntryOf(entry.id, { ...blank, title: '   ', tags: 'a, A , b  c,' })
    expect(created).toMatchObject({ title: null, tags: ['a', 'b c'], privacy: 'private', allowRediscovery: false })
    expect(sameDraft(blank, { ...blank, title: '  ' })).toBe(true)
    expect(parseTags(' x ,, y ')).toEqual(['x', 'y'])
    expect(draftProblem({ ...blank, title: 'x'.repeat(201) })).toContain('title')
    expect(draftProblem({ ...blank, tags: Array.from({ length: 21 }, (_, n) => `t${n}`).join(',') })).toContain('20 tags')
    expect(draftProblem(blank)).toBeUndefined()
  })

  it('applies Markdown toolbar actions and inserts blocks', () => {
    expect(applyMarkdown('hello world', { start: 6, end: 11 }, 'bold')).toEqual({
      text: 'hello **world**', selection: { start: 8, end: 13 },
    })
    expect(applyMarkdown('', { start: 0, end: 0 }, 'italic').text).toBe('*italic text*')
    expect(applyMarkdown('one\ntwo', { start: 0, end: 7 }, 'bullet').text).toBe('- one\n- two')
    expect(applyMarkdown('one\ntwo', { start: 4, end: 7 }, 'numbered').text).toBe('one\n1. two')
    expect(applyMarkdown('a', { start: 0, end: 1 }, 'heading').text).toBe('## a')
    expect(applyMarkdown('site', { start: 0, end: 4 }, 'link').text).toBe('[site](https://)')
    expect(insertBlock('Intro', 5, '### Activity\n- 09:30 Task\n').text).toBe('Intro\n\n### Activity\n- 09:30 Task\n')
    expect(insertBlock('', 0, 'Block').text).toBe('Block\n')
  })

  it('renders Markdown as structured text with web links only', () => {
    expect(parseBlocks('# Title\n\nPara one\nstill one\n\n- a\n- b\n1. x\n> quote')).toEqual([
      { kind: 'heading', level: 1, text: 'Title' },
      { kind: 'paragraph', text: 'Para one still one' },
      { kind: 'bullets', items: ['a', 'b'] },
      { kind: 'numbered', items: ['x'] },
      { kind: 'quote', text: 'quote' },
    ])
    expect(parseInline('**b** and *i* `c` [ok](https://example.com) [bad](javascript:alert(1))')).toEqual([
      { kind: 'bold', text: 'b' }, { kind: 'text', text: ' and ' }, { kind: 'italic', text: 'i' }, { kind: 'text', text: ' ' },
      { kind: 'code', text: 'c' }, { kind: 'text', text: ' ' }, { kind: 'link', text: 'ok', url: 'https://example.com' },
      { kind: 'text', text: ' ' }, { kind: 'text', text: '[bad](javascript:alert(1)' }, { kind: 'text', text: ')' },
    ])
    expect(parseInline('<script>x</script>')).toEqual([{ kind: 'text', text: '<script>x</script>' }])
  })

  it('gives a specific message for each refused field', () => {
    for (const field of ['localDate', 'title', 'body', 'mood', 'energy', 'tags', 'attachmentIds', 'links', 'confirmed', 'name', 'query']) {
      const message = journalMessage({ code: 'validation', field, retryable: false })
      expect(message, field).not.toBe(journalMessage({ code: 'validation', retryable: false }))
    }
    expect(journalMessage({ code: 'conflict', retryable: false })).toContain('changed elsewhere')
  })

  it('decodes the journal widget config', () => {
    expect(decodeJournalWidget(1, { title: 'Journal', showPrompt: true })).toEqual({ title: 'Journal', showPrompt: true })
    expect(decodeJournalWidget(1, journalWidget.defaultConfig())).toEqual(journalWidget.defaultConfig())
    for (const bad of [{ title: '', showPrompt: true }, { title: 'J' }, { title: 'J', showPrompt: 1 }, { title: 'J', showPrompt: true, x: 1 }]) {
      expect(decodeJournalWidget(1, bad)).toBeUndefined()
    }
    expect(decodeJournalWidget(2, { title: 'J', showPrompt: true })).toBeUndefined()
    expect(journalWidget.workspace).toBe('journal')
  })
})

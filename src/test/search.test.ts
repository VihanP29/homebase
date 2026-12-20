import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/search.json'
import { routes } from '../app/routes'
import { boundedQuery, hasTerms, isSearchResult, isSearchResults, maxQueryChars, type SearchResult } from '../features/search/contracts'
import {
  buildSections, entityRoutes, flatten, initialPalette, isMacPlatform, isPaletteShortcut, maxTitleChars,
  paletteReducer, resultOption, type PaletteState,
} from '../features/search/palette'
import { searchKey, searchReadOptions, searchScopes } from '../features/search/query'

const results = fixtures.results as SearchResult[]

describe('search wire contract', () => {
  it('accepts the shared fixture and rejects invalid shapes', () => {
    expect(isSearchResults(fixtures.results)).toBe(true)
    for (const patch of fixtures.invalidResults) expect(isSearchResult({ ...fixtures.results[0], ...patch })).toBe(false)
    expect(isSearchResults([{ ...fixtures.results[0], snippet: undefined }])).toBe(false)
    expect(isSearchResults({})).toBe(false)
  })

  it('bounds the query and detects searchable text like the native tokenizer', () => {
    expect(boundedQuery('  renew  ')).toBe('renew')
    const long = '😀'.repeat(maxQueryChars + 5)
    expect(Array.from(boundedQuery(long))).toHaveLength(maxQueryChars)
    expect(hasTerms('"*()^:-')).toBe(false)
    expect(hasTerms('   ')).toBe(false)
    expect(hasTerms('東京')).toBe(true)
    expect(hasTerms('NEAR(a')).toBe(true)
  })

  it('runs as a local query keyed by the bounded text', () => {
    const options = searchReadOptions('  pass ')
    expect(options.queryKey).toEqual([...searchKey, 'pass'])
    expect(options.networkMode).toBe('always')
    expect(options.enabled).toBe(true)
    expect(searchReadOptions('""').enabled).toBe(false)
    expect(searchScopes).toEqual(['tasks', 'capture', 'search', 'finance', 'shopping'])
  })
})

describe('palette options', () => {
  it('lists capture and every workspace when empty', () => {
    const [actions, ...rest] = buildSections('', undefined)
    expect(rest).toEqual([])
    expect(actions.options.map(option => option.command)).toEqual([
      { type: 'capture', text: '' },
      ...routes.map(route => ({ type: 'navigate', route: route.id, param: null })),
    ])
  })

  it('puts matching results first, then typed create and capture actions and filtered navigation', () => {
    const sections = buildSections('  renew pass ', results)
    // Enter opens the best match rather than creating a duplicate task.
    expect(sections.map(section => section.label)).toEqual(['Results', 'Actions'])
    const [create, capture, ...navigation] = sections[1].options
    expect(create.command).toEqual({ type: 'create-task', title: 'renew pass' })
    expect(create.label).toBe('Create task “renew pass”')
    expect(capture.command).toEqual({ type: 'capture', text: 'renew pass' })
    expect(navigation).toEqual([])
    expect(sections[0].options.map(option => option.command)).toEqual([
      { type: 'navigate', route: 'tasks', param: results[0].entityId },
      { type: 'navigate', route: 'notes', param: results[1].entityId },
    ])
    expect(sections[0].options[0].detail).toEqual(results[0].snippet)
    expect(sections[0].options[1].detail).toBeNull()
    expect(buildSections('task', undefined)[0].options.map(option => option.key)).toContain('navigate:tasks')
    expect(flatten(sections)).toHaveLength(4)
  })

  it('maps every entity type to a known route and drops unknown types', () => {
    const known = new Set<string>(routes.map(route => route.id))
    for (const target of Object.values(entityRoutes)) expect(known.has(target.route)).toBe(true)
    expect(entityRoutes.inbox_item.route).toBe('inbox')
    expect(resultOption({ ...results[0], entityType: 'project' })?.label).toBeDefined()
    expect(resultOption({ ...results[0], entityType: 'expense' })).toBeNull()
    expect(resultOption({ ...results[0], entityType: 'constructor' })).toBeNull()
  })

  it('keeps highlighted markup as plain text segments', () => {
    const option = resultOption(results[0])!
    expect(option.detail?.map(segment => segment.text).join('')).toContain('<b>photos</b>')
    expect(resultOption({ ...results[0], titleSegments: [] })!.labelSegments).toEqual([{ text: 'Renew passport', highlight: false }])
  })

  it('caps the created title at the task limit', () => {
    const [create] = buildSections('x'.repeat(maxTitleChars + 20), undefined)[0].options
    expect(create.command).toEqual({ type: 'create-task', title: 'x'.repeat(maxTitleChars) })
  })
})

describe('palette keyboard', () => {
  const at = (active: number, count = 4): PaletteState => ({ active, count })

  it('moves, wraps and jumps', () => {
    expect(paletteReducer(at(0), { type: 'key', key: 'ArrowDown' }).active).toBe(1)
    expect(paletteReducer(at(3), { type: 'key', key: 'ArrowDown' }).active).toBe(0)
    expect(paletteReducer(at(0), { type: 'key', key: 'ArrowUp' }).active).toBe(3)
    expect(paletteReducer(at(2), { type: 'key', key: 'Home' }).active).toBe(0)
    expect(paletteReducer(at(1), { type: 'key', key: 'End' }).active).toBe(3)
    expect(paletteReducer(at(0, 0), { type: 'key', key: 'ArrowDown' })).toEqual(at(0, 0))
  })

  it('resets on new text, clamps when options shrink and ignores bad hover', () => {
    expect(paletteReducer(at(3), { type: 'query' }).active).toBe(0)
    expect(paletteReducer(at(3), { type: 'count', count: 2 })).toEqual(at(1, 2))
    expect(paletteReducer(at(1), { type: 'count', count: 0 })).toEqual(at(0, 0))
    expect(paletteReducer(initialPalette, { type: 'count', count: 5 })).toEqual(at(0, 5))
    expect(paletteReducer(at(1), { type: 'hover', index: 2 }).active).toBe(2)
    expect(paletteReducer(at(1), { type: 'hover', index: 9 }).active).toBe(1)
  })

  it('opens with Cmd+K on macOS and Ctrl+K elsewhere', () => {
    const key = (patch: Partial<KeyboardEvent>) => ({ key: 'k', metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...patch })
    expect(isMacPlatform('MacIntel')).toBe(true)
    expect(isMacPlatform('Win32')).toBe(false)
    expect(isPaletteShortcut(key({ metaKey: true }), true)).toBe(true)
    expect(isPaletteShortcut(key({ key: 'K', metaKey: true }), true)).toBe(true)
    expect(isPaletteShortcut(key({ ctrlKey: true }), true)).toBe(false)
    expect(isPaletteShortcut(key({ ctrlKey: true }), false)).toBe(true)
    expect(isPaletteShortcut(key({ metaKey: true }), false)).toBe(false)
    expect(isPaletteShortcut(key({ metaKey: true, shiftKey: true }), true)).toBe(false)
    expect(isPaletteShortcut(key({ key: 'j', metaKey: true }), true)).toBe(false)
  })
})

describe('milestone results', () => {
  it('open through the Projects page, which finds the milestone project', () => {
    const option = resultOption({ ...results[0], entityType: 'milestone', entityId: '11111111-1111-4111-8111-111111111111' })
    expect(option?.command).toEqual({ type: 'navigate', route: 'projects', param: 'milestone/11111111-1111-4111-8111-111111111111' })
  })
})

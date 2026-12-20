import { describe, expect, it } from 'vitest'
import { parseHash } from '../app/routes'
import { reviewScopes } from '../features/reviews/query'
import { resultOption } from '../features/search/palette'
import { searchScopes } from '../features/search/query'
import { itemHref } from '../features/timeline/logic'
import { timelineScopes } from '../features/timeline/query'
import { loadWidget, widgetType } from '../widgets/catalog'

describe('M6 integrated surfaces', () => {
  it('round-trips all sixteen widget types through the actual picker registry', () => {
    for (const id of [
      'spending-month', 'budget-remaining', 'upcoming-bills', 'savings-progress', 'category-breakdown',
      'subscriptions', 'shopping-list', 'weather', 'world-clocks', 'countdowns', 'birthdays', 'photos',
      'quick-links', 'note', 'custom-list', 'board-shortcuts',
    ]) {
      const type = widgetType(id)!
      expect(type?.renderSettings, id).toBeDefined()
      const config = { ...type.defaultConfig(), title: 'My ' + type.title }
      expect(loadWidget(id, type.version, JSON.parse(JSON.stringify(config)))?.config, id).toEqual(config)
      expect(loadWidget(id, type.version + 1, config), id).toBeUndefined()
    }
  })

  it('opens each indexed record and refreshes all live views on commits', () => {
    const id = 'b924e264-a693-4c8c-ac97-84396ff78806'
    for (const [entityType, route, param] of [
      ['transaction', 'finances', 'transaction/' + id],
      ['bill', 'finances', 'bill/' + id],
      ['shopping_item', 'shopping', 'item/' + id],
    ]) {
      const result = resultOption({ entityType, entityId: id, title: 'Example', titleSegments: [], snippet: null })
      expect(result?.command).toEqual({ type: 'navigate', route, param })
    }
    for (const scopes of [reviewScopes, timelineScopes, searchScopes]) {
      expect(scopes).toEqual(expect.arrayContaining(['shopping', 'finance']))
    }
    const target = { type: 'shopping_item', id }
    expect(parseHash(itemHref({ state: 'live', target })!)).toEqual({ route: 'shopping', param: 'item/' + id })
    expect(itemHref({ state: 'deleted', target })).toBeNull()
    expect(itemHref({ state: 'live', target: { type: 'savings_goal', id } })).toBe('#finances/savings')
  })
})

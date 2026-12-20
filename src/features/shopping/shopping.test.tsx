import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import fixtures from '../../../contracts/fixtures/shopping.json'
import { loadWidget } from '../../widgets/catalog'
import { isShoppingOverview, type ShoppingOverview } from './contracts'
import { ConvertToShoppingButton, ShoppingConversionInfo } from './InboxConversion'
import { ItemForm, PurchaseDialog } from './forms'
import { moveOrder, parsePrice } from './logic'
import { shoppingClient, shoppingKey } from './query'
import ShoppingPage from './ShoppingPage'
import { ShoppingListWidget, shoppingListWidget } from './widgets'

const native = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: native.invoke, isTauri: () => true }))

if (!isShoppingOverview(fixtures.overview)) throw new Error('Invalid native shopping fixture')
const overview = fixtures.overview
const empty: ShoppingOverview = { ...overview, items: [], history: [], rediscovery: [] }
const [purchased, wishlist] = overview.items

function render(element: ReactNode, data: ShoppingOverview | null = overview) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  if (data) client.setQueryData(shoppingKey, data)
  return renderToString(<QueryClientProvider client={client}>{element}</QueryClientProvider>).replaceAll('<!-- -->', '')
}

beforeEach(() => vi.stubGlobal('location', { hash: '#shopping' }))
afterEach(() => {
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

describe('native Shopping contract', () => {
  it('accepts the shared native overview and rejects an unpaired currency or fractional amount', () => {
    expect(isShoppingOverview(overview)).toBe(true)
    expect(isShoppingOverview({ ...overview, items: [{ ...purchased, currency: null }] })).toBe(false)
    expect(isShoppingOverview({ ...overview, history: [{ ...overview.history[0], actualPriceMinor: 0.5 }] })).toBe(false)
  })

  it('invokes purchase and expense confirmation as separate commands with client ids', async () => {
    native.invoke.mockResolvedValueOnce(purchased).mockResolvedValueOnce({
      item: purchased, created: false, transactionId: fixtures.ids.expense,
    })
    const request = { id: purchased.id, expectedRevision: 0, purchaseId: fixtures.ids.purchase, purchasedDate: '2027-01-15' }
    await shoppingClient.purchase(request)
    expect(native.invoke.mock.calls).toEqual([['mark_shopping_purchased', { request }]])
    const confirmation = { itemId: purchased.id, expectedRevision: purchased.revision,
      transactionId: fixtures.ids.expense, amountMinor: 405, currency: 'JPY' }
    expect(await shoppingClient.expense(confirmation)).toMatchObject({ created: false })
    expect(native.invoke).toHaveBeenLastCalledWith('confirm_shopping_expense', { confirmation })
  })
})

describe('Shopping logic', () => {
  it('validates exact minor units for zero- and three-digit currencies', () => {
    expect(parsePrice('1,405', 'JPY', 1)).toBe(1405)
    expect(parsePrice('1.5', 'JPY', 0)).toBeNull()
    expect(parsePrice('1.235', 'BHD', 1)).toBe(1235)
    expect(parsePrice('0', 'USD', 0)).toBe(0)
    expect(parsePrice('0', 'USD', 1)).toBeNull()
    expect(parsePrice('10', 'JPY1', 0)).toBeNull()
  })

  it('sends the reordered pair with both revisions and handles list edges', () => {
    const third = { ...wishlist, id: 'third' }
    expect(moveOrder([purchased, wishlist, third], wishlist.id, -1)).toEqual({
      ids: [wishlist.id, purchased.id], expectedRevisions: { [purchased.id]: purchased.revision, [wishlist.id]: wishlist.revision },
      preserveUnlistedPositions: true,
    })
    expect(moveOrder([purchased, wishlist], purchased.id, -1)).toBeNull()
    expect(moveOrder([purchased, wishlist], wishlist.id, 1)).toBeNull()
    expect(moveOrder([purchased, wishlist], third.id, 1)).toBeNull()
  })
})

describe('Shopping page and dialogs', () => {
  it('renders the collection list, the purchased section and a product detail route', () => {
    const collection = render(<ShoppingPage />)
    for (const label of ['Shopping collections', 'Groceries', 'Essentials', 'Add an item…', 'Coffee filters', 'Purchased', 'Expense']) {
      expect(collection).toContain(label)
    }
    location.hash = `#shopping/item/${purchased.id}`
    const detail = render(<ShoppingPage />)
    for (const label of ['Shopping item details', 'View recorded expense', 'Size 02', 'Needed again', 'Undo purchase', 'Archive item', 'products.example']) {
      expect(detail).toContain(label)
    }
  })

  it('renders rediscovery, purchase history, and loading and empty states', () => {
    location.hash = '#shopping/wishlist'
    const rediscovery = render(<ShoppingPage />)
    for (const label of ['Desk lamp', 'Future purchases', 'Wishlist rediscovery', 'Saved 40 days ago', 'Snooze 7 days', 'Dismiss']) {
      expect(rediscovery).toContain(label)
    }
    location.hash = '#shopping/purchases'
    expect(render(<ShoppingPage />)).toContain('2027-01-15')
    expect(render(<ShoppingPage />, empty)).toContain('Items you mark purchased will appear here.')
    expect(render(<ShoppingPage />, null)).toContain('Loading shopping lists…')
  })

  it('renders item editing and exposes expense recording only after purchase', () => {
    const close = () => {}
    const create = render(<ItemForm initialCollection="groceries" defaultCurrency="USD" onClose={close} />)
    for (const label of ['Item name', 'Quantity', 'Estimated price', 'Product URL', 'Category', 'Store', 'Priority', 'Notes']) {
      expect(create).toContain(label)
    }
    const props = { categories: overview.expenseCategories, defaultCurrency: 'USD', onClose: close }
    const first = render(<PurchaseDialog item={wishlist} {...props} />)
    expect(first).toContain('Actual price (optional)')
    expect(first).toContain('Mark purchased')
    expect(first).not.toContain('Record expense')
    const next = render(<PurchaseDialog item={{ ...purchased, expenseTransactionId: null }} {...props} />)
    expect(next).toContain('Record expense')
    expect(next).toContain('Expense category')
    expect(next).toContain('value="405"')
    expect(render(<PurchaseDialog item={purchased} {...props} />)).toContain('An expense is already linked')
  })

  it('exposes the Inbox button and links to a converted item', () => {
    const captureId = 'capture-id'
    const item = {
      id: captureId, source: 'inbox', state: 'inbox', capturedAt: 0, updatedAt: 0, revision: 0,
      text: 'Desk lamp', url: null, urlKey: null, attachment: null, privacy: 'standard',
      tags: [], conversion: null,
    } as const
    expect(render(<ConvertToShoppingButton item={{ ...item, tags: [] }} />)).toContain('Shopping')
    const converted = { ...overview, items: [{ ...wishlist, inboxItemId: captureId }] }
    expect(render(<ShoppingConversionInfo itemId={captureId} />, converted)).toContain('Open in Shopping')
  })
})

describe('Home Shopping list widget', () => {
  it('round trips versioned config and rejects unknown collections and invalid limits', () => {
    const config = shoppingListWidget.defaultConfig()
    expect(loadWidget('shopping-list', 1, config)?.config).toEqual(config)
    expect(loadWidget('shopping-list', 2, config)).toBeUndefined()
    expect(loadWidget('shopping-list', 1, { ...config, collection: 'unassigned' })).toBeUndefined()
    expect(loadWidget('shopping-list', 1, { ...config, limit: 21 })).toBeUndefined()
  })

  it('shows only needed items from the chosen collection and provides a check-off control', () => {
    const config = { ...shoppingListWidget.defaultConfig(), collection: 'wishlist' as const }
    const html = render(<ShoppingListWidget config={config} />)
    expect(html).toContain('Mark Desk lamp purchased')
    expect(html).not.toContain('Coffee filters')
    expect(render(<ShoppingListWidget config={config} />, empty)).toContain('Nothing needed in Wishlist')
    expect(render(<ShoppingListWidget config={config} />, null)).toContain('Loading shopping list…')
  })
})

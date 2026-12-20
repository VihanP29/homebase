import { isRevision, object } from '../../lib/contracts'
import { isCurrency, MAX_MINOR } from '../../lib/money'

export const collections = ['groceries', 'household', 'clothing', 'technology', 'gifts', 'wishlist', 'future'] as const
export type Collection = typeof collections[number]
export type Status = 'needed' | 'purchased' | 'skipped'
export type Revisioned = { id: string; expectedRevision: number }

export type ItemFields = {
  name: string; quantity: number; unit: string; estimatedPriceMinor: number | null; currency: string | null
  url: string | null; category: string; priority: number | null; store: string; notes: string
}
export type Purchase = {
  id: string; itemId: string; name: string; collection: Collection; purchasedAt: number; purchasedDate: string
  quantity: number; actualPriceMinor: number | null; currency: string | null; expenseTransactionId: string | null
}
export type ShoppingItem = ItemFields & {
  id: string; collection: Collection; status: Status; purchasedAt: number | null; purchasedDate: string | null
  expenseTransactionId: string | null; sortOrder: number; createdAt: number; updatedAt: number; archivedAt: number | null
  revision: number; purchase: Purchase | null; purchaseCount: number; inboxItemId: string | null
}
export type ShoppingOverview = {
  items: ShoppingItem[]; counts: { collection: Collection; needed: number; purchased: number }[]
  history: Purchase[]; rediscovery: { itemId: string; savedDaysAgo: number; lastSurfacedAt: number | null }[]
  defaultCurrency: string; expenseCategories: { id: string; name: string }[]
}
export type CreateResult = { item: ShoppingItem; created: boolean }
export type ExpenseResult = CreateResult & { transactionId: string }
export type InboxConversion = {
  item: ShoppingItem | null; inboxItemId: string; operationId: string; shoppingItemId: string | null
  convertedAt: number; created: boolean
}
export type PurchaseRequest = Revisioned & {
  purchaseId: string; purchasedDate: string; actualPriceMinor?: number; currency?: string
}
export type ExpenseConfirmation = {
  itemId: string; expectedRevision: number; transactionId: string; amountMinor: number; currency: string
  categoryId?: string
}
export type InboxRequest = {
  itemId: string; expectedRevision: number; operationId: string; shoppingItemId: string
  collection: Collection; name?: string
}

export const isCollection = (value: unknown): value is Collection => collections.some(collection => collection === value)
const string = (value: unknown): value is string => typeof value === 'string'
const integer = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const currency = (value: unknown): value is string => string(value) && isCurrency(value)
const date = (value: unknown): value is string => string(value) && /^\d{4}-\d{2}-\d{2}$/.test(value)
const quantity = (value: unknown): value is number => isRevision(value) && value >= 1 && value <= 9999
const amount = (value: unknown): value is number => isRevision(value) && value <= MAX_MINOR
const optional = <T>(guard: (value: unknown) => value is T) =>
  (value: unknown): value is T | null => value === null || guard(value)
const array = <T>(guard: (value: unknown) => value is T) =>
  (value: unknown): value is T[] => Array.isArray(value) && value.every(guard)

function isPurchase(value: unknown): value is Purchase {
  return object(value) && string(value.id) && string(value.itemId) && string(value.name) && isCollection(value.collection)
    && integer(value.purchasedAt) && date(value.purchasedDate) && quantity(value.quantity)
    && optional(amount)(value.actualPriceMinor) && optional(currency)(value.currency)
    && (value.actualPriceMinor === null) === (value.currency === null) && optional(string)(value.expenseTransactionId)
}

export function isShoppingItem(value: unknown): value is ShoppingItem {
  return object(value) && string(value.id) && isCollection(value.collection) && string(value.name)
    && quantity(value.quantity) && string(value.unit) && optional(amount)(value.estimatedPriceMinor)
    && optional(currency)(value.currency) && (value.estimatedPriceMinor === null || value.currency !== null)
    && optional(string)(value.url) && string(value.category) && string(value.store) && string(value.notes)
    && (value.priority === null || value.priority === 1 || value.priority === 2 || value.priority === 3)
    && (value.status === 'needed' || value.status === 'purchased' || value.status === 'skipped')
    && optional(integer)(value.purchasedAt) && optional(date)(value.purchasedDate)
    && optional(string)(value.expenseTransactionId) && integer(value.sortOrder)
    && integer(value.createdAt) && integer(value.updatedAt) && optional(integer)(value.archivedAt)
    && isRevision(value.revision) && optional(isPurchase)(value.purchase)
    && isRevision(value.purchaseCount) && optional(string)(value.inboxItemId)
}

export const isShoppingItems = array(isShoppingItem)

export function isShoppingOverview(value: unknown): value is ShoppingOverview {
  return object(value) && isShoppingItems(value.items) && array(isPurchase)(value.history) && currency(value.defaultCurrency)
    && Array.isArray(value.counts) && value.counts.every(count => object(count)
      && isCollection(count.collection) && isRevision(count.needed) && isRevision(count.purchased))
    && Array.isArray(value.rediscovery) && value.rediscovery.every(entry => object(entry) && string(entry.itemId)
      && isRevision(entry.savedDaysAgo) && optional(integer)(entry.lastSurfacedAt))
    && Array.isArray(value.expenseCategories) && value.expenseCategories.every(option => object(option)
      && string(option.id) && string(option.name))
}
export function isCreateResult(value: unknown): value is CreateResult {
  return object(value) && isShoppingItem(value.item) && typeof value.created === 'boolean'
}
export function isExpenseResult(value: unknown): value is ExpenseResult {
  return object(value) && string(value.transactionId) && isCreateResult(value)
}
export function isInboxConversion(value: unknown): value is InboxConversion {
  return object(value) && optional(isShoppingItem)(value.item) && string(value.inboxItemId)
    && string(value.operationId) && optional(string)(value.shoppingItemId) && integer(value.convertedAt)
    && typeof value.created === 'boolean'
}

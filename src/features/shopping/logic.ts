import { errorMessage } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { isCurrency, parseAmount } from '../../lib/money'
import type { Collection, ShoppingItem } from './contracts'

export const collectionLabels: Record<Collection, string> = {
  groceries: 'Groceries', household: 'Essentials', clothing: 'Clothing', technology: 'Technology',
  gifts: 'Gifts', wishlist: 'Wishlist', future: 'Future purchases',
}

export const discretionary = (collection: Collection) => collection === 'wishlist' || collection === 'future'
export const itemRoute = (id: string) => `item/${id}`
export const revisionOf = (item: ShoppingItem) => ({ id: item.id, expectedRevision: item.revision })

export function parsePrice(text: string, code: string, minimum: 0 | 1): number | null {
  if (!isCurrency(code)) return null
  const amount = parseAmount(text, code)
  return amount !== null && amount >= minimum ? amount : null
}

export function moveOrder(items: ShoppingItem[], id: string, delta: -1 | 1) {
  const position = items.findIndex(item => item.id === id)
  const target = position + delta
  if (position < 0 || target < 0 || target >= items.length) return null
  const first = items[Math.min(position, target)]
  const second = items[Math.max(position, target)]
  return {
    ids: [second.id, first.id],
    expectedRevisions: { [first.id]: first.revision, [second.id]: second.revision },
    preserveUnlistedPositions: true,
  }
}

const fields: Record<string, string> = {
  name: 'Enter an item name of up to 200 characters.',
  url: 'Enter an HTTP or HTTPS link without credentials.',
  quantity: 'Enter a whole quantity from 1 to 9999.',
  estimatedPriceMinor: 'Enter a valid estimate in the selected currency.',
  actualPriceMinor: 'Enter a valid price in the selected currency.',
  amountMinor: 'Enter an expense amount greater than zero.',
  currency: 'Enter a three-letter currency code.',
  purchasedDate: 'Choose a valid purchase date.',
  categoryId: 'Choose an available expense category.',
  ids: 'The items in this list changed. Try the move again.',
}
export function shoppingMessage(error: CommandError) {
  if (error.code === 'validation' && error.field) return fields[error.field] ?? `Check the ${error.field} field.`
  return errorMessage(error)
}

import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { command, listenForChange } from '../../lib/native'
import type { CommandError } from '../../lib/contracts'
import { captureKey } from '../capture/query'
import { localReadOptions, localWriteOptions } from '../settings/query'
import {
  isCreateResult, isExpenseResult, isInboxConversion, isShoppingItem, isShoppingItems, isShoppingOverview,
  type Collection, type ExpenseConfirmation, type InboxRequest, type ItemFields, type PurchaseRequest,
  type Revisioned, type ShoppingOverview,
} from './contracts'

export const shoppingClient = {
  overview: () => command('get_shopping', undefined, isShoppingOverview),
  create: (item: { id: string; collection: Collection; name: string } & Partial<ItemFields>) =>
    command('create_shopping_item', { item }, isCreateResult),
  edit: (edit: Revisioned & ItemFields) => command('edit_shopping_item', { edit }, isShoppingItem),
  move: (change: Revisioned & { collection: Collection }) => command('move_shopping_item', { change }, isShoppingItem),
  reorder: (request: { collection: Collection; ids: string[]; expectedRevisions: Record<string, number>; preserveUnlistedPositions?: boolean }) =>
    command('reorder_shopping_items', { request }, isShoppingItems),
  archive: (change: Revisioned & { archived: boolean }) => command('archive_shopping_item', { change }, isShoppingItem),
  purchase: (request: PurchaseRequest) => command('mark_shopping_purchased', { request }, isShoppingItem),
  status: (change: Revisioned & { status: 'needed' | 'skipped'; undoPurchase?: boolean }) =>
    command('set_shopping_status', { change }, isShoppingItem),
  expense: (confirmation: ExpenseConfirmation) => command('confirm_shopping_expense', { confirmation }, isExpenseResult),
  rediscover: (change: { itemId: string; expectedRevision: number; action: 'keep' | 'snooze' | 'dismiss' | 'reset'; days?: number }) =>
    command('set_shopping_rediscovery', { change }, isShoppingItem),
  convert: (request: InboxRequest) => command('convert_inbox_to_shopping', { request }, isInboxConversion),
}

export const shoppingKey = ['shopping'] as const

export function useShopping() {
  return useQuery<ShoppingOverview, CommandError>({ ...localReadOptions, queryKey: shoppingKey, queryFn: shoppingClient.overview })
}

export function useShoppingWrite<V, R>(mutationFn: (value: V) => Promise<R>, alsoCapture = false) {
  const client = useQueryClient()
  return useMutation<R, CommandError, V>({
    ...localWriteOptions, mutationFn,
    onSettled: async () => {
      await client.invalidateQueries({ queryKey: shoppingKey })
      if (alsoCapture) await client.invalidateQueries({ queryKey: captureKey })
    },
  })
}

export function useShoppingEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const removers: (() => void)[] = []
    const refresh = () => { void client.invalidateQueries({ queryKey: shoppingKey }) }
    for (const scope of ['shopping', 'finance'] as const) {
      void listenForChange(scope, refresh).then(remove => {
        if (disposed) remove()
        else removers.push(remove)
      }).catch(() => { /* Focus and explicit refetch still reconcile. */ })
    }
    return () => { disposed = true; removers.forEach(remove => remove()) }
  }, [client])
}

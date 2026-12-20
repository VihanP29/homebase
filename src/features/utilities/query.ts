import { useEffect } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { command, listenForChange } from '../../lib/native'
import type { CommandError } from '../../lib/contracts'
import { localReadOptions, localWriteOptions } from '../settings/query'
import {
  isBoardShortcuts, isCountdown, isOverview, isPhoto, isQuickLink, isQuickLinks,
  type BoardShortcut, type Countdown, type CountdownFields, type NewLink, type Order, type Overview,
  type Photo, type QuickLink, type Revisioned,
} from './contracts'

const requestCommand = <Input, Output>(name: string, valid: (value: unknown) => value is Output) =>
  (request: Input) => command(name, { request }, valid)
const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'

export const utilityClient = {
  overview: () => command('get_utilities', undefined, isOverview),
  boards: () => command('get_utility_boards', undefined, isBoardShortcuts),
  createCountdown: requestCommand<CountdownFields & { id: string }, Countdown>('create_utility_countdown', isCountdown),
  editCountdown: requestCommand<CountdownFields & Revisioned, Countdown>('edit_utility_countdown', isCountdown),
  archiveCountdown: requestCommand<Revisioned & { archived: boolean }, Countdown>('archive_utility_countdown', isCountdown),
  deleteCountdown: requestCommand<Revisioned, boolean>('delete_utility_countdown', isBoolean),
  createPhoto: requestCommand<{ id: string; attachmentId: string; caption: string }, Photo>('create_utility_photo', isPhoto),
  editPhoto: requestCommand<Revisioned & { caption: string }, Photo>('edit_utility_photo', isPhoto),
  deletePhoto: requestCommand<Revisioned, boolean>('delete_utility_photo', isBoolean),
  reorderPhotos: requestCommand<Order, boolean>('reorder_utility_photos', isBoolean),
  createLink: requestCommand<NewLink, QuickLink>('create_utility_link', isQuickLink),
  editLink: requestCommand<NewLink & Revisioned, QuickLink>('edit_utility_link', isQuickLink),
  deleteLink: requestCommand<Revisioned, boolean>('delete_utility_link', isBoolean),
  reorderLinks: requestCommand<Order, boolean>('reorder_utility_links', isBoolean),
  importLinks: requestCommand<{ links: NewLink[] }, QuickLink[]>('import_utility_links', isQuickLinks),
}

export const utilitiesKey = ['utilities'] as const
export const shortcutBoardsKey = ['utility-shortcut-boards'] as const

export const useUtilities = () => useQuery<Overview, CommandError>({
  ...localReadOptions, queryKey: utilitiesKey, queryFn: utilityClient.overview, refetchInterval: 60_000,
})
export const useShortcutBoards = () => useQuery<BoardShortcut[], CommandError>({
  ...localReadOptions, queryKey: shortcutBoardsKey, queryFn: utilityClient.boards,
})

export function useUtilityWrite<Input, Output>(run: (value: Input) => Promise<Output>) {
  const client = useQueryClient()
  return useMutation<Output, CommandError, Input>({
    ...localWriteOptions,
    mutationFn: run,
    onSettled: () => client.invalidateQueries({ queryKey: utilitiesKey }),
  })
}

export function useUtilityEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const listeners: (() => void)[] = []
    for (const [scope, queryKey] of [['utilities', utilitiesKey], ['boards', shortcutBoardsKey]] as const) {
      listenForChange(scope, () => { void client.invalidateQueries({ queryKey }) }).then(unlisten => {
        if (disposed) unlisten()
        else listeners.push(unlisten)
      }).catch(() => { /* Focus and Retry still refresh the view. */ })
    }
    return () => {
      disposed = true
      listeners.forEach(unlisten => unlisten())
    }
  }, [client])
}

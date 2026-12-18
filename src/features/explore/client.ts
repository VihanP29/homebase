// Owner: Agent L (M4). Typed native calls for Explore. Errors keep their
// `field` so a stale revision (`conflict`) reads differently from a bad value.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import {
  isConversionResult, isCreateResult, isExploreInboxConversion, isExploreItem, isExploreOverview, isSaveResult,
  type ArchiveChange, type BookmarkChange, type ConversionResult, type ConvertExplore, type CreateResult,
  type ExploreEdit, type ExploreInboxConversion, type ExploreItem, type ExploreOverview, type InboxToExplore,
  type LibrarySave, type NewExploreItem, type SaveResult, type StateChange,
} from './contracts'

export type ExploreError = CaptureError

async function call<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies ExploreError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies ExploreError
  return result
}

export const exploreClient = {
  overview: () => call<ExploreOverview>('get_explore', undefined, isExploreOverview),
  create: (item: NewExploreItem) => call<CreateResult>('create_explore_item', { item }, isCreateResult),
  edit: (edit: ExploreEdit) => call<ExploreItem>('edit_explore_item', { edit }, isExploreItem),
  setBookmarked: (change: BookmarkChange) => call<ExploreItem>('set_explore_bookmarked', { change }, isExploreItem),
  setState: (change: StateChange) => call<ExploreItem>('set_explore_state', { change }, isExploreItem),
  archive: (change: ArchiveChange) => call<ExploreItem>('archive_explore_item', { change }, isExploreItem),
  recordViewed: (id: string) => call<ExploreItem>('record_explore_viewed', { request: { id } }, isExploreItem),
  saveToLibrary: (request: LibrarySave) => call<SaveResult>('save_explore_to_library', { request }, isSaveResult),
  convert: (request: ConvertExplore) => call<ConversionResult>('convert_explore_item', { request }, isConversionResult),
  convertInbox: (request: InboxToExplore) =>
    call<ExploreInboxConversion>('convert_inbox_to_explore', { request }, isExploreInboxConversion),
}

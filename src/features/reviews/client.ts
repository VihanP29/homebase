// Owner: Agent Q (M5). Typed native calls for the Weekly Reset. Errors keep
// their `field` so a refused input reads differently from a stale revision.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import {
  isChanged, isComparison, isDailyExtras, isObjectives, isOverview, isPriority, isReview, isReviewSettings,
  isReviewView, isStartResult,
  type ArchiveTarget, type Comparison, type CompleteReview, type DailyExtras, type JournalSave, type Objectives,
  type Overview, type Priority, type PriorityDone, type RescheduleTask, type Review, type ReviewEdit,
  type ReviewSettings, type ReviewView, type SettingsUpdate, type StartResult, type StartReview,
} from './contracts'

export type ReviewError = CaptureError

async function call<T>(name: string, args: Record<string, unknown>, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies ReviewError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies ReviewError
  return result
}

export const reviewsClient = {
  overview: (timeZone: string) => call<Overview>('get_weekly_reset', { query: { timeZone } }, isOverview),
  view: (id: string, timeZone: string) => call<ReviewView>('get_weekly_review', { query: { id, timeZone } }, isReviewView),
  start: (request: StartReview) => call<StartResult>('start_weekly_review', { request }, isStartResult),
  edit: (edit: ReviewEdit) => call<Review>('edit_weekly_review', { edit }, isReview),
  complete: (request: CompleteReview) => call<Review>('complete_weekly_review', { request }, isReview),
  saveToJournal: (request: JournalSave) => call<Review>('save_weekly_reflection_to_journal', { request }, isReview),
  setPriorityDone: (change: PriorityDone) => call<Priority>('set_weekly_priority_done', { change }, isPriority),
  reschedule: (request: RescheduleTask) => call<boolean>('reschedule_review_task', { request }, isChanged),
  archiveCapture: (request: ArchiveTarget) => call<boolean>('archive_review_capture', { request }, isChanged),
  archiveExplore: (request: ArchiveTarget) => call<boolean>('archive_review_explore_item', { request }, isChanged),
  compare: (id: string, otherId: string) => call<Comparison>('compare_weekly_reviews', { query: { id, otherId } }, isComparison),
  updateSettings: (update: SettingsUpdate) => call<ReviewSettings>('update_weekly_review_settings', { update }, isReviewSettings),
  objectives: (timeZone: string) => call<Objectives>('get_weekly_objectives', { query: { timeZone } }, isObjectives),
  dailyExtras: (date: string, timeZone: string) =>
    call<DailyExtras>('get_daily_review_extras', { query: { date, timeZone } }, isDailyExtras),
}

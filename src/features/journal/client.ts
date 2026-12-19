// Owner: Agent O (M5). Typed native calls for the Journal. Errors keep their
// `field` so a stale revision (`conflict`) reads differently from a bad value.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import {
  isCreateResult, isDayActivity, isDeleteResult, isEntry, isJournalMonth, isJournalStatus, isLinkTargets,
  isSearchHits, isTemplate, isTemplates,
  type ArchiveChange, type CreateResult, type DayActivity, type DayActivityQuery, type DeleteRequest,
  type DeleteResult, type Entry, type EntryEdit, type JournalMonth, type JournalStatus, type LinkTarget,
  type LinkTargetQuery, type MonthQuery, type NewEntry, type NewTemplate, type SearchHit, type SearchQuery,
  type Template, type TemplateDelete, type TemplateEdit,
} from './contracts'

export type JournalError = CaptureError

const isBoolean = (value: unknown): value is boolean => typeof value === 'boolean'

async function call<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies JournalError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies JournalError
  return result
}

export const journalClient = {
  month: (request: MonthQuery) => call<JournalMonth>('get_journal_month', { request }, isJournalMonth),
  entry: (id: string) => call<Entry>('get_journal_entry', { request: { id } }, isEntry),
  status: (date: string) => call<JournalStatus>('get_journal_status', { request: { date } }, isJournalStatus),
  search: (request: SearchQuery) => call<SearchHit[]>('search_journal', { request }, isSearchHits),
  dayActivity: (request: DayActivityQuery) => call<DayActivity>('get_journal_day_activity', { request }, isDayActivity),
  linkTargets: (request: LinkTargetQuery) => call<LinkTarget[]>('get_journal_link_targets', { request }, isLinkTargets),
  templates: () => call<Template[]>('get_journal_templates', undefined, isTemplates),
  create: (entry: NewEntry) => call<CreateResult>('create_journal_entry', { entry }, isCreateResult),
  edit: (edit: EntryEdit) => call<Entry>('edit_journal_entry', { edit }, isEntry),
  archive: (change: ArchiveChange) => call<Entry>('archive_journal_entry', { change }, isEntry),
  delete: (request: DeleteRequest) => call<DeleteResult>('delete_journal_entry', { request }, isDeleteResult),
  createTemplate: (template: NewTemplate) => call<Template>('create_journal_template', { template }, isTemplate),
  editTemplate: (edit: TemplateEdit) => call<Template>('edit_journal_template', { edit }, isTemplate),
  deleteTemplate: (request: TemplateDelete) => call<boolean>('delete_journal_template', { request }, isBoolean),
}

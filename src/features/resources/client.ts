// Owner: Agent J (M3). Typed native calls for the Library. Errors keep their
// `field` so a duplicate URL on edit (`conflict` on `url`) reads differently
// from a stale revision.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import {
  isCreateResult, isInboxConversion, isLibrary, isResource, isResources,
  type CreateResult, type InboxConversion, type InboxToResource, type Library, type NewResource, type ProjectLink,
  type Resource, type ResourceArchive, type ResourceEdit, type ResourceFlags,
} from './contracts'

export type ResourceError = CaptureError

async function call<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies ResourceError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies ResourceError
  return result
}

export const resourceClient = {
  library: () => call<Library>('get_library', undefined, isLibrary),
  projectResources: (projectId: string) =>
    call<Resource[]>('get_project_resources', { request: { projectId } }, isResources),
  create: (resource: NewResource) => call<CreateResult>('create_resource', { resource }, isCreateResult),
  edit: (edit: ResourceEdit) => call<Resource>('edit_resource', { edit }, isResource),
  setFlags: (flags: ResourceFlags) => call<Resource>('set_resource_flags', { flags }, isResource),
  archive: (change: ResourceArchive) => call<Resource>('archive_resource', { change }, isResource),
  recordOpened: (id: string) => call<Resource>('record_resource_opened', { request: { id } }, isResource),
  linkProject: (link: ProjectLink) => call<Resource>('link_resource_project', { link }, isResource),
  unlinkProject: (link: ProjectLink) => call<Resource>('unlink_resource_project', { link }, isResource),
  convertInbox: (request: InboxToResource) =>
    call<InboxConversion>('convert_inbox_to_resource', { request }, isInboxConversion),
}

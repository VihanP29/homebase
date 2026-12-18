// Owner: Agent N (M4). Typed native calls for Library enrichment. Errors keep
// their `field`, like the resource client.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { captureError, type CaptureError } from '../capture/client'
import {
  isAnnotation, isBoolean, isCollection, isCollections, isEnrichment, isIdValue, isOverview, isRecentResources,
  isResourceDetails,
  type Annotation, type AnnotationEdit, type AnnotationRef, type Collection, type CollectionArchive, type CollectionEdit,
  type DetailsEdit, type DuplicateDismissal, type Enrichment, type MemberOrder, type Membership, type NewAnnotation,
  type NewCollection, type NoteLink, type Overview, type RecentResource, type ResourceDetails, type TopicLink,
} from './contracts'

export type LibraryError = CaptureError

async function call<T>(name: string, args: Record<string, unknown> | undefined, valid: (value: unknown) => value is T): Promise<T> {
  if (!isTauri()) throw { code: 'unavailable', retryable: false } satisfies LibraryError
  let result: unknown
  try {
    result = await invoke<unknown>(name, args)
  } catch (error) {
    throw captureError(error)
  }
  if (!valid(result)) throw { code: 'unexpected', retryable: false } satisfies LibraryError
  return result
}

export const libraryClient = {
  overview: () => call<Overview>('get_library_overview', undefined, isOverview),
  enrichment: (resourceId: string) =>
    call<Enrichment>('get_resource_enrichment', { request: { resourceId } }, isEnrichment),
  recent: (limit: number) => call<RecentResource[]>('get_recent_resources', { request: { limit } }, isRecentResources),
  createCollection: (collection: NewCollection) => call<Collection>('create_collection', { collection }, isCollection),
  editCollection: (edit: CollectionEdit) => call<Collection>('edit_collection', { edit }, isCollection),
  archiveCollection: (change: CollectionArchive) => call<Collection>('archive_collection', { change }, isCollection),
  reorderCollections: (ids: string[]) => call<Collection[]>('reorder_collections', { order: { ids } }, isCollections),
  addToCollection: (membership: Membership) => call<Collection>('add_to_collection', { membership }, isCollection),
  removeFromCollection: (membership: Membership) =>
    call<Collection>('remove_from_collection', { membership }, isCollection),
  reorderCollection: (order: MemberOrder) => call<Collection>('reorder_collection', { order }, isCollection),
  setDetails: (edit: DetailsEdit) => call<ResourceDetails>('set_resource_details', { edit }, isResourceDetails),
  createAnnotation: (annotation: NewAnnotation) => call<Annotation>('create_annotation', { annotation }, isAnnotation),
  editAnnotation: (edit: AnnotationEdit) => call<Annotation>('edit_annotation', { edit }, isAnnotation),
  deleteAnnotation: (target: AnnotationRef) => call<string>('delete_annotation', { target }, isIdValue),
  linkTopic: (link: TopicLink) => call<boolean>('link_resource_topic', { link }, isBoolean),
  unlinkTopic: (link: TopicLink) => call<boolean>('unlink_resource_topic', { link }, isBoolean),
  linkNote: (link: NoteLink) => call<boolean>('link_resource_note', { link }, isBoolean),
  unlinkNote: (link: NoteLink) => call<boolean>('unlink_resource_note', { link }, isBoolean),
  dismissHint: (dismissal: DuplicateDismissal) => call<boolean>('dismiss_duplicate_hint', { dismissal }, isBoolean),
}

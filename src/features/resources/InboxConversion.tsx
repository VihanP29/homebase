// Owner: Agent J (M3). Ready-to-mount Inbox pieces for the lead to wire into
// the Inbox conversion menu (InboxInspector's "Convert to…" grid):
// - <ConvertToResourceButton item={item} /> converts a URL or file capture
//   into a Library resource (or the existing resource for that URL or file);
// - <ResourceConversionInfo itemId={item.id} /> shows where a capture went,
//   since 006's `inbox_conversions` (item.conversion) holds tasks and notes only.
import { useState } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import type { InboxItem } from '../capture/contracts'
import type { InboxConversion } from './contracts'
import { resourceMessage } from './logic'
import { useConvertToResource, useLibrary } from './query'
import './resources.css'

/** Whether a capture has something the Library can keep. */
export const canConvertToResource = (item: InboxItem) =>
  item.state === 'inbox' && item.conversion === null && (item.url !== null || item.attachment !== null)

export function conversionMessage(result: InboxConversion): string {
  const title = result.resource?.title ?? 'the resource'
  return result.createdResource
    ? `Saved “${title}” to your Library.`
    : `“${title}” was already in your Library; the capture now points to it.`
}

export function ConvertToResourceButton({ item, projectId, onConverted }: {
  item: InboxItem; projectId?: string; onConverted?: (result: InboxConversion) => void
}) {
  const convert = useConvertToResource()
  // Kept until success, so a retry after a lost reply returns the same resource.
  const [operationId, setOperationId] = useState(() => crypto.randomUUID())
  const [done, setDone] = useState<InboxConversion>()
  const enabled = canConvertToResource(item)

  return <>
    <Button disabled={!enabled || convert.isPending}
      title={enabled ? undefined : 'Only captures with a link or a file can become resources.'}
      onClick={() => convert.mutate({ itemId: item.id, operationId, projectId }, {
        onSuccess: result => { setOperationId(crypto.randomUUID()); setDone(result); onConverted?.(result) },
      })}>
      <span aria-hidden="true">▤</span> Resource</Button>
    {convert.isPending && <p className="muted small" role="status">Saving to Library…</p>}
    {convert.error && <p className="field-error" role="alert">{resourceMessage(convert.error)}</p>}
    {done && <p className="muted small" role="status">{conversionMessage(done)}{' '}
      {done.resourceId && <a href={href('library', done.resourceId)}>Open in Library</a>}</p>}
  </>
}

export function ResourceConversionInfo({ itemId }: { itemId: string }) {
  const library = useLibrary()
  const record = library.data?.inboxConversions.find(entry => entry.itemId === itemId)
  if (!record) return null
  const resource = library.data?.resources.find(entry => entry.id === record.resourceId)
  const when = new Date(record.convertedAt).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
  return <p className="conversion-info resource-conversion-info">
    Saved to the Library on {when}.{' '}
    {resource ? <a href={href('library', resource.id)}>Open “{resource.title}”</a> : 'The resource was deleted.'}
  </p>
}

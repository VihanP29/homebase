// Owner: Agent N (M4). Opening a resource from Library enrichment surfaces
// (Continue, recently accessed). Same behavior as the resource inspector:
// links open in the browser, managed files are saved as a copy.
import { openExternal } from '../../lib/native'
import { captureClient } from '../capture/client'

export type Openable = {
  kind: 'link' | 'file'; url: string | null
  attachment?: { id: string; name: string; mimeType: string } | null
}

/** Throws when the browser or the file is unavailable; the caller explains it. */
export async function openResource(resource: Openable): Promise<void> {
  if (resource.kind === 'link' && resource.url) {
    await openExternal(resource.url)
    return
  }
  if (!resource.attachment) throw new Error('missing file')
  const bytes = await captureClient.readAttachment(resource.attachment.id)
  const url = URL.createObjectURL(new Blob([bytes], { type: resource.attachment.mimeType }))
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = resource.attachment.name
  anchor.click()
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}

export const openFailure = (kind: 'link' | 'file') => kind === 'link'
  ? 'Homebase couldn’t open the link in your browser. Copy it from the resource’s URL field instead.'
  : 'Homebase couldn’t read this file. It may be missing or damaged; restore a backup to recover it.'

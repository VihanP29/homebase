// Owner: Agent L (M4). Ready-to-mount Inbox pieces for the lead to wire into
// the Inbox conversion menu (InboxInspector's "Convert to…" grid):
// - <ConvertToExploreButton item={item} /> turns a capture into an Explore
//   item after the user picks a category and confirms;
// - <ExploreConversionInfo itemId={item.id} /> shows where a capture went,
//   since 006's `inbox_conversions` (item.conversion) holds tasks and notes only.
import { useState } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import type { InboxItem } from '../capture/contracts'
import { categories, type Category, type ExploreInboxConversion } from './contracts'
import { categoryLabels, exploreMessage } from './logic'
import { useConvertInboxToExplore, useExplore } from './query'
import './explore.css'

export const canConvertToExplore = (item: InboxItem) => item.state === 'inbox' && item.conversion === null

/** A first guess from the capture; the user always confirms the category. */
export function suggestCategory(item: Pick<InboxItem, 'url' | 'attachment'>): Category {
  if (item.attachment?.mimeType.startsWith('image/')) return 'inspiration'
  const url = item.url?.toLowerCase() ?? ''
  if (/youtube\.com|youtu\.be|vimeo\.com/.test(url)) return 'video'
  if (/podcasts\.apple\.com|spotify\.com\/episode/.test(url)) return 'podcast'
  if (/maps\.|goo\.gl\/maps|openstreetmap/.test(url)) return 'place'
  if (url) return 'article'
  return 'try'
}

export function ConvertToExploreButton({ item, onConverted }: {
  item: InboxItem; onConverted?: (result: ExploreInboxConversion) => void
}) {
  const convert = useConvertInboxToExplore()
  const [choosing, setChoosing] = useState(false)
  const [category, setCategory] = useState<Category>(() => suggestCategory(item))
  // Kept until success, so a retry after a lost reply returns the same item.
  const [operationId, setOperationId] = useState(() => crypto.randomUUID())
  const [done, setDone] = useState<ExploreInboxConversion>()
  const enabled = canConvertToExplore(item)

  return <>
    {!choosing
      ? <Button disabled={!enabled || convert.isPending} onClick={() => setChoosing(true)}>
        <span aria-hidden="true">✦</span> Explore</Button>
      : <div className="explore-confirm" role="group" aria-label="Save to Explore">
        <label className="explore-field">
          <span className="explore-field-label">Explore category</span>
          <select value={category} onChange={event => setCategory(event.target.value as Category)} autoFocus>
            {categories.map(entry => <option key={entry} value={entry}>{categoryLabels[entry]}</option>)}
          </select>
        </label>
        <div className="form-actions">
          <Button className="primary" disabled={convert.isPending}
            onClick={() => convert.mutate({ itemId: item.id, operationId, category }, {
              onSuccess: result => {
                setOperationId(crypto.randomUUID()); setDone(result); setChoosing(false); onConverted?.(result)
              },
            })}>{convert.isPending ? 'Saving…' : 'Save to Explore'}</Button>
          <Button disabled={convert.isPending} onClick={() => setChoosing(false)}>Cancel</Button>
        </div>
      </div>}
    {convert.error && <p className="field-error" role="alert">{exploreMessage(convert.error)}</p>}
    {done && <p className="muted small" role="status">Saved “{done.exploreItem?.title ?? 'the item'}” to Explore.{' '}
      {done.exploreItemId && <a href={href('explore', done.exploreItemId)}>Open in Explore</a>}</p>}
  </>
}

export function ExploreConversionInfo({ itemId }: { itemId: string }) {
  const explore = useExplore()
  const record = explore.data?.inboxConversions.find(entry => entry.itemId === itemId)
  if (!record) return null
  const item = explore.data?.items.find(entry => entry.id === record.exploreItemId)
  const when = new Date(record.convertedAt).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
  return <p className="conversion-info explore-conversion-info">
    Saved to Explore on {when}.{' '}
    {item ? <a href={href('explore', item.id)}>Open “{item.title}”</a> : 'The Explore item was deleted.'}
  </p>
}

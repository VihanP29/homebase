// Owner: Agent L (M4). One Explore card as in the mock: image or category
// tile, title, a short line, the group chip and a bookmark toggle. Also used
// as a compact summary (e.g. for a board card, wired by the lead).
import { navigate } from '../../app/routes'
import { useAttachmentUrl } from '../capture/query'
import type { ExploreItem } from './contracts'
import { categoryGlyphs, categoryLabels, durationLabel, exploreMessage, groupLabel, subtitle } from './logic'
import { useBookmarkExplore } from './query'

export function ExploreThumb({ item, className = '' }: { item: ExploreItem; className?: string }) {
  const preview = useAttachmentUrl(item.image)
  return <div className={`explore-thumb cat-${item.category} ${className}`}>
    {preview.url
      ? <img src={preview.url} alt="" />
      : <span className="explore-thumb-glyph" aria-hidden="true">{categoryGlyphs[item.category]}</span>}
    {item.estimatedMinutes !== null && <span className="explore-duration">{durationLabel(item.estimatedMinutes)}</span>}
  </div>
}

export function ExploreCard({ item, selected, now }: { item: ExploreItem; selected: boolean; now: number }) {
  const bookmark = useBookmarkExplore()
  const bookmarked = item.bookmarkedAt !== null
  const archived = item.archivedAt !== null
  return <li className={`explore-card${selected ? ' selected' : ''}`}>
    <ExploreThumb item={item} />
    <div className="explore-card-body">
      <button type="button" className="explore-card-title" aria-current={selected ? 'true' : undefined}
        onClick={() => navigate('explore', item.id)}>{item.title}</button>
      <p className="muted small explore-card-sub">{subtitle(item, now)}</p>
      <div className="explore-card-foot">
        <span className={`chip explore-chip cat-${item.category}`} title={categoryLabels[item.category]}>{groupLabel(item.category)}</span>
        {item.state === 'experienced' && <span className="chip">Experienced</span>}
        <button type="button" className="explore-bookmark" aria-pressed={bookmarked}
          aria-label={`${bookmarked ? 'Remove bookmark from' : 'Bookmark'} ${item.title}`}
          disabled={archived || bookmark.isPending}
          onClick={() => bookmark.mutate({ id: item.id, expectedRevision: item.revision, bookmarked: !bookmarked })}>
          <span aria-hidden="true">{bookmarked ? '★' : '☆'}</span>
        </button>
      </div>
      {bookmark.error && <p className="field-error" role="alert">{exploreMessage(bookmark.error)}</p>}
    </div>
  </li>
}

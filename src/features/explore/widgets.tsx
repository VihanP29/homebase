// Home widget `saved-places` (owner: Agent L, M4): saved places, restaurants
// and travel ideas from the same Explore records as the workspace.
import { href } from '../../app/routes'
import { Button, ErrorNotice } from '../../components/ui'
import { CheckField, NumberField, TitleField } from '../../widgets/common'
import { intIn, record, validTitle, type WidgetDefinition, type WidgetSettingsProps } from '../../widgets/registry'
import { categoryGlyphs, categoryLabels, savedPlaces } from './logic'
import { useExplore } from './query'
import './explore.css'

export type SavedPlacesConfig = { title: string; limit: number; bookmarkedOnly: boolean }

export function decodeSavedPlaces(version: number, input: unknown): SavedPlacesConfig | undefined {
  const data = record(input)
  if (version !== 1 || !data || Object.keys(data).length !== 3 || !validTitle(data.title)
      || !intIn(data.limit, 1, 50) || typeof data.bookmarkedOnly !== 'boolean') return
  return { title: data.title, limit: data.limit, bookmarkedOnly: data.bookmarkedOnly }
}

export function SavedPlacesWidget({ config }: { config: SavedPlacesConfig }) {
  const query = useExplore()
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted">Loading saved places…</p>
  const places = savedPlaces(query.data.items, config.bookmarkedOnly)
  if (places.length === 0) return <div className="w-explore">
    <p className="muted small">{config.bookmarkedOnly
      ? 'No bookmarked places yet. Bookmark a place, restaurant or trip in Explore.'
      : 'No saved places yet. Keep restaurants, places and trips in Explore.'}</p>
    <a className="small" href={href('explore')}>Open Explore</a>
  </div>
  return <div className="w-explore">
    <ul>{places.slice(0, config.limit).map(place => <li key={place.id}>
      <span className="w-explore-glyph" aria-hidden="true">{categoryGlyphs[place.category]}</span>
      <span>
        <a href={href('explore', place.id)}>{place.title}</a>
        <span className="muted small">{categoryLabels[place.category]}{place.location ? ` · ${place.location}` : ''}</span>
      </span>
      {place.bookmarkedAt !== null && <span className="w-explore-star" title="Bookmarked">
        <span aria-hidden="true">★</span><span className="explore-hidden-label">Bookmarked</span></span>}
    </li>)}</ul>
    {places.length > config.limit && <a className="small" href={href('explore')}>{places.length - config.limit} more in Explore</a>}
  </div>
}

function SavedPlacesSettings({ config, onChange }: WidgetSettingsProps<SavedPlacesConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label="Places shown" value={config.limit} min={1} max={50} onChange={limit => onChange({ ...config, limit })} />
    <CheckField label="Bookmarked only" checked={config.bookmarkedOnly} onChange={bookmarkedOnly => onChange({ ...config, bookmarkedOnly })} />
  </>
}

export const savedPlacesWidget: WidgetDefinition<SavedPlacesConfig> = {
  id: 'saved-places', title: 'Saved places', description: 'Places, restaurants and trips saved in Explore',
  category: 'discovery', glyph: '⌖', workspace: 'explore', version: 1, privacy: 'local',
  size: { minColumns: 3, defaultColumns: 4, maxColumns: 8, minRows: 4, defaultRows: 6, maxRows: 16 },
  decode: decodeSavedPlaces, defaultConfig: () => ({ title: 'Saved places', limit: 6, bookmarkedOnly: false }),
  View: SavedPlacesWidget, Settings: SavedPlacesSettings,
}

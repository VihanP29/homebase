import { useEffect, useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { commandError, type CommandError } from '../../lib/contracts'
import { openExternal } from '../../lib/native'
import { hostOf } from '../../widgets/QuickLinksWidget'
import { CheckField, NumberField, TitleField } from '../../widgets/common'
import type { WidgetDefinition, WidgetSettingsProps, WidgetViewProps } from '../../widgets/registry'
import { useAttachmentUrl } from '../capture/query'
import {
  decodeBoards, decodeClocks, decodeCountdowns, decodeLinks, decodePhotos, decodeTasks, validZone,
  type BoardConfig, type ClockConfig, type CountdownConfig, type LinksConfig, type PhotoConfig, type TaskConfig,
} from './config'
import type { Photo } from './contracts'
import { clockDisplay, clockLabel, visibleCountdowns } from './logic'
import { CountdownManagement, LinkManagement, PhotoManagement } from './Management'
import {
  BoardSettings, BoardShortcuts, CustomTaskList, CustomTaskSettings, decodeNoteWidget,
  NoteSettings, ReadState, SharedNote, type NoteWidgetConfig,
} from './ReferenceWidgets'
import { useUtilities, useUtilityWrite, utilityClient } from './query'
import '../notes/notes.css'
import './utilities.css'

function ClockView({ config }: WidgetViewProps<ClockConfig>) {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    if (!config.clocks.length) return
    const timer = window.setInterval(() => setNow(new Date()), 1_000)
    return () => window.clearInterval(timer)
  }, [config.clocks.length])
  if (!config.clocks.length) return <p className="muted">Add time zones in this widget’s settings.</p>
  return <ul className="utility-list utility-clocks">{config.clocks.map((clock, index) => {
    const { time, date } = clockDisplay(clock, config.hour12, now)
    return <li key={index}><div><strong>{clockLabel(clock)}</strong><small className="muted">{date}</small></div>
      <time dateTime={now.toISOString()}>{time}</time></li>
  })}</ul>
}

function ClockSettings({ config, onChange }: WidgetSettingsProps<ClockConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <CheckField label="Use 12-hour time" checked={config.hour12} onChange={hour12 => onChange({ ...config, hour12 })} />
    {config.clocks.map((clock, index) => <fieldset className="utility-management" key={index}>
      <legend>{clockLabel(clock) || 'Clock'}</legend>
      <label className="w-field">Time zone
        <input value={clock.zone} placeholder="Europe/Lisbon" maxLength={64} aria-invalid={!validZone(clock.zone)}
          onChange={event => onChange({ ...config, clocks: config.clocks.map((other, i) => i === index ? { ...other, zone: event.target.value.trim() } : other) })} />
        {!validZone(clock.zone) && <span className="w-field-error">Use an IANA time zone, such as Europe/Lisbon.</span>}
      </label>
      <label className="w-field">Label (optional)
        <input value={clock.label} maxLength={60}
          onChange={event => onChange({ ...config, clocks: config.clocks.map((other, i) => i === index ? { ...other, label: event.target.value } : other) })} />
      </label>
      <Button onClick={() => onChange({ ...config, clocks: config.clocks.filter((_, i) => i !== index) })}>Remove clock</Button>
    </fieldset>)}
    <Button disabled={config.clocks.length >= 8}
      onClick={() => onChange({ ...config, clocks: [...config.clocks, { zone: 'UTC', label: '' }] })}>Add clock</Button>
  </>
}

function CountdownView({ config, birthdays }: WidgetViewProps<CountdownConfig> & { birthdays: boolean }) {
  const query = useUtilities()
  const noun = birthdays ? 'birthdays' : 'countdowns'
  if (!query.data) return <ReadState label={noun} error={query.error} retry={() => void query.refetch()} />
  const items = visibleCountdowns(query.data.countdowns, birthdays, config.limit)
  if (!items.length) return <p className="muted">
    {birthdays ? 'No birthdays in the next 60 days.' : 'No upcoming events or travel.'} Manage {noun} in this widget’s settings.
  </p>
  return <ul className="utility-list">{items.map(item => {
    const format = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeZone: 'UTC' })
    const date = format.format(new Date(`${item.next.date}T12:00:00Z`))
    const time = item.time ? ` · ${item.time} ${item.timezone}` : ''
    return <li key={item.id}>
      <div><strong>{item.title}</strong><small className="muted"><time dateTime={item.next.date}>{date}</time>{time}</small>
        {item.notes && <small className="muted">{item.notes}</small>}
      </div>
      <span className="utility-count">{item.next.daysAway === 0 ? 'Today' : `${item.next.daysAway}d`}</span>
    </li>
  })}</ul>
}

function CountdownSettings({ config, onChange, birthdays }: WidgetSettingsProps<CountdownConfig> & { birthdays: boolean }) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <NumberField label={birthdays ? 'Birthdays shown' : 'Countdowns shown'} value={config.limit} min={1} max={20}
      onChange={limit => onChange({ ...config, limit })} />
    <CountdownManagement birthdays={birthdays} />
  </>
}

function PhotoFrame({ photo }: { photo: Photo }) {
  const { url, error } = useAttachmentUrl(photo.attachment)
  const [broken, setBroken] = useState(false)
  return <figure className="utility-photo">
    {error || broken ? <p role="alert" className="muted">Photo unavailable.</p>
      : url ? <img src={url} alt={photo.caption ? '' : photo.attachment.name} onError={() => setBroken(true)} />
        : <p role="status" className="muted">Loading photo…</p>}
    {photo.caption && <figcaption>{photo.caption}</figcaption>}
  </figure>
}

const PHOTOS_PER_PAGE = 6

function PhotoView({ config }: WidgetViewProps<PhotoConfig>) {
  const query = useUtilities()
  const [index, setIndex] = useState(0)
  const [paused, setPaused] = useState(() => typeof window !== 'undefined'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches)
  const count = query.data?.photos.length ?? 0
  const compact = config.mode === 'rotate'
  const pages = compact ? count : Math.ceil(count / PHOTOS_PER_PAGE)
  const current = pages > 0 ? index % pages : 0
  useEffect(() => {
    if (paused || !compact || pages < 2) return
    const timer = window.setInterval(() => setIndex(i => (i + 1) % pages), config.interval * 1_000)
    return () => window.clearInterval(timer)
  }, [compact, pages, paused, config.interval])
  if (!query.data) return <ReadState label="photos" error={query.error} retry={() => void query.refetch()} />
  if (!count) return <p className="muted">Add photos in this widget’s settings.</p>
  const start = compact ? current : current * PHOTOS_PER_PAGE
  const shown = query.data.photos.slice(start, start + (compact ? 1 : PHOTOS_PER_PAGE))
  return <div className="utility-gallery">
    <div className={compact ? 'utility-photo-single' : 'utility-photo-grid'}>
      {shown.map(photo => <PhotoFrame key={photo.id} photo={photo} />)}
    </div>
    {pages > 1 && <div className="utility-actions">
      <Button onClick={() => setIndex((current + pages - 1) % pages)}>Previous</Button>
      <span className="muted small">{current + 1} / {pages}</span>
      <Button onClick={() => setIndex((current + 1) % pages)}>Next</Button>
      {compact && <Button onClick={() => setPaused(value => !value)}>{paused ? 'Resume' : 'Pause'}</Button>}
    </div>}
  </div>
}

function PhotoSettings({ config, onChange }: WidgetSettingsProps<PhotoConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <label className="w-field">View
      <select value={config.mode} onChange={event => onChange({ ...config, mode: event.target.value === 'grid' ? 'grid' : 'rotate' })}>
        <option value="rotate">Rotating photos</option><option value="grid">Grid</option>
      </select>
    </label>
    {config.mode === 'rotate' && <NumberField label="Seconds per photo" value={config.interval} min={5} max={120}
      onChange={interval => onChange({ ...config, interval })} />}
    <PhotoManagement />
  </>
}

function LinkView({ config }: WidgetViewProps<LinksConfig>) {
  const query = useUtilities()
  const [error, setError] = useState<CommandError | null>(null)
  const shared = query.data?.links.map(link => ({ label: link.title, url: link.url })) ?? []
  const links = [...shared, ...config.legacyLinks.filter(link => !shared.some(item => item.url === link.url))]
  return <>
    {!query.data && <ReadState label="links" error={query.error} retry={() => void query.refetch()} />}
    {query.data && !links.length && <p className="muted">Add links in this widget’s settings.</p>}
    {links.length > 0 && <ul className="w-links">{links.map((link, index) => <li key={`${index}-${link.url}`}>
      <button type="button" className="w-link" title={link.url} onClick={() => {
        setError(null)
        void openExternal(link.url).catch(failure => setError(commandError(failure)))
      }}><span>{link.label}</span><span className="muted small">{hostOf(link.url)}</span></button>
    </li>)}</ul>}
    {error && <ErrorNotice error={error}><Button onClick={() => setError(null)}>Dismiss</Button></ErrorNotice>}
  </>
}

function LinkSettings({ config, onChange }: WidgetSettingsProps<LinksConfig>) {
  const migrate = useUtilityWrite(utilityClient.importLinks)
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    {config.legacyLinks.length > 0 && <div className="utility-form">
      <p className="muted">Move links saved in this widget to the shared collection.</p>
      <ul className="utility-list">{config.legacyLinks.map((link, index) => <li key={`${index}-${link.url}`}>
        <span>{link.label}<small className="muted">{link.url}</small></span>
        <Button disabled={migrate.isPending} aria-label={`Remove saved link ${link.label}`}
          onClick={() => onChange({ ...config, legacyLinks: config.legacyLinks.filter((_, at) => at !== index) })}>Remove</Button>
      </li>)}</ul>
      <Button disabled={migrate.isPending} onClick={() => migrate.mutate({
        links: config.legacyLinks.map(link => ({ id: crypto.randomUUID(), title: link.label, url: link.url })),
      }, { onSuccess: () => onChange({ ...config, legacyLinks: [] }) })}>
        {migrate.isPending ? 'Importing…' : 'Import saved links'}
      </Button>
      {migrate.error && <ErrorNotice error={migrate.error} />}
    </div>}
    <LinkManagement />
  </>
}

const standard = { version: 1, privacy: 'local', size: {
  minColumns: 2, defaultColumns: 4, maxColumns: 8, minRows: 3, defaultRows: 6, maxRows: 16,
} } as const

export const worldClocksWidget: WidgetDefinition<ClockConfig> = {
  ...standard, id: 'world-clocks', title: 'World clocks', description: 'Local times in the places you choose',
  category: 'personal', glyph: '◷', decode: decodeClocks, View: ClockView, Settings: ClockSettings,
  defaultConfig: () => ({ title: 'World clocks', clocks: [{ zone: 'UTC', label: 'UTC' }], hour12: false }),
}
export const countdownsWidget: WidgetDefinition<CountdownConfig> = {
  ...standard, id: 'countdowns', title: 'Countdowns', description: 'Days until your events and trips',
  category: 'personal', glyph: '◴', decode: decodeCountdowns, defaultConfig: () => ({ title: 'Countdowns', limit: 6 }),
  View: props => <CountdownView {...props} birthdays={false} />, Settings: props => <CountdownSettings {...props} birthdays={false} />,
}
export const birthdaysWidget: WidgetDefinition<CountdownConfig> = {
  ...standard, id: 'birthdays', title: 'Birthdays', description: 'Birthdays coming up in the next 60 days',
  category: 'personal', glyph: '☆', decode: decodeCountdowns, defaultConfig: () => ({ title: 'Birthdays', limit: 6 }),
  View: props => <CountdownView {...props} birthdays />, Settings: props => <CountdownSettings {...props} birthdays />,
}
export const photosWidget: WidgetDefinition<PhotoConfig> = {
  ...standard, id: 'photos', title: 'Photos', description: 'Your photos in a rotating view or grid',
  category: 'customization', glyph: '▣', decode: decodePhotos, View: PhotoView, Settings: PhotoSettings,
  defaultConfig: () => ({ title: 'Photos', mode: 'rotate', interval: 15 }),
}
export const quickLinksWidget: WidgetDefinition<LinksConfig> = {
  ...standard, id: 'quick-links', title: 'Quick links', description: 'Websites you open often',
  category: 'customization', glyph: '↗', version: 2, decode: decodeLinks, View: LinkView, Settings: LinkSettings,
  size: { ...standard.size, defaultColumns: 3 },
  defaultConfig: () => ({ title: 'Quick links', legacyLinks: [] }),
}
export const sharedNoteWidget: WidgetDefinition<NoteWidgetConfig> = {
  ...standard, id: 'note', title: 'Note', description: 'Show and edit one of your notes',
  category: 'customization', glyph: '✎', workspace: 'notes', decode: decodeNoteWidget, View: SharedNote, Settings: NoteSettings,
  size: { ...standard.size, defaultColumns: 3 },
  defaultConfig: () => ({ title: 'Note', noteId: null }),
}
export const customListWidget: WidgetDefinition<TaskConfig> = {
  ...standard, id: 'custom-list', title: 'Custom list', description: 'Tasks filtered by area, list, tag, due date and priority',
  category: 'customization', glyph: '☑', workspace: 'tasks', decode: decodeTasks, View: CustomTaskList, Settings: CustomTaskSettings,
  size: { minColumns: 3, defaultColumns: 5, maxColumns: 12, minRows: 4, defaultRows: 7, maxRows: 20 },
  defaultConfig: () => ({ title: 'Custom list', areaId: null, listId: null, tagId: null, window: 'any', priority: 'any', limit: 8 }),
}
export const boardShortcutsWidget: WidgetDefinition<BoardConfig> = {
  ...standard, id: 'board-shortcuts', title: 'Board shortcuts', description: 'Open the boards you choose',
  category: 'customization', glyph: '▱', workspace: 'boards', decode: decodeBoards, View: BoardShortcuts, Settings: BoardSettings,
  defaultConfig: () => ({ title: 'Board shortcuts', boardIds: [] }),
}

// Owner: Agent L (M4). Explore item inspector with every §11 property: title,
// category, description, link, image, estimated duration, optional cost and
// location, tags, interest, context (setting, medium, energy), date saved and
// last viewed. Actions: open link, bookmark, experienced / revisit, archive /
// restore, keep in Library, and intentional conversion.
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { openExternal } from '../../lib/native'
import { limits } from '../capture/contracts'
import { useUpload } from '../capture/query'
import {
  categories, energies, exploreLimits, media, settings,
  type Category, type CostLevel, type Energy, type ExploreEdit, type ExploreItem, type InterestLevel, type Medium, type Setting,
} from './contracts'
import { ConvertPanel } from './ConvertPanel'
import { ExploreThumb } from './ExploreCard'
import {
  categoryLabels, costNames, energyLabels, exploreMessage, formatDay, mediumLabels, parseTags, settingLabels,
} from './logic'
import { useArchiveExplore, useBookmarkExplore, useEditExplore, useExploreState, useRecordViewed, useSaveToLibrary } from './query'

type Draft = {
  title: string; category: Category; description: string; url: string; minutes: string; cost: string
  location: string; interest: string; setting: string; medium: string; energy: string; tags: string
}

const draftOf = (item: ExploreItem): Draft => ({
  title: item.title, category: item.category, description: item.description, url: item.url ?? '',
  minutes: item.estimatedMinutes?.toString() ?? '', cost: item.costLevel?.toString() ?? '',
  location: item.location ?? '', interest: item.interestLevel?.toString() ?? '', setting: item.setting ?? '',
  medium: item.medium ?? '', energy: item.energy ?? '', tags: item.tags.map(tag => tag.name).join(', '),
})

const same = (a: Draft, b: Draft) => (Object.keys(a) as (keyof Draft)[]).every(key => a[key] === b[key])
const orNull = <T,>(value: string) => (value === '' ? null : value as unknown as T)

/** A revision-checked full edit from the item plus changes. */
export function editOf(item: ExploreItem, changes: Partial<ExploreEdit> = {}): ExploreEdit {
  return {
    id: item.id, expectedRevision: item.revision, title: item.title, category: item.category,
    description: item.description, url: item.url, imageAttachmentId: item.image?.id ?? null,
    estimatedMinutes: item.estimatedMinutes, costLevel: item.costLevel, location: item.location,
    interestLevel: item.interestLevel, setting: item.setting, medium: item.medium, energy: item.energy,
    tags: item.tags.map(tag => tag.name), resourceId: item.resourceId, ...changes,
  }
}

export function ExploreDetail({ item, onClose }: { item: ExploreItem; onClose: () => void }) {
  const [draft, setDraft] = useState(() => draftOf(item))
  const [base, setBase] = useState(() => draftOf(item))
  const edit = useEditExplore()
  const bookmark = useBookmarkExplore()
  const state = useExploreState()
  const archive = useArchiveExplore()
  const viewed = useRecordViewed()
  const [openError, setOpenError] = useState<string>()
  const archived = item.archivedAt !== null
  const dirty = !same(draft, base)
  // Another window saved while this draft was untouched: show the new values.
  const saved = draftOf(item)
  if (!dirty && !same(saved, base)) { setBase(saved); setDraft(saved) }

  // Opening the detail counts as viewing it (tracking only, once per item).
  const recorded = useRef<string | null>(null)
  const record = viewed.mutate
  useEffect(() => {
    if (recorded.current === item.id) return
    recorded.current = item.id
    record(item.id)
  }, [item.id, record])

  const set = <K extends keyof Draft>(key: K, value: Draft[K]) => setDraft(current => ({ ...current, [key]: value }))
  const save = (event: FormEvent) => {
    event.preventDefault()
    if (!dirty || edit.isPending) return
    const minutes = draft.minutes.trim() === '' ? null : Number(draft.minutes)
    edit.mutate(editOf(item, {
      title: draft.title, category: draft.category, description: draft.description,
      url: draft.url.trim() || null, estimatedMinutes: minutes !== null && Number.isFinite(minutes) ? Math.round(minutes) : null,
      costLevel: draft.cost === '' ? null : Number(draft.cost) as CostLevel, location: draft.location.trim() || null,
      interestLevel: draft.interest === '' ? null : Number(draft.interest) as InterestLevel,
      setting: orNull<Setting>(draft.setting), medium: orNull<Medium>(draft.medium), energy: orNull<Energy>(draft.energy),
      tags: parseTags(draft.tags),
    }), { onSuccess: next => { const fresh = draftOf(next); setBase(fresh); setDraft(fresh) } })
  }

  const open = async () => {
    if (!item.url) return
    setOpenError(undefined)
    try {
      await openExternal(item.url)
      record(item.id)
    } catch {
      setOpenError('Homebase couldn’t open the link in your browser. Copy it from the Link field instead.')
    }
  }

  const failure = edit.error ?? bookmark.error ?? state.error ?? archive.error
  const keyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape' && !dirty) { event.stopPropagation(); onClose() }
  }

  return <aside className="card inspector explore-detail" aria-labelledby="explore-detail-title" onKeyDown={keyDown}>
    <div className="explore-detail-head">
      <h2 id="explore-detail-title">{item.title}</h2>
      <Button aria-label="Close item" onClick={onClose}>✕</Button>
    </div>
    <ExploreThumb item={item} className="large" />
    <p className="muted small explore-detail-meta">
      {categoryLabels[item.category]}{item.host && <> · {item.host}</>}
      <br />Saved {formatDay(item.createdAt)}
      {item.lastViewedAt !== null && <> · Last viewed {formatDay(item.lastViewedAt)}</>}
      {item.timesExperienced > 0 && <><br />Experienced {item.timesExperienced === 1 ? 'once' : `${item.timesExperienced} times`}
        {item.experiencedAt !== null && <> · last on {formatDay(item.experiencedAt)}</>}</>}
    </p>
    {archived && <p className="notice" role="status">Archived. Restore it to edit or pursue it; nothing was lost.</p>}

    <div className="form-actions">
      {item.url && <Button className="primary" onClick={() => void open()}>Open link</Button>}
      <Button aria-pressed={item.bookmarkedAt !== null} disabled={archived || bookmark.isPending}
        onClick={() => bookmark.mutate({ id: item.id, expectedRevision: item.revision, bookmarked: item.bookmarkedAt === null })}>
        <span aria-hidden="true">{item.bookmarkedAt !== null ? '★' : '☆'}</span> {item.bookmarkedAt !== null ? 'Bookmarked' : 'Bookmark'}</Button>
      {item.state === 'saved'
        ? <Button disabled={archived || state.isPending}
          onClick={() => state.mutate({ id: item.id, expectedRevision: item.revision, state: 'experienced' })}>
          ✓ Mark experienced</Button>
        : <Button disabled={archived || state.isPending}
          onClick={() => state.mutate({ id: item.id, expectedRevision: item.revision, state: 'saved' })}>
          ↺ Revisit</Button>}
    </div>
    {openError && <p className="field-error" role="alert">{openError}</p>}

    <form className="explore-edit" onSubmit={save} aria-label="Edit item">
      <label className="explore-field">
        <span className="explore-field-label">Title</span>
        <input value={draft.title} maxLength={exploreLimits.titleChars} disabled={archived} required
          onChange={event => set('title', event.target.value)} />
      </label>
      <label className="explore-field">
        <span className="explore-field-label">Category</span>
        <select value={draft.category} disabled={archived} onChange={event => set('category', event.target.value as Category)}>
          {categories.map(entry => <option key={entry} value={entry}>{categoryLabels[entry]}</option>)}
        </select>
      </label>
      <label className="explore-field">
        <span className="explore-field-label">Description</span>
        <textarea rows={4} value={draft.description} maxLength={exploreLimits.descriptionChars} disabled={archived}
          placeholder="What it is, why it caught your eye…" onChange={event => set('description', event.target.value)} />
      </label>
      <label className="explore-field">
        <span className="explore-field-label">Link</span>
        <input type="url" value={draft.url} maxLength={exploreLimits.urlChars} disabled={archived} placeholder="https://…"
          onChange={event => set('url', event.target.value)} />
      </label>
      <div className="explore-field-grid">
        <label className="explore-field">
          <span className="explore-field-label">Duration (minutes)</span>
          <input type="number" min={1} max={exploreLimits.minutes} step={1} inputMode="numeric" value={draft.minutes}
            disabled={archived} placeholder="Optional" onChange={event => set('minutes', event.target.value)} />
        </label>
        <label className="explore-field">
          <span className="explore-field-label">Cost</span>
          <select value={draft.cost} disabled={archived} onChange={event => set('cost', event.target.value)}>
            <option value="">Not set</option>
            {([0, 1, 2, 3] as CostLevel[]).map(level => <option key={level} value={level}>{costNames[level]}</option>)}
          </select>
        </label>
        <label className="explore-field">
          <span className="explore-field-label">Interest</span>
          <select value={draft.interest} disabled={archived} onChange={event => set('interest', event.target.value)}>
            <option value="">Not set</option>
            {[1, 2, 3, 4, 5].map(level => <option key={level} value={level}>{'●'.repeat(level)} {level} of 5</option>)}
          </select>
        </label>
        <label className="explore-field">
          <span className="explore-field-label">Location</span>
          <input value={draft.location} maxLength={exploreLimits.locationChars} disabled={archived} placeholder="Optional"
            onChange={event => set('location', event.target.value)} />
        </label>
        <label className="explore-field">
          <span className="explore-field-label">Setting</span>
          <select value={draft.setting} disabled={archived} onChange={event => set('setting', event.target.value)}>
            <option value="">Not set</option>
            {settings.map(entry => <option key={entry} value={entry}>{settingLabels[entry]}</option>)}
          </select>
        </label>
        <label className="explore-field">
          <span className="explore-field-label">Medium</span>
          <select value={draft.medium} disabled={archived} onChange={event => set('medium', event.target.value)}>
            <option value="">Not set</option>
            {media.map(entry => <option key={entry} value={entry}>{mediumLabels[entry]}</option>)}
          </select>
        </label>
        <label className="explore-field">
          <span className="explore-field-label">Energy</span>
          <select value={draft.energy} disabled={archived} onChange={event => set('energy', event.target.value)}>
            <option value="">Not set</option>
            {energies.map(entry => <option key={entry} value={entry}>{energyLabels[entry]}</option>)}
          </select>
        </label>
      </div>
      <label className="explore-field">
        <span className="explore-field-label">Tags</span>
        <input value={draft.tags} disabled={archived} placeholder="Comma separated" onChange={event => set('tags', event.target.value)} />
      </label>
      {!archived && <div className="form-actions">
        <Button type="submit" className="primary" disabled={!dirty || edit.isPending}>{edit.isPending ? 'Saving…' : 'Save'}</Button>
        {dirty && <Button onClick={() => setDraft(base)}>Discard changes</Button>}
      </div>}
    </form>
    {failure && <p className="field-error" role="alert">{exploreMessage(failure)}</p>}

    <ImageField item={item} />
    <LibraryLink item={item} />
    <ConvertPanel item={item} />

    {item.sourceInboxItemId && <p className="muted small">
      From an <a href={href('inbox', item.sourceInboxItemId)}>Inbox capture</a>.</p>}
    <div className="form-actions explore-detail-footer">
      <Button disabled={archive.isPending}
        onClick={() => archive.mutate({ id: item.id, expectedRevision: item.revision, archived: !archived })}>
        {archived ? 'Restore' : 'Archive'}</Button>
      {!archived && <span className="muted small">Archiving keeps everything; restore it any time.</span>}
    </div>
  </aside>
}

function ImageField({ item }: { item: ExploreItem }) {
  const upload = useUpload()
  const edit = useEditExplore()
  const input = useRef<HTMLInputElement>(null)
  const [problem, setProblem] = useState<string>()
  // One attachment id per chosen file, so a retry never stores it twice.
  const attempt = useRef<{ file: File; id: string } | null>(null)
  const archived = item.archivedAt !== null
  const busy = upload.isPending || edit.isPending

  const choose = async (file: File | undefined) => {
    if (!file || busy) return
    if (!file.type.startsWith('image/')) { setProblem('Choose an image file (PNG, JPEG, GIF or WebP).'); return }
    if (file.size === 0 || file.size > limits.attachmentBytes) { setProblem('Choose an image between 1 byte and 25 MB.'); return }
    setProblem(undefined)
    if (attempt.current?.file !== file) attempt.current = { file, id: crypto.randomUUID() }
    try {
      const attachment = await upload.mutateAsync({ file, name: file.name, id: attempt.current.id })
      if (!attachment.mimeType.startsWith('image/')) { setProblem('That file isn’t an image Homebase can show.'); return }
      edit.mutate(editOf(item, { imageAttachmentId: attachment.id }), { onSuccess: () => { attempt.current = null } })
    } catch { /* Shown through upload.error. */ }
    if (input.current) input.current.value = ''
  }

  const error = upload.error ?? edit.error
  return <section className="explore-image" aria-labelledby={`image-${item.id}`}>
    <h3 id={`image-${item.id}`} className="explore-field-label">Image</h3>
    {!archived && <div className="form-actions">
      <Button disabled={busy} onClick={() => input.current?.click()}>{item.image ? 'Replace image…' : 'Add image…'}</Button>
      {item.image && <Button disabled={busy} onClick={() => edit.mutate(editOf(item, { imageAttachmentId: null }))}>Remove image</Button>}
      <input ref={input} type="file" accept="image/png,image/jpeg,image/gif,image/webp" hidden tabIndex={-1} aria-hidden="true"
        onChange={event => void choose(event.target.files?.[0])} />
    </div>}
    {!item.image && archived && <p className="muted small">No image.</p>}
    {busy && <p className="muted small" role="status">{upload.isPending ? 'Storing image…' : 'Saving…'}</p>}
    {problem && <p className="field-error" role="alert">{problem}</p>}
    {!problem && error && <p className="field-error" role="alert">{exploreMessage(error)}</p>}
  </section>
}

function LibraryLink({ item }: { item: ExploreItem }) {
  const save = useSaveToLibrary()
  const edit = useEditExplore()
  const [resourceId] = useState(() => crypto.randomUUID())
  const [message, setMessage] = useState<string>()
  const archived = item.archivedAt !== null
  const error = save.error ?? edit.error

  return <section className="explore-library" aria-labelledby={`library-${item.id}`}>
    <h3 id={`library-${item.id}`} className="explore-field-label">Library</h3>
    {item.resourceId
      ? <p className="small">
        Kept in your <a href={href('library', item.resourceId)}>Library</a>.{' '}
        {!archived && <Button className="ghost" disabled={edit.isPending}
          onClick={() => edit.mutate(editOf(item, { resourceId: null }))}>Unlink</Button>}
      </p>
      : item.url
        ? <div className="form-actions">
          <Button disabled={archived || save.isPending}
            onClick={() => save.mutate({ id: item.id, expectedRevision: item.revision, resourceId }, {
              onSuccess: result => setMessage(result.duplicate
                ? 'This link was already in your Library, so that resource is now linked.'
                : 'Saved the link to your Library.'),
            })}>Keep in Library</Button>
        </div>
        : <p className="muted small">Add a link to keep it in your Library too.</p>}
    {message && <p className="muted small" role="status">{message}</p>}
    {error && <p className="field-error" role="alert">{exploreMessage(error)}</p>}
  </section>
}

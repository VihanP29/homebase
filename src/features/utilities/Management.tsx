import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { normalizeUrl } from '../../widgets/QuickLinksWidget'
import { CheckField } from '../../widgets/common'
import { captureClient } from '../capture/client'
import { validZone } from './config'
import { countdownKinds, type Countdown, type CountdownFields, type Order, type Photo, type QuickLink } from './contracts'
import { moveOrder } from './logic'
import { ReadState } from './ReferenceWidgets'
import { useUtilities, useUtilityWrite, utilityClient } from './query'

type Managed = { id: string; revision: number }
const revision = (item: Managed) => ({ id: item.id, expectedRevision: item.revision })

function WriteError({ error }: { error: CommandError }) {
  const fields: Record<string, string> = {
    title: 'Enter a title within the character limit.',
    date: 'Enter a valid date.',
    time: 'Enter a valid time.',
    timezone: 'Enter a time zone such as Europe/Lisbon.',
    repeatsYearly: 'Birthdays repeat every year and trips occur once.',
    url: 'Enter an HTTP or HTTPS address without credentials.',
    attachmentId: 'Choose a PNG, JPEG, GIF or WebP image.',
    file: 'Choose a file of up to 25 MiB.',
    caption: 'Enter a caption of up to 200 characters.',
    notes: 'Enter notes of up to 2,000 characters.',
    limit: 'This list is full.',
  }
  if (error.field && fields[error.field]) return <p className="w-field-error" role="alert">{fields[error.field]}</p>
  return <ErrorNotice error={error} />
}

function RemoveButton({ label, disabled, remove }: { label: string; disabled: boolean; remove: () => void }) {
  const [confirm, setConfirm] = useState(false)
  return confirm ? <div className="utility-actions">
    <span>Remove {label}?</span>
    <Button disabled={disabled} onClick={() => { remove(); setConfirm(false) }}>Remove</Button>
    <Button disabled={disabled} onClick={() => setConfirm(false)}>Keep</Button>
  </div> : <Button disabled={disabled} onClick={() => setConfirm(true)} aria-label={`Remove ${label}`}>Remove</Button>
}

function OrderedList<T extends Managed>({ items, label, busy, reorder, edit, remove }: {
  items: T[]; label: (item: T) => string; busy: boolean
  reorder: (order: Order) => void; edit: (item: T) => void; remove: (item: T) => void
}) {
  const ids = items.map(item => item.id)
  return <ul className="utility-list">{items.map((item, index) => {
    const title = label(item)
    const move = (offset: -1 | 1) => reorder({ ids: moveOrder(ids, index, offset), expectedIds: ids })
    return <li key={item.id}><span>{title}</span><div className="utility-actions">
      <Button disabled={busy || index === 0} aria-label={`Move ${title} up`} onClick={() => move(-1)}>↑</Button>
      <Button disabled={busy || index === items.length - 1} aria-label={`Move ${title} down`} onClick={() => move(1)}>↓</Button>
      <Button disabled={busy} onClick={() => edit(item)} aria-label={`Edit ${title}`}>Edit</Button>
      <RemoveButton disabled={busy} label={title} remove={() => remove(item)} />
    </div></li>
  })}</ul>
}

const kindLabel = { birthday: 'Birthday', event: 'Event', travel: 'Travel' }

function CountdownForm({ countdown, birthdays, close }: { countdown?: Countdown; birthdays: boolean; close: () => void }) {
  const [id, setId] = useState<string>()
  const [fields, setFields] = useState<CountdownFields>(() => countdown ? {
    title: countdown.title, kind: countdown.kind, date: countdown.date, time: countdown.time,
    timezone: countdown.timezone, repeatsYearly: countdown.repeatsYearly, notes: countdown.notes,
  } : {
    title: '', kind: birthdays ? 'birthday' : 'event', date: '', time: null,
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC', repeatsYearly: birthdays, notes: '',
  })
  const create = useUtilityWrite(utilityClient.createCountdown)
  const edit = useUtilityWrite(utilityClient.editCountdown)
  const busy = create.isPending || edit.isPending
  const error = create.error ?? edit.error
  const patch = (update: Partial<CountdownFields>) => setFields(fields => ({ ...fields, ...update }))
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!validZone(fields.timezone.trim()) || busy) return
    if (countdown) edit.mutate({ ...fields, ...revision(countdown) }, { onSuccess: close })
    else {
      const clientId = id ?? crypto.randomUUID()
      setId(clientId)
      create.mutate({ ...fields, id: clientId }, { onSuccess: close })
    }
  }
  return <form className="utility-form" onSubmit={submit}>
    <label className="w-field">Name
      <input required value={fields.title} maxLength={200} onChange={event => patch({ title: event.target.value })} />
    </label>
    {!birthdays && <label className="w-field">Kind
      <select value={fields.kind} onChange={event => {
        const kind = countdownKinds.find(kind => kind === event.target.value)
        if (kind) patch({ kind, repeatsYearly: false })
      }}>
        <option value="event">Event</option><option value="travel">Travel</option>
      </select>
    </label>}
    <label className="w-field">{birthdays ? 'Birth date' : 'Date'}
      <input required type="date" value={fields.date} onChange={event => patch({ date: event.target.value })} />
    </label>
    {!birthdays && <label className="w-field">Time (optional)
      <input type="time" value={fields.time ?? ''} onChange={event => patch({ time: event.target.value || null })} />
    </label>}
    <label className="w-field">Time zone
      <input required value={fields.timezone} maxLength={64} placeholder="Europe/Lisbon"
        aria-invalid={!validZone(fields.timezone.trim())} onChange={event => patch({ timezone: event.target.value })} />
      {!validZone(fields.timezone.trim()) && <span className="w-field-error">Use an IANA time zone, such as Europe/Lisbon.</span>}
    </label>
    {fields.kind === 'event' && <CheckField label="Repeat yearly" checked={fields.repeatsYearly} onChange={repeatsYearly => patch({ repeatsYearly })} />}
    <label className="w-field">Notes (optional)
      <textarea rows={2} value={fields.notes} maxLength={2000} onChange={event => patch({ notes: event.target.value })} />
    </label>
    <SaveControls busy={busy} close={close} disabled={!fields.title.trim() || !validZone(fields.timezone.trim())} />
    {error && <WriteError error={error} />}
  </form>
}

function SaveControls({ busy, close, disabled }: { busy: boolean; close: () => void; disabled?: boolean }) {
  return <div className="utility-actions">
    <Button type="submit" className="primary" disabled={busy || disabled}>{busy ? 'Saving…' : 'Save'}</Button>
    <Button disabled={busy} onClick={close}>Cancel</Button>
  </div>
}

export function CountdownManagement({ birthdays }: { birthdays: boolean }) {
  const query = useUtilities()
  const archive = useUtilityWrite(utilityClient.archiveCountdown)
  const remove = useUtilityWrite(utilityClient.deleteCountdown)
  const [draft, setDraft] = useState<Countdown | 'new'>()
  const entity = birthdays ? 'birthday' : 'countdown'
  if (!query.data) return <ReadState label={`${entity}s`} error={query.error} retry={() => void query.refetch()} />
  const rows = query.data.countdowns.filter(row => (row.kind === 'birthday') === birthdays)
  const busy = archive.isPending || remove.isPending || draft !== undefined
  const error = archive.error ?? remove.error
  return <fieldset className="utility-management">
    <legend>Manage {entity}s</legend>
    {rows.length === 0 ? <p className="muted">No {entity}s saved.</p> : <ul className="utility-list">{rows.map(row => <li key={row.id}>
      <div><strong>{row.title}</strong><small className="muted">{kindLabel[row.kind]} · {row.date}{row.archivedAt !== null ? ' · Archived' : ''}</small></div>
      <div className="utility-actions">
        {row.archivedAt === null && <Button disabled={busy} onClick={() => setDraft(row)}>Edit</Button>}
        <Button disabled={busy} onClick={() => archive.mutate({ ...revision(row), archived: row.archivedAt === null })}>
          {row.archivedAt === null ? 'Archive' : 'Restore'}
        </Button>
        <RemoveButton disabled={busy} label={row.title} remove={() => remove.mutate(revision(row))} />
      </div>
    </li>)}</ul>}
    {error && <WriteError error={error} />}
    {draft ? <CountdownForm key={draft === 'new' ? draft : draft.id} countdown={draft === 'new' ? undefined : draft}
      birthdays={birthdays} close={() => setDraft(undefined)} />
      : <Button disabled={busy} onClick={() => setDraft('new')}>Add {entity}</Button>}
  </fieldset>
}

function LinkForm({ link, close }: { link?: QuickLink; close: () => void }) {
  const [id, setId] = useState<string>()
  const [title, setTitle] = useState(link?.title ?? '')
  const [url, setUrl] = useState(link?.url ?? '')
  const create = useUtilityWrite(utilityClient.createLink)
  const edit = useUtilityWrite(utilityClient.editLink)
  const busy = create.isPending || edit.isPending
  const error = create.error ?? edit.error
  return <form className="utility-form" onSubmit={event => {
    event.preventDefault()
    if (busy) return
    const fields = { title: title.trim(), url: normalizeUrl(url) }
    if (link) edit.mutate({ ...fields, ...revision(link) }, { onSuccess: close })
    else {
      const clientId = id ?? crypto.randomUUID()
      setId(clientId)
      create.mutate({ ...fields, id: clientId }, { onSuccess: close })
    }
  }}>
    <label className="w-field">Name<input required maxLength={60} value={title} onChange={event => setTitle(event.target.value)} /></label>
    <label className="w-field">Address<input required maxLength={2048} value={url} placeholder="https://example.com" onChange={event => setUrl(event.target.value)} /></label>
    <SaveControls busy={busy} close={close} disabled={!title.trim() || !url.trim()} />
    {error && <WriteError error={error} />}
  </form>
}

function PhotoForm({ photo, close }: { photo?: Photo; close: () => void }) {
  const [caption, setCaption] = useState(photo?.caption ?? '')
  const [selection, setSelection] = useState<{ file: File; id: string; attachmentId: string }>()
  const create = useUtilityWrite(async (fields: { file: File; id: string; attachmentId: string; caption: string }) => {
    const attachment = await captureClient.upload(fields.file, fields.file.name, fields.attachmentId)
    return utilityClient.createPhoto({ id: fields.id, attachmentId: attachment.id, caption: fields.caption })
  })
  const edit = useUtilityWrite(utilityClient.editPhoto)
  const busy = create.isPending || edit.isPending
  const error = create.error ?? edit.error
  return <form className="utility-form" onSubmit={event => {
    event.preventDefault()
    if (busy) return
    if (photo) edit.mutate({ ...revision(photo), caption }, { onSuccess: close })
    else if (selection) create.mutate({ ...selection, caption }, { onSuccess: close })
  }}>
    {!photo && <label className="w-field">Image
      <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" disabled={busy} required
        onChange={event => {
          const file = event.target.files?.[0]
          setSelection(file ? { file, id: crypto.randomUUID(), attachmentId: crypto.randomUUID() } : undefined)
        }} />
    </label>}
    <label className="w-field">Caption (optional)
      <input maxLength={200} value={caption} onChange={event => setCaption(event.target.value)} />
    </label>
    <SaveControls busy={busy} close={close} disabled={!photo && !selection} />
    {error && <WriteError error={error} />}
  </form>
}

function OrderedManagement<T extends Managed>({ kind, items, label, remove, reorder, form }: {
  kind: 'link' | 'photo'; items: T[]; label: (item: T) => string
  remove: (request: { id: string; expectedRevision: number }) => Promise<boolean>
  reorder: (request: Order) => Promise<boolean>
  form: (item: T | undefined, close: () => void) => ReactNode
}) {
  const [draft, setDraft] = useState<T | 'new'>()
  const deleting = useUtilityWrite(remove)
  const ordering = useUtilityWrite(reorder)
  const busy = draft !== undefined || deleting.isPending || ordering.isPending
  const error = deleting.error ?? ordering.error
  return <fieldset className="utility-management">
    <legend>Manage {kind}s</legend>
    {items.length ? <OrderedList items={items} label={label} busy={busy} reorder={order => ordering.mutate(order)}
      edit={item => setDraft(item)} remove={item => deleting.mutate(revision(item))} />
      : <p className="muted">No {kind}s saved.</p>}
    {error && <WriteError error={error} />}
    {draft ? form(draft === 'new' ? undefined : draft, () => setDraft(undefined))
      : <Button disabled={busy} onClick={() => setDraft('new')}>Add {kind}</Button>}
  </fieldset>
}

export function LinkManagement() {
  const query = useUtilities()
  if (!query.data) return <ReadState label="links" error={query.error} retry={() => void query.refetch()} />
  return <OrderedManagement kind="link" items={query.data.links} label={link => link.title}
    remove={utilityClient.deleteLink} reorder={utilityClient.reorderLinks}
    form={(link, close) => <LinkForm link={link} close={close} />} />
}

export function PhotoManagement() {
  const query = useUtilities()
  if (!query.data) return <ReadState label="photos" error={query.error} retry={() => void query.refetch()} />
  return <OrderedManagement kind="photo" items={query.data.photos} label={photo => photo.caption || photo.attachment.name}
    remove={utilityClient.deletePhoto} reorder={utilityClient.reorderPhotos}
    form={(photo, close) => <PhotoForm photo={photo} close={close} />} />
}

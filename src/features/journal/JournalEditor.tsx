// Owner: Agent O (M5). The quiet writing area (journal mock, right pane): date,
// entry type, optional mood and energy, a Markdown editor with toolbar and
// preview, title, tags, attachments, explicit links, templates, an optional
// activity summary of the day, privacy and rediscovery toggles, archive,
// restore and confirmed permanent delete.
import { useRef, useState, type FormEvent } from 'react'
import { navigate } from '../../app/routes'
import { Button } from '../../components/ui'
import { systemZone } from '../../lib/time'
import { AttachmentPreview, FilePickerButton, uploadMessage, useFileAttach } from '../capture/Attachments'
import { entryTypes, journalLimits, type Entry, type Scale, type Template } from './contracts'
import { LinkPicker } from './LinkPicker'
import {
  applyMarkdown, blankDraft, dayParam, draftOf, draftProblem, editOf, energyLabels, entryTypeLabels, insertBlock,
  journalMessage, linkHref, moodLabels, newEntryOf, promptFor, sameDraft, targetLabels,
  type Draft, type MarkdownAction,
} from './logic'
import { MarkdownPreview } from './Markdown'
import { useArchiveEntry, useCreateEntry, useDayActivity, useDeleteEntry, useEditEntry } from './query'

const scales: Scale[] = [1, 2, 3, 4, 5]
const toolbar: { action: MarkdownAction; label: string; glyph: string }[] = [
  { action: 'bold', label: 'Bold', glyph: 'B' },
  { action: 'italic', label: 'Italic', glyph: 'I' },
  { action: 'heading', label: 'Heading', glyph: 'H' },
  { action: 'bullet', label: 'Bulleted list', glyph: '•' },
  { action: 'numbered', label: 'Numbered list', glyph: '1.' },
  { action: 'quote', label: 'Quote', glyph: '❝' },
  { action: 'link', label: 'Link', glyph: '↗' },
  { action: 'code', label: 'Code', glyph: '‹›' },
]

export function JournalEditor({ entry, date, templates, start, onClose }: {
  /** Null for a new, unsaved entry on `date`. */
  entry: Entry | null; date: string; templates: Template[]
  /** A template a new entry starts from. */
  start?: Template | null
  onClose: () => void
}) {
  const initial = entry ? draftOf(entry) : blankDraft(date, start?.entryType, start?.body)
  const [draft, setDraft] = useState<Draft>(initial)
  const [saved, setSaved] = useState<Draft>(initial)
  // The revision this editor started from. A newer revision from elsewhere is
  // adopted only while nothing is unsaved, so a save never skips the check.
  const [base, setBase] = useState<Entry | null>(entry)
  const unsaved = !sameDraft(draft, saved)
  if (entry && base && entry.revision !== base.revision && !unsaved) {
    const fresh = draftOf(entry)
    setBase(entry); setDraft(fresh); setSaved(fresh)
  }
  const changedElsewhere = entry !== null && base !== null && entry.revision !== base.revision
  const adopt = (next: Entry) => { const fresh = draftOf(next); setBase(next); setDraft(fresh); setSaved(fresh) }
  const [preview, setPreview] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [linking, setLinking] = useState(false)
  const [notice, setNotice] = useState<string>()
  const body = useRef<HTMLTextAreaElement>(null)
  // One client id per new entry, so a retried save never creates two.
  const newId = useRef(crypto.randomUUID())
  const create = useCreateEntry()
  const edit = useEditEntry()
  const archive = useArchiveEntry()
  const remove = useDeleteEntry()
  const activity = useDayActivity()
  const attach = useFileAttach(attachment => setDraft(current => ({
    ...current,
    attachments: current.attachments.some(item => item.id === attachment.id) ? current.attachments : [...current.attachments, attachment],
  })))

  const archived = base?.archivedAt != null
  const dirty = unsaved
  const problem = draftProblem(draft)
  const busy = create.isPending || edit.isPending || archive.isPending || remove.isPending
  const error = create.error ?? edit.error ?? archive.error ?? remove.error ?? activity.error
  const update = (patch: Partial<Draft>) => setDraft(current => ({ ...current, ...patch }))

  const save = (event?: FormEvent) => {
    event?.preventDefault()
    if (busy || problem || archived) return
    setNotice(undefined)
    if (!base) {
      create.mutate(newEntryOf(newId.current, draft), {
        onSuccess: result => { setSaved(draft); navigate('journal', result.entry.id) },
      })
    } else {
      edit.mutate(editOf(base, draft), { onSuccess: adopt })
    }
  }

  const cursor = () => body.current?.selectionStart ?? draft.body.length
  const apply = (action: MarkdownAction) => {
    const area = body.current
    const result = applyMarkdown(draft.body, { start: area?.selectionStart ?? draft.body.length, end: area?.selectionEnd ?? draft.body.length }, action)
    update({ body: result.text })
    requestAnimationFrame(() => {
      area?.focus()
      area?.setSelectionRange(result.selection.start, result.selection.end)
    })
  }
  const insert = (block: string) => update({ body: insertBlock(draft.body, cursor(), block).text })

  const applyTemplate = (id: string) => {
    const template = templates.find(item => item.id === id)
    if (!template) return
    if (draft.body.trim() === '') update({ body: template.body, entryType: base ? draft.entryType : template.entryType })
    else insert(template.body)
  }

  const insertActivity = () => {
    setNotice(undefined)
    activity.mutate({ date: draft.localDate, timeZone: systemZone() }, {
      onSuccess: summary => {
        if (summary.lines.length === 0) setNotice('No recorded activity on this day. Activity is recorded only while “Record activity” is on in Settings.')
        else insert(summary.markdown)
      },
    })
  }

  return <form className="journal-editor" aria-label={base ? 'Edit entry' : 'New entry'} onSubmit={save}>
    <header className="journal-editor-head">
      <label className="journal-date">
        <span className="journal-hidden-label">Entry date</span>
        <input type="date" value={draft.localDate} required disabled={archived}
          onChange={event => event.target.value && update({ localDate: event.target.value })} />
      </label>
      <select aria-label="Entry type" value={draft.entryType} disabled={archived}
        onChange={event => update({ entryType: event.target.value as Draft['entryType'] })}>
        {entryTypes.map(type => <option key={type} value={type}>{entryTypeLabels[type]}</option>)}
      </select>
      <label className="journal-scale">Mood
        <select value={draft.mood ?? ''} disabled={archived}
          onChange={event => update({ mood: event.target.value === '' ? null : Number(event.target.value) as Scale })}>
          <option value="">Not set</option>
          {scales.map(level => <option key={level} value={level}>{moodLabels[level]}</option>)}
        </select>
      </label>
      <label className="journal-scale">Energy
        <select value={draft.energy ?? ''} disabled={archived}
          onChange={event => update({ energy: event.target.value === '' ? null : Number(event.target.value) as Scale })}>
          <option value="">Not set</option>
          {scales.map(level => <option key={level} value={level}>{energyLabels[level]}</option>)}
        </select>
      </label>
      <Button className="journal-close" aria-label="Close entry" onClick={onClose}>×</Button>
    </header>

    {archived && <p className="notice" role="status">This entry is archived and read-only. Restore it to edit.</p>}
    {changedElsewhere && <div className="notice" role="alert">
      <p>This entry changed in another window. Saving now would be refused.</p>
      <Button onClick={() => { if (entry) adopt(entry) }}>Load the latest version (discards your changes)</Button>
    </div>}

    <fieldset className="journal-fields" disabled={archived}>
      <legend className="journal-hidden-label">Entry</legend>
      <div className="journal-toolbar" role="toolbar" aria-label="Formatting">
        {toolbar.map(tool => <button key={tool.action} type="button" className="journal-tool" aria-label={tool.label}
          title={tool.label} disabled={preview} onClick={() => apply(tool.action)}>{tool.glyph}</button>)}
        <span className="journal-toolbar-gap" />
        {templates.length > 0 && <select aria-label="Insert template" value="" onChange={event => applyTemplate(event.target.value)}>
          <option value="">Template…</option>
          {templates.map(template => <option key={template.id} value={template.id}>{template.name}</option>)}
        </select>}
        <Button disabled={activity.isPending || preview} onClick={insertActivity}
          title="Adds a plain list of this day’s recorded activity. Nothing is added until you choose this.">
          {activity.isPending ? 'Reading activity…' : 'Insert day’s activity'}</Button>
        <Button aria-pressed={preview} onClick={() => setPreview(value => !value)}>{preview ? 'Write' : 'Preview'}</Button>
      </div>

      <input className="journal-title-input" aria-label="Title" placeholder="Title (optional)" value={draft.title}
        maxLength={journalLimits.titleChars + 20} onChange={event => update({ title: event.target.value })} />
      {preview
        ? <MarkdownPreview source={draft.body} />
        : <textarea ref={body} className="journal-body" aria-label="Entry text (Markdown)" value={draft.body}
          placeholder={promptFor(draft.localDate)} rows={14}
          onChange={event => update({ body: event.target.value })}
          onKeyDown={event => { if ((event.metaKey || event.ctrlKey) && event.key === 's') { event.preventDefault(); save() } }} />}

      <label className="journal-field">Tags <span className="muted small">Comma separated</span>
        <input value={draft.tags} placeholder="gratitude, work" onChange={event => update({ tags: event.target.value })} />
      </label>

      <section className="journal-section" aria-labelledby="journal-attachments">
        <h3 id="journal-attachments" className="journal-field-label">Images and files</h3>
        {draft.attachments.length > 0 && <ul className="journal-attachments">
          {draft.attachments.map(attachment => <li key={attachment.id}>
            <AttachmentPreview attachment={attachment} />
            {!archived && <Button aria-label={`Remove ${attachment.name}`}
              onClick={() => update({ attachments: draft.attachments.filter(item => item.id !== attachment.id) })}>Remove</Button>}
          </li>)}
        </ul>}
        {!archived && <div className="form-actions">
          <FilePickerButton disabled={attach.pending || draft.attachments.length >= journalLimits.attachments}
            onFile={attach.attach}>{attach.pending ? 'Attaching…' : 'Attach image or file'}</FilePickerButton>
          {attach.error && <><span role="alert" className="small">{uploadMessage(attach.error)}</span>
            <Button onClick={attach.retry}>Retry</Button></>}
        </div>}
      </section>

      <section className="journal-section" aria-labelledby="journal-links">
        <h3 id="journal-links" className="journal-field-label">Related</h3>
        {draft.links.length === 0 && !linking && <p className="muted small">Link tasks, projects, milestones, topics, resources, events or goals.</p>}
        {draft.links.length > 0 && <ul className="journal-links">
          {draft.links.map(link => <li key={`${link.targetType}:${link.targetId}`} className="journal-link">
            <span className="chip">{targetLabels[link.targetType]}</span>
            <a href={linkHref(link.targetType, link.targetId, link.context)}>{link.title}</a>
            {link.archived && <span className="muted small">Archived</span>}
            {!archived && <button type="button" className="chip-remove" aria-label={`Remove link to ${link.title}`}
              onClick={() => update({ links: draft.links.filter(item => item !== link) })}>×</button>}
          </li>)}
        </ul>}
        {!archived && (linking
          ? <LinkPicker existing={draft.links} onClose={() => setLinking(false)}
            onPick={target => update({ links: [...draft.links, { ...target, archived: false }] })} />
          : <Button disabled={draft.links.length >= journalLimits.links} onClick={() => setLinking(true)}>+ Link</Button>)}
      </section>

      <section className="journal-section journal-privacy" aria-labelledby="journal-privacy">
        <h3 id="journal-privacy" className="journal-field-label">Privacy</h3>
        <label className="journal-check">
          <input type="checkbox" checked={draft.privacy === 'private'}
            onChange={event => update({ privacy: event.target.checked ? 'private' : 'standard' })} />
          Private
          <span className="muted small">{draft.privacy === 'private'
            ? 'Global search finds it by date only.'
            : 'Global search shows its title, never its text.'}</span>
        </label>
        <label className="journal-check">
          <input type="checkbox" checked={draft.allowRediscovery}
            onChange={event => update({ allowRediscovery: event.target.checked })} />
          Allow rediscovery
          <span className="muted small">Off by default. When on, Homebase may resurface this entry later.</span>
        </label>
      </section>
    </fieldset>

    {(problem || error || notice) && <p className="notice" role="alert">{problem ?? (error ? journalMessage(error) : notice)}</p>}

    <footer className="form-actions journal-editor-foot">
      {!archived && <Button type="submit" className="primary" disabled={busy || !!problem || (!dirty && base !== null)}>
        {create.isPending || edit.isPending ? 'Saving…' : base ? 'Save' : 'Save entry'}</Button>}
      {!archived && <span className="muted small" role="status">{dirty ? 'Unsaved changes' : base ? 'Saved' : ''}</span>}
      <span className="journal-toolbar-gap" />
      {base && <Button disabled={busy}
        onClick={() => archive.mutate({ id: base.id, expectedRevision: base.revision, archived: !archived }, { onSuccess: adopt })}>
        {archived ? 'Restore' : 'Archive'}</Button>}
      {base && !confirmDelete && <Button className="journal-danger" disabled={busy} onClick={() => setConfirmDelete(true)}>Delete…</Button>}
      {base && confirmDelete && <span className="journal-confirm" role="group" aria-label="Confirm permanent delete">
        <span className="small">Delete this entry, its links and attachment references permanently?</span>
        <Button className="journal-danger" disabled={busy} onClick={() => remove.mutate(
          { id: base.id, expectedRevision: base.revision, confirmed: true },
          { onSuccess: () => navigate('journal', dayParam(base.localDate)) },
        )}>Delete permanently</Button>
        <Button onClick={() => setConfirmDelete(false)}>Cancel</Button>
      </span>}
    </footer>
  </form>
}

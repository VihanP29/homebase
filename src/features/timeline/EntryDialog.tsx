// Owner: Agent P (M5). Manual timeline entry: create or edit. Private by
// default; a private entry shows only "Private entry" outside the Timeline.
import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { Dialog } from '../home/Dialog'
import { timelineLimits, type Entry, type Ref } from './contracts'
import { draftOf, draftProblem, emptyDraft, entryEditOf, newEntryOf, timelineMessage, type EntryDraft } from './logic'
import { useCreateEntry, useEditEntry } from './query'
import '../home/home.css'

const formFields = ['title', 'localDate', 'localTime', 'note', 'areaId']

export function EntryDialog({ entry, defaultDate, areas, onClose, onSaved }: {
  /** Edits this entry; absent creates a new one. */
  entry?: Entry
  defaultDate: string
  areas: Ref[]
  onClose: () => void
  onSaved: (message: string) => void
}) {
  const [draft, setDraft] = useState<EntryDraft>(() => entry ? draftOf(entry) : emptyDraft(defaultDate))
  // One client id per dialog, so a retried create returns the same entry.
  const [id] = useState(() => crypto.randomUUID())
  const [touched, setTouched] = useState(false)
  const create = useCreateEntry()
  const edit = useEditEntry()
  const mutation = entry ? edit : create
  const problem = draftProblem(draft)
  const error = mutation.error
  const message = timelineMessage(error)
  const fieldError = (field: string) => (touched && problem === field ? timelineMessage({ code: 'validation', field, retryable: false }) : null)
    ?? (error?.field === field ? message : null)

  const update = (patch: Partial<EntryDraft>) => { mutation.reset(); setDraft(current => ({ ...current, ...patch })) }

  function submit(event: FormEvent) {
    event.preventDefault()
    setTouched(true)
    if (problem || mutation.isPending) return
    if (entry) edit.mutate(entryEditOf(entry, draft), { onSuccess: () => onSaved('Entry saved.') })
    else create.mutate(newEntryOf(id, draft), { onSuccess: () => onSaved('Entry added to your timeline.') })
  }

  const areaMissing = draft.areaId !== '' && !areas.some(area => area.id === draft.areaId)
  return <Dialog title={entry ? 'Edit entry' : 'Add to timeline'} onClose={onClose} actions={<>
    <Button onClick={onClose}>Cancel</Button>
    <Button className="primary" type="submit" form="timeline-entry-form" disabled={mutation.isPending}>
      {mutation.isPending ? 'Saving…' : entry ? 'Save' : 'Add entry'}</Button>
  </>}>
    <form id="timeline-entry-form" className="inspector-form timeline-entry-form" onSubmit={submit} noValidate>
      <label>What happened
        <input autoFocus value={draft.title} maxLength={timelineLimits.titleChars} aria-invalid={fieldError('title') !== null}
          placeholder="Volunteered at the library" onChange={event => update({ title: event.target.value })} />
        {fieldError('title') && <span className="danger-text small" role="alert">{fieldError('title')}</span>}
      </label>
      <div className="timeline-entry-row">
        <label>Date
          <input type="date" value={draft.localDate} aria-invalid={fieldError('localDate') !== null}
            onChange={event => update({ localDate: event.target.value })} />
        </label>
        <label>Time <span className="muted small">(optional)</span>
          <input type="time" value={draft.localTime} aria-invalid={fieldError('localTime') !== null}
            onChange={event => update({ localTime: event.target.value })} />
        </label>
      </div>
      {(fieldError('localDate') || fieldError('localTime')) && <p className="danger-text small" role="alert">
        {fieldError('localDate') ?? fieldError('localTime')}</p>}
      <label>Note <span className="muted small">(optional)</span>
        <textarea rows={3} value={draft.note} aria-invalid={fieldError('note') !== null}
          onChange={event => update({ note: event.target.value })} />
        {fieldError('note') && <span className="danger-text small" role="alert">{fieldError('note')}</span>}
      </label>
      <label>Area
        <select value={draft.areaId} onChange={event => update({ areaId: event.target.value })}>
          <option value="">No area</option>
          {areaMissing && <option value={draft.areaId}>Unavailable area</option>}
          {areas.map(area => <option key={area.id} value={area.id}>{area.name}</option>)}
        </select>
        {fieldError('areaId') && <span className="danger-text small" role="alert">{fieldError('areaId')}</span>}
      </label>
      <fieldset className="timeline-privacy">
        <legend>Privacy</legend>
        <label className="w-check"><input type="radio" name="privacy" checked={draft.privacy === 'private'}
          onChange={() => update({ privacy: 'private' })} />Private — widgets and exports show only “Private entry”</label>
        <label className="w-check"><input type="radio" name="privacy" checked={draft.privacy === 'standard'}
          onChange={() => update({ privacy: 'standard' })} />Standard — the title and note can appear in widgets and exports</label>
      </fieldset>
    </form>
    {error && !formFields.includes(error.field ?? '') && (message ? <p className="notice" role="alert">{message}</p> : <ErrorNotice error={error} />)}
  </Dialog>
}

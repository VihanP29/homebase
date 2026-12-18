// Owner: Agent N (M4). Library enrichment inside Agent J's resource inspector:
// progress (estimated minutes, resume position, Continue), a local title
// suggestion, possible duplicates, collections, learning topics, note
// references and annotations. Archived resources are shown read-only.
import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import type { Resource } from '../resources/contracts'
import { useEditResource, useRecordOpened } from '../resources/query'
import { libraryLimits, type Annotation, type Enrichment, type Overview, type ResourceDetails } from './contracts'
import {
  collectionHref, collectionIdsFor, collectionTitle, detailsFor, formatMinutes, formatWhen, hintLabels, libraryMessage,
  noteIdsFor, noteTitle, parseMinutes, parsePosition, resourceHref, topicIdsFor, topicStateLabels, topicTitle,
} from './logic'
import { openFailure, openResource } from './open'
import {
  useAddToCollection, useCreateAnnotation, useDeleteAnnotation, useDismissHint, useEditAnnotation, useEnrichment,
  useLibraryOverview, useLinkNote, useLinkTopic, useRemoveFromCollection, useSetDetails, useUnlinkNote, useUnlinkTopic,
} from './query'
import './library.css'

export function ResourceEnrichment({ resource }: { resource: Resource }) {
  const overview = useLibraryOverview()
  const enrichment = useEnrichment(resource.id)
  const readOnly = resource.archivedAt !== null
  if (!overview.data || !enrichment.data) {
    const error = overview.error ?? enrichment.error
    return <section className="library-enrichment" aria-label="Library details">
      {error
        ? <ErrorNotice error={error}><Button onClick={() => { void overview.refetch(); void enrichment.refetch() }}>Retry</Button></ErrorNotice>
        : <p className="muted small" role="status">Loading progress, collections and annotations…</p>}
    </section>
  }
  const details = detailsFor(overview.data, resource.id)
  return <section className="library-enrichment" aria-label="Library details">
    {details && <Progress key={`${details.revision}`} resource={resource} details={details} readOnly={readOnly} />}
    {!readOnly && enrichment.data.suggestedTitle && <TitleSuggestion resource={resource} title={enrichment.data.suggestedTitle} />}
    <DuplicateHints resource={resource} enrichment={enrichment.data} />
    <CollectionLinks resource={resource} overview={overview.data} readOnly={readOnly} />
    <TopicLinks resource={resource} overview={overview.data} readOnly={readOnly} />
    <NoteLinks resource={resource} overview={overview.data} readOnly={readOnly} />
    <Annotations resource={resource} annotations={enrichment.data.annotations} readOnly={readOnly} />
  </section>
}

// ---- Progress ----

function Progress({ resource, details, readOnly }: { resource: Resource; details: ResourceDetails; readOnly: boolean }) {
  const save = useSetDetails()
  const opened = useRecordOpened()
  const initialMinutes = details.estimatedMinutes === null ? '' : String(details.estimatedMinutes)
  const [minutes, setMinutes] = useState(initialMinutes)
  const [position, setPosition] = useState(details.resumePosition ?? '')
  const [openError, setOpenError] = useState<string>()
  const parsedMinutes = parseMinutes(minutes)
  const parsedPosition = parsePosition(position)
  const invalid = parsedMinutes === undefined || parsedPosition === undefined
  const dirty = minutes !== initialMinutes || position !== (details.resumePosition ?? '')
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (invalid || !dirty || save.isPending) return
    save.mutate({
      resourceId: resource.id, expectedRevision: details.revision,
      estimatedMinutes: parsedMinutes, resumePosition: parsedPosition,
    })
  }
  const resume = async () => {
    setOpenError(undefined)
    try {
      await openResource(resource)
      opened.mutate(resource.id)
    } catch {
      setOpenError(openFailure(resource.kind))
    }
  }

  return <form className="library-block" aria-labelledby={`progress-${resource.id}`} onSubmit={submit}>
    <h3 id={`progress-${resource.id}`} className="resource-field-label">Progress</h3>
    {details.resumePosition && <div className="library-continue-row">
      <span>Stopped at <strong>{details.resumePosition}</strong>
        {details.resumeUpdatedAt !== null && <span className="muted small"> · {formatWhen(details.resumeUpdatedAt)}</span>}</span>
      <Button className="primary" onClick={() => void resume()}>Continue</Button>
    </div>}
    {openError && <p className="field-error" role="alert">{openError}</p>}
    <div className="library-two-fields">
      <label className="resource-field">
        <span className="resource-field-label">Estimated time</span>
        <input value={minutes} disabled={readOnly} inputMode="numeric" placeholder="45 or 1:30"
          aria-invalid={parsedMinutes === undefined} aria-describedby={`minutes-${resource.id}`}
          onChange={event => setMinutes(event.target.value)} />
        <span id={`minutes-${resource.id}`} className="muted small">
          {parsedMinutes === undefined ? 'Use minutes like 45, or hours like 1:30.'
            : parsedMinutes === null ? 'Optional.' : formatMinutes(parsedMinutes)}</span>
      </label>
      <label className="resource-field">
        <span className="resource-field-label">Where you stopped</span>
        <input value={position} disabled={readOnly} maxLength={libraryLimits.positionChars} placeholder="12:30 or page 42"
          aria-invalid={parsedPosition === undefined} onChange={event => setPosition(event.target.value)} />
      </label>
    </div>
    {!readOnly && dirty && <div className="form-actions">
      <Button type="submit" className="primary" disabled={invalid || save.isPending}>{save.isPending ? 'Saving…' : 'Save progress'}</Button>
      <Button onClick={() => { setMinutes(initialMinutes); setPosition(details.resumePosition ?? '') }}>Discard</Button>
    </div>}
    {save.error && <p className="field-error" role="alert">{libraryMessage(save.error)}</p>}
  </form>
}

// ---- Title suggestion (local metadata) ----

function TitleSuggestion({ resource, title }: { resource: Resource; title: string }) {
  const edit = useEditResource()
  const apply = () => edit.mutate({
    id: resource.id, expectedRevision: resource.revision, title, notes: resource.notes,
    contentType: resource.contentType, tags: resource.tags.map(tag => tag.name),
  })
  return <div className="library-block library-suggestion" role="group" aria-label="Suggested title">
    <p className="small">Suggested title from the address: <strong>{title}</strong></p>
    <p className="muted small">Made on this device from the link itself; Homebase doesn’t download pages.</p>
    <div className="form-actions"><Button disabled={edit.isPending} onClick={apply}>Use this title</Button></div>
    {edit.error && <p className="field-error" role="alert">{libraryMessage(edit.error)}</p>}
  </div>
}

// ---- Duplicate hints ----

function DuplicateHints({ resource, enrichment }: { resource: Resource; enrichment: Enrichment }) {
  const dismiss = useDismissHint()
  if (enrichment.duplicateHints.length === 0) return null
  return <section className="library-block library-hints" aria-labelledby={`hints-${resource.id}`}>
    <h3 id={`hints-${resource.id}`} className="resource-field-label">Possible duplicates</h3>
    <ul className="library-plain-list">
      {enrichment.duplicateHints.map(hint => <li key={hint.resourceId}>
        <a href={resourceHref(hint.resourceId)}>{hint.title}</a>
        <span className="muted small"> · {hintLabels[hint.reason]}{hint.archived ? ' · archived' : ''}</span>
        <Button disabled={dismiss.isPending}
          onClick={() => dismiss.mutate({ resourceId: resource.id, otherResourceId: hint.resourceId })}>Not a duplicate</Button>
      </li>)}
    </ul>
    {dismiss.error && <p className="field-error" role="alert">{libraryMessage(dismiss.error)}</p>}
  </section>
}

// ---- Links: collections, topics, notes ----

type Option = { id: string; label: string }

function LinkSection({ id, title, empty, linked, options, readOnly, pending, error, chooseLabel, onAdd, onRemove, hrefFor, unavailable }: {
  id: string; title: string; empty: string; linked: Option[]; options: Option[]; readOnly: boolean; pending: boolean
  error: Parameters<typeof libraryMessage>[0] | null; chooseLabel: string; unavailable: string
  onAdd: (id: string, done: () => void) => void; onRemove: (id: string) => void; hrefFor: (id: string) => string
}) {
  const [choice, setChoice] = useState('')
  return <section className="library-block" aria-labelledby={id}>
    <h3 id={id} className="resource-field-label">{title}</h3>
    {linked.length === 0 ? <p className="muted small">{empty}</p>
      : <ul className="resource-project-chips">
        {linked.map(item => <li key={item.id} className="chip resource-project-chip">
          <a href={hrefFor(item.id)}>{item.label}</a>
          {!readOnly && <button type="button" className="resource-chip-remove" aria-label={`Remove ${item.label}`}
            disabled={pending} onClick={() => onRemove(item.id)}>×</button>}
        </li>)}
      </ul>}
    {!readOnly && (options.length === 0
      ? <p className="muted small">{unavailable}</p>
      : <form className="resource-add-row" aria-label={chooseLabel} onSubmit={event => {
        event.preventDefault()
        if (choice) onAdd(choice, () => setChoice(''))
      }}>
        <label className="resource-hidden-label" htmlFor={`${id}-choice`}>{chooseLabel}</label>
        <select id={`${id}-choice`} value={choice} onChange={event => setChoice(event.target.value)}>
          <option value="">{chooseLabel}…</option>
          {options.map(option => <option key={option.id} value={option.id}>{option.label}</option>)}
        </select>
        <Button type="submit" disabled={!choice || pending}>Add</Button>
      </form>)}
    {error && <p className="field-error" role="alert">{libraryMessage(error)}</p>}
  </section>
}

function CollectionLinks({ resource, overview, readOnly }: { resource: Resource; overview: Overview; readOnly: boolean }) {
  const add = useAddToCollection()
  const remove = useRemoveFromCollection()
  const linked = collectionIdsFor(overview, resource.id)
  const options = overview.collections
    .filter(collection => collection.archivedAt === null && !linked.includes(collection.id))
    .map(collection => ({ id: collection.id, label: collection.title }))
  return <LinkSection id={`collections-${resource.id}`} title="Collections" empty="Not in a collection."
    linked={linked.map(id => ({ id, label: collectionTitle(overview, id) }))} options={options} readOnly={readOnly}
    pending={add.isPending || remove.isPending} error={add.error ?? remove.error} chooseLabel="Add to a collection"
    unavailable={overview.collections.length === 0 ? 'Create a collection on the Library page to group resources.' : 'In every collection.'}
    hrefFor={collectionHref}
    onAdd={(collectionId, done) => add.mutate({ collectionId, resourceId: resource.id }, { onSuccess: done })}
    onRemove={collectionId => remove.mutate({ collectionId, resourceId: resource.id })} />
}

function TopicLinks({ resource, overview, readOnly }: { resource: Resource; overview: Overview; readOnly: boolean }) {
  const link = useLinkTopic()
  const unlink = useUnlinkTopic()
  const linked = topicIdsFor(overview, resource.id)
  const options = overview.topics.filter(topic => !topic.archived && !linked.includes(topic.id))
    .map(topic => ({ id: topic.id, label: `${topic.title} (${topicStateLabels[topic.state] ?? topic.state})` }))
  return <LinkSection id={`topics-${resource.id}`} title="Learning topics" empty="Not linked to a topic."
    linked={linked.map(id => ({ id, label: topicTitle(overview, id) }))} options={options} readOnly={readOnly}
    pending={link.isPending || unlink.isPending} error={link.error ?? unlink.error} chooseLabel="Link a topic"
    unavailable={overview.topics.length === 0 ? 'Add a topic in Learning to link this resource to it.' : 'Linked to every topic.'}
    hrefFor={id => `#learning/${id}`}
    onAdd={(topicId, done) => link.mutate({ topicId, resourceId: resource.id }, { onSuccess: done })}
    onRemove={topicId => unlink.mutate({ topicId, resourceId: resource.id })} />
}

function NoteLinks({ resource, overview, readOnly }: { resource: Resource; overview: Overview; readOnly: boolean }) {
  const link = useLinkNote()
  const unlink = useUnlinkNote()
  const linked = noteIdsFor(overview, resource.id)
  const options = overview.notes.filter(note => !note.archived && !linked.includes(note.id))
    .map(note => ({ id: note.id, label: note.title }))
  return <LinkSection id={`notes-${resource.id}`} title="Referenced in notes" empty="No notes refer to this resource."
    linked={linked.map(id => ({ id, label: noteTitle(overview, id) }))} options={options} readOnly={readOnly}
    pending={link.isPending || unlink.isPending} error={link.error ?? unlink.error} chooseLabel="Reference from a note"
    unavailable={overview.notes.length === 0 ? 'Write a note to reference this resource from it.' : 'Referenced from every note.'}
    hrefFor={id => `#notes/${id}`}
    onAdd={(noteId, done) => link.mutate({ noteId, resourceId: resource.id }, { onSuccess: done })}
    onRemove={noteId => unlink.mutate({ noteId, resourceId: resource.id })} />
}

// ---- Annotations ----

function Annotations({ resource, annotations, readOnly }: { resource: Resource; annotations: Annotation[]; readOnly: boolean }) {
  const create = useCreateAnnotation()
  const [body, setBody] = useState('')
  const [label, setLabel] = useState('')
  const [id, setId] = useState(() => crypto.randomUUID())
  const position = parsePosition(label)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!body.trim() || position === undefined || create.isPending) return
    create.mutate({ id, resourceId: resource.id, body: body.trim(), positionLabel: position }, {
      onSuccess: () => { setBody(''); setLabel(''); setId(crypto.randomUUID()) },
    })
  }
  return <section className="library-block" aria-labelledby={`annotations-${resource.id}`}>
    <h3 id={`annotations-${resource.id}`} className="resource-field-label">Annotations</h3>
    {annotations.length === 0 ? <p className="muted small">No annotations yet.</p>
      : <ul className="library-annotations">
        {annotations.map(annotation => <AnnotationItem key={`${annotation.id}-${annotation.revision}`} annotation={annotation} readOnly={readOnly} />)}
      </ul>}
    {!readOnly && <form className="library-inline-form" aria-label="Add an annotation" onSubmit={submit}>
      <label className="resource-field">
        <span className="resource-field-label">At (optional)</span>
        <input value={label} maxLength={libraryLimits.positionChars} placeholder="14:05 or page 3"
          aria-invalid={position === undefined} onChange={event => { setLabel(event.target.value); setId(crypto.randomUUID()) }} />
      </label>
      <label className="resource-field">
        <span className="resource-field-label">Annotation</span>
        <textarea rows={3} value={body} maxLength={libraryLimits.annotationChars} placeholder="A key point, quote or question"
          onChange={event => { setBody(event.target.value); setId(crypto.randomUUID()) }} />
      </label>
      <div className="form-actions">
        <Button type="submit" disabled={!body.trim() || position === undefined || create.isPending}>
          {create.isPending ? 'Adding…' : 'Add annotation'}</Button>
      </div>
      {create.error && <p className="field-error" role="alert">{libraryMessage(create.error)}</p>}
    </form>}
  </section>
}

function AnnotationItem({ annotation, readOnly }: { annotation: Annotation; readOnly: boolean }) {
  const edit = useEditAnnotation()
  const remove = useDeleteAnnotation()
  const [editing, setEditing] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [body, setBody] = useState(annotation.body)
  const [label, setLabel] = useState(annotation.positionLabel ?? '')
  const position = parsePosition(label)
  const failure = edit.error ?? remove.error
  if (editing) return <li className="library-annotation">
    <form className="library-inline-form" aria-label="Edit annotation" onSubmit={event => {
      event.preventDefault()
      if (!body.trim() || position === undefined) return
      edit.mutate({ id: annotation.id, expectedRevision: annotation.revision, body, positionLabel: position },
        { onSuccess: () => setEditing(false) })
    }}>
      <label className="resource-field"><span className="resource-field-label">At</span>
        <input value={label} maxLength={libraryLimits.positionChars} aria-invalid={position === undefined}
          onChange={event => setLabel(event.target.value)} /></label>
      <label className="resource-field"><span className="resource-field-label">Annotation</span>
        <textarea rows={3} value={body} maxLength={libraryLimits.annotationChars} autoFocus
          onChange={event => setBody(event.target.value)} /></label>
      <div className="form-actions">
        <Button type="submit" className="primary" disabled={!body.trim() || position === undefined || edit.isPending}>Save</Button>
        <Button onClick={() => { setEditing(false); setBody(annotation.body); setLabel(annotation.positionLabel ?? '') }}>Cancel</Button>
      </div>
      {failure && <p className="field-error" role="alert">{libraryMessage(failure)}</p>}
    </form>
  </li>
  return <li className="library-annotation">
    {annotation.positionLabel && <span className="chip">{annotation.positionLabel}</span>}
    <p className="library-annotation-body">{annotation.body}</p>
    {!readOnly && <div className="form-actions">
      <Button onClick={() => setEditing(true)}>Edit</Button>
      {confirming
        ? <>
          <Button className="library-danger" disabled={remove.isPending}
            onClick={() => remove.mutate({ id: annotation.id, expectedRevision: annotation.revision })}>Delete annotation</Button>
          <Button onClick={() => setConfirming(false)}>Keep</Button>
        </>
        : <Button onClick={() => setConfirming(true)}>Delete…</Button>}
    </div>}
    {failure && <p className="field-error" role="alert">{libraryMessage(failure)}</p>}
  </li>
}

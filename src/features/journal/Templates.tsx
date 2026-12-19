// Owner: Agent O (M5). Custom templates (journal mock, Templates tab): create,
// edit with a revision check, delete with confirmation, and write from one.
import { useRef, useState, type FormEvent } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { entryTypes, journalLimits, type EntryType, type Template } from './contracts'
import { entryTypeLabels, journalMessage } from './logic'
import { useCreateTemplate, useDeleteTemplate, useEditTemplate, useJournalTemplates } from './query'

/** Starter ideas the user can add with one click (nothing is created until then). */
export const starterTemplates: { name: string; entryType: EntryType; body: string }[] = [
  { name: 'Evening reflection', entryType: 'reflection', body: '## What went well?\n\n## What was hard?\n\n## What did I learn?\n' },
  { name: 'Morning pages', entryType: 'daily', body: '## On my mind\n\n## Today I want to\n' },
  { name: 'Project retrospective', entryType: 'project', body: '## What shipped\n\n## What I would change\n\n## Next steps\n' },
]

export function TemplatesPanel({ onWrite }: { onWrite: (template: Template) => void }) {
  const query = useJournalTemplates()
  const [selected, setSelected] = useState<string | 'new' | null>(null)
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status">Loading templates…</p>
  const templates = query.data
  const current = templates.find(template => template.id === selected)
  return <div className="journal-templates">
    <div className="journal-template-list">
      <div className="form-actions">
        <Button className="primary" onClick={() => setSelected('new')}>+ Template</Button>
      </div>
      {templates.length === 0
        ? <Card className="empty-state">
          <p className="muted">No templates yet. A template gives an entry a starting structure; it is private and never searched.</p>
          <StarterTemplates />
        </Card>
        : <ul aria-label="Templates">{templates.map(template => <li key={template.id}>
          <button type="button" className="journal-list-item" aria-current={template.id === selected ? 'true' : undefined}
            onClick={() => setSelected(template.id)}>
            <strong>{template.name}</strong>
            <span className="muted small">{entryTypeLabels[template.entryType]}</span>
          </button>
        </li>)}</ul>}
    </div>
    {selected === 'new' && <TemplateForm key="new" template={null} onDone={id => setSelected(id)} onWrite={onWrite} />}
    {current && <TemplateForm key={current.id} template={current} onDone={id => setSelected(id)} onWrite={onWrite} />}
    {selected === null && templates.length > 0 && <p className="muted journal-pane-empty">Choose a template to edit or write from.</p>}
  </div>
}

function StarterTemplates() {
  const create = useCreateTemplate()
  return <div className="form-actions journal-starters">
    {starterTemplates.map(starter => <Button key={starter.name} disabled={create.isPending}
      onClick={() => create.mutate({ id: crypto.randomUUID(), ...starter })}>Add “{starter.name}”</Button>)}
    {create.error && <span role="alert" className="small">{journalMessage(create.error)}</span>}
  </div>
}

function TemplateForm({ template, onDone, onWrite }: {
  template: Template | null; onDone: (id: string | null) => void; onWrite: (template: Template) => void
}) {
  const [name, setName] = useState(template?.name ?? '')
  const [entryType, setEntryType] = useState<EntryType>(template?.entryType ?? 'daily')
  const [body, setBody] = useState(template?.body ?? '')
  const [confirm, setConfirm] = useState(false)
  const newId = useRef(crypto.randomUUID())
  const create = useCreateTemplate()
  const edit = useEditTemplate()
  const remove = useDeleteTemplate()
  const error = create.error ?? edit.error ?? remove.error
  const busy = create.isPending || edit.isPending || remove.isPending
  const tooLong = name.trim().length > journalLimits.templateNameChars || body.length > journalLimits.templateBodyChars
  const dirty = !template || template.name !== name.trim() || template.entryType !== entryType || template.body !== body

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (busy || name.trim() === '' || tooLong) return
    if (!template) create.mutate({ id: newId.current, name, entryType, body }, { onSuccess: saved => onDone(saved.id) })
    else edit.mutate({ id: template.id, expectedRevision: template.revision, name, entryType, body })
  }

  return <form className="journal-template-form inspector-form" aria-label={template ? 'Edit template' : 'New template'} onSubmit={submit}>
    <label>Name
      <input value={name} required maxLength={journalLimits.templateNameChars + 20} onChange={event => setName(event.target.value)} />
    </label>
    <label>Entry type
      <select value={entryType} onChange={event => setEntryType(event.target.value as EntryType)}>
        {entryTypes.map(type => <option key={type} value={type}>{entryTypeLabels[type]}</option>)}
      </select>
    </label>
    <label>Body <span className="muted small">Plain Markdown text</span>
      <textarea rows={10} value={body} onChange={event => setBody(event.target.value)} />
    </label>
    {(error || tooLong) && <p className="notice" role="alert">{error ? journalMessage(error) : 'This template is too long.'}</p>}
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={busy || name.trim() === '' || tooLong || !dirty}>
        {busy ? 'Saving…' : template ? 'Save template' : 'Create template'}</Button>
      {template && <Button disabled={dirty} onClick={() => onWrite(template)}>Write from template</Button>}
      {template && !confirm && <Button className="journal-danger" onClick={() => setConfirm(true)}>Delete…</Button>}
      {template && confirm && <>
        <span className="small">Delete this template? Entries written from it stay as they are.</span>
        <Button className="journal-danger" disabled={busy} onClick={() => remove.mutate(
          { id: template.id, expectedRevision: template.revision, confirmed: true }, { onSuccess: () => onDone(null) })}>
          Delete template</Button>
        <Button onClick={() => setConfirm(false)}>Cancel</Button>
      </>}
    </div>
  </form>
}

// Expanded view of one card: full content, editors for content cards and a
// caption for files and links, plus the card's placement actions. Removing a
// placement is distinct from deleting the record it shows (owner: Agent I).
import { useState, type ReactNode } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { ConfirmDialog, Dialog } from '../home/Dialog'
import { BoardActions, CardFace, type CardActions } from './cards'
import { boardClient } from './client'
import {
  codeContent, decisionLogContent, decisionStatuses, labelContent, limits, referenceContent, shapeContent, shapeForms,
  tableContent, titledContent, tones, validContent,
  type CodeContent, type Decision, type DecisionLogContent, type Item, type LabelContent, type ShapeContent, type TableContent,
} from './contracts'
import { entityHref, itemStatus, itemTitle, kindLabels } from './labels'
import { useBoardWrite } from './query'

export type PlacementActions = {
  remove: (item: Item) => void
  stack: (item: Item, front: boolean) => void
  leaveContainer: (item: Item) => void
}

const openLabels: Partial<Record<Item['kind'], string>> = {
  task: 'Open in Tasks', note: 'Open in Notes', board: 'Open board', project: 'Open project', milestone: 'Open project',
  resource: 'Open in Library', inbox_item: 'Open in Inbox',
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="board-field"><span>{label}</span>{children}</label>
}

function LabelEditor({ value, onChange }: { value: LabelContent; onChange: (value: LabelContent) => void }) {
  return <>
    <Field label="Text"><textarea rows={4} maxLength={limits.label} value={value.text} onChange={event => onChange({ ...value, text: event.target.value })} /></Field>
    <Field label="Style"><select value={value.style} onChange={event => onChange({ ...value, style: event.target.value === 'heading' ? 'heading' : 'text' })}>
      <option value="text">Text</option><option value="heading">Heading</option></select></Field>
  </>
}

function CodeEditor({ value, onChange }: { value: CodeContent; onChange: (value: CodeContent) => void }) {
  return <>
    <Field label="Title"><input maxLength={limits.title} value={value.title} onChange={event => onChange({ ...value, title: event.target.value })} /></Field>
    <Field label="Language"><input maxLength={40} value={value.language} placeholder="rust, sql, ts…" onChange={event => onChange({ ...value, language: event.target.value })} /></Field>
    <Field label="Code"><textarea className="board-code-input" rows={12} maxLength={limits.code} spellCheck={false} value={value.code}
      onChange={event => onChange({ ...value, code: event.target.value })} /></Field>
  </>
}

function TableEditor({ value, onChange }: { value: TableContent; onChange: (value: TableContent) => void }) {
  const set = (row: number, column: number, cell: string) =>
    onChange({ ...value, rows: value.rows.map((cells, index) => index === row ? cells.map((old, at) => at === column ? cell : old) : cells) })
  return <>
    <Field label="Title"><input maxLength={limits.title} value={value.title} onChange={event => onChange({ ...value, title: event.target.value })} /></Field>
    <div className="board-table-wrap"><table className="board-table editing">
      <thead><tr>{value.columns.map((column, index) => <th key={index} scope="col">
        <input aria-label={`Column ${index + 1} name`} maxLength={100} value={column}
          onChange={event => onChange({ ...value, columns: value.columns.map((old, at) => at === index ? event.target.value : old) })} />
      </th>)}<th><span className="board-sr-only">Row actions</span></th></tr></thead>
      <tbody>{value.rows.map((row, rowIndex) => <tr key={rowIndex}>
        {row.map((cell, column) => <td key={column}><input aria-label={`Row ${rowIndex + 1}, ${value.columns[column] || `column ${column + 1}`}`}
          maxLength={limits.cell} value={cell} onChange={event => set(rowIndex, column, event.target.value)} /></td>)}
        <td><Button aria-label={`Remove row ${rowIndex + 1}`} onClick={() => onChange({ ...value, rows: value.rows.filter((_, at) => at !== rowIndex) })}>×</Button></td>
      </tr>)}</tbody>
    </table></div>
    <div className="form-actions">
      <Button disabled={value.rows.length >= limits.rows} onClick={() => onChange({ ...value, rows: [...value.rows, value.columns.map(() => '')] })}>Add row</Button>
      <Button disabled={value.columns.length >= limits.columns} onClick={() => onChange({
        ...value, columns: [...value.columns, `Column ${value.columns.length + 1}`], rows: value.rows.map(row => [...row, '']),
      })}>Add column</Button>
      <Button disabled={value.columns.length <= 1} onClick={() => onChange({
        ...value, columns: value.columns.slice(0, -1), rows: value.rows.map(row => row.slice(0, -1)),
      })}>Remove last column</Button>
    </div>
  </>
}

function ShapeEditor({ value, onChange }: { value: ShapeContent; onChange: (value: ShapeContent) => void }) {
  return <>
    <Field label="Text"><input maxLength={limits.title} value={value.text} onChange={event => onChange({ ...value, text: event.target.value })} /></Field>
    <Field label="Shape"><select value={value.shape} onChange={event => onChange({ ...value, shape: event.target.value as ShapeContent['shape'] })}>
      {shapeForms.map(form => <option key={form} value={form}>{form}</option>)}</select></Field>
    <Field label="Colour"><select value={value.tone} onChange={event => onChange({ ...value, tone: event.target.value as ShapeContent['tone'] })}>
      {tones.map(tone => <option key={tone} value={tone}>{tone}</option>)}</select></Field>
  </>
}

function DecisionEditor({ value, onChange }: { value: DecisionLogContent; onChange: (value: DecisionLogContent) => void }) {
  const update = (id: string, patch: Partial<Decision>) =>
    onChange({ ...value, entries: value.entries.map(entry => entry.id === id ? { ...entry, ...patch } : entry) })
  return <>
    <Field label="Log title"><input maxLength={limits.title} value={value.title} onChange={event => onChange({ ...value, title: event.target.value })} /></Field>
    <ol className="board-decision-editor">
      {value.entries.map((entry, index) => <li key={entry.id}>
        <Field label={`Decision ${index + 1}`}><input maxLength={limits.title} value={entry.title} onChange={event => update(entry.id, { title: event.target.value })} /></Field>
        <Field label="Context and outcome"><textarea rows={2} maxLength={limits.detail} value={entry.detail} onChange={event => update(entry.id, { detail: event.target.value })} /></Field>
        <div className="form-actions">
          <Field label="Status"><select value={entry.status} onChange={event => update(entry.id, { status: event.target.value as Decision['status'] })}>
            {decisionStatuses.map(status => <option key={status} value={status}>{status}</option>)}</select></Field>
          <Field label="Date"><input type="date" value={entry.date ?? ''} onChange={event => update(entry.id, { date: event.target.value || null })} /></Field>
          <Button aria-label={`Remove decision ${index + 1}`} onClick={() => onChange({ ...value, entries: value.entries.filter(other => other.id !== entry.id) })}>Remove</Button>
        </div>
      </li>)}
    </ol>
    <Button disabled={value.entries.length >= limits.decisions} onClick={() => onChange({
      ...value, entries: [...value.entries, { id: crypto.randomUUID(), title: 'New decision', detail: '', status: 'proposed', date: null }],
    })}>Add decision</Button>
  </>
}

/** Draft editor for whatever the card stores. Returns null when nothing is editable. */
function ContentEditor({ item, draft, setDraft }: { item: Item; draft: unknown; setDraft: (value: unknown) => void }) {
  switch (item.kind) {
    case 'label': { const value = labelContent(draft) ?? labelContent(item.content); return value ? <LabelEditor value={value} onChange={setDraft} /> : null }
    case 'code': { const value = codeContent(draft) ?? codeContent(item.content); return value ? <CodeEditor value={value} onChange={setDraft} /> : null }
    case 'table': { const value = tableContent(draft) ?? tableContent(item.content); return value ? <TableEditor value={value} onChange={setDraft} /> : null }
    case 'shape': { const value = shapeContent(draft) ?? shapeContent(item.content); return value ? <ShapeEditor value={value} onChange={setDraft} /> : null }
    case 'decision_log': { const value = decisionLogContent(draft) ?? decisionLogContent(item.content); return value ? <DecisionEditor value={value} onChange={setDraft} /> : null }
    case 'column': case 'group': {
      const value = (draft as { title?: string } | undefined) ?? titledContent(item.content) ?? { title: '' }
      return <Field label="Title"><input maxLength={limits.title} value={value.title ?? ''} onChange={event => setDraft({ title: event.target.value })} /></Field>
    }
    case 'attachment': case 'resource': {
      const value = (draft as { caption?: string } | undefined) ?? referenceContent(item.content) ?? {}
      return <Field label="Caption on this board"><input maxLength={limits.caption} value={value.caption ?? ''}
        onChange={event => setDraft(event.target.value ? { caption: event.target.value } : {})} /></Field>
    }
    default: return null
  }
}

export function ExpandedCard({ item, actions, placement, readOnly, onClose }: {
  item: Item; actions: CardActions; placement: PlacementActions; readOnly: boolean; onClose: () => void
}) {
  const [draft, setDraft] = useState<unknown>(undefined)
  const [confirmRemove, setConfirmRemove] = useState(false)
  const save = useBoardWrite(boardClient.editItem)
  const editor = readOnly ? null : <ContentEditor item={item} draft={draft} setDraft={setDraft} />
  const dirty = draft !== undefined
  const valid = dirty && validContent(item.kind, draft)
  const href = entityHref(item)
  const content = item.state === 'content'
  const caption = referenceContent(item.content)?.caption
  return <>
    <Dialog title={itemTitle(item)} onClose={onClose} className="board-dialog wide" actions={<>
      {!readOnly && <>
        <Button onClick={() => placement.stack(item, true)}>Bring to front</Button>
        <Button onClick={() => placement.stack(item, false)}>Send to back</Button>
        {item.parentItemId && <Button onClick={() => placement.leaveContainer(item)}>Take out of container</Button>}
        <Button className="danger" onClick={() => content ? setConfirmRemove(true) : placement.remove(item)}>Remove from board</Button>
      </>}
      <Button onClick={onClose}>Close</Button>
      {editor && <Button className="primary" disabled={!valid || save.isPending} onClick={() => save.mutate(
        { id: item.id, expectedRevision: item.revision, content: draft }, { onSuccess: () => setDraft(undefined) })}>
        {save.isPending ? 'Saving…' : 'Save'}</Button>}
    </>}>
      <p className="muted small">{kindLabels[item.kind]} · {itemStatus(item)}</p>
      <BoardActions.Provider value={actions}>
        <div className="board-expanded" data-kind={item.kind}><CardFace item={item} /></div>
      </BoardActions.Provider>
      {caption && <p className="board-caption">{caption}</p>}
      {href && <p><a href={href} onClick={onClose}>{openLabels[item.kind] ?? 'Open'} <span aria-hidden="true">↗</span></a></p>}
      {!content && !readOnly && <p className="muted small">Removing this card keeps the {kindLabels[item.kind].toLowerCase()} itself.</p>}
      {editor && <div className="board-form">{editor}</div>}
      {dirty && !valid && <p role="alert" className="board-field-error">Fill in the required text and keep within the limits to save.</p>}
      {save.error && <ErrorNotice error={save.error}>
        {save.error.code === 'conflict' && <Button onClick={() => { setDraft(undefined); save.reset() }}>Discard my changes</Button>}
      </ErrorNotice>}
    </Dialog>
    {confirmRemove && <ConfirmDialog title="Remove this card?" danger confirm="Remove card" cancel="Keep card"
      message={`The ${kindLabels[item.kind].toLowerCase()} and what it holds are stored only on this board, so removing it deletes them.`}
      onClose={() => setConfirmRemove(false)} onConfirm={() => { setConfirmRemove(false); placement.remove(item) }} />}
  </>
}

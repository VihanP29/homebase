import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { isRevision, object, type CommandError } from '../../lib/contracts'
import { command, isNull } from '../../lib/native'
import { formatBytes } from './backup'
import { localWriteOptions } from './query'

const options = [
  { scope: 'tasks', label: 'Tasks', detail: 'Titles, status, priority and dates' },
  { scope: 'journal', label: 'Journal', detail: 'Titles, full entries, mood and energy, including private entries' },
  { scope: 'transactions', label: 'Financial transactions', detail: 'Amounts, currencies, descriptions and notes' },
] as const

type Scope = typeof options[number]['scope']
type Count = { scope: Scope; records: number }
type Preview = { counts: Count[]; files: number; fileBytes: number }
type Exported = { directory: string; records: number }
const labels = Object.fromEntries(options.map(({ scope, label }) => [scope, label]))

const isPreview = (value: unknown): value is Preview => object(value)
  && isRevision(value.files) && isRevision(value.fileBytes) && Array.isArray(value.counts)
  && value.counts.every(item => object(item) && options.some(({ scope }) => item.scope === scope) && isRevision(item.records))
const isExported = (value: unknown): value is Exported => object(value) && typeof value.directory === 'string'
  && /^export-[0-9a-f-]{36}$/.test(value.directory) && isRevision(value.records)

export default function PortableExport() {
  const [scopes, setScopes] = useState<Scope[]>(['tasks'])
  const [includeSensitive, setIncludeSensitive] = useState(false)
  const [withAttachments, setWithAttachments] = useState(false)
  const canIncludeAttachments = scopes.includes('tasks') || scopes.includes('journal')
  const includeAttachments = canIncludeAttachments && withAttachments
  const selection = { scopes, includeAttachments }
  const sensitive = includeAttachments || scopes.some(scope => scope === 'journal' || scope === 'transactions')
  const preview = useMutation<Preview, CommandError>({
    ...localWriteOptions,
    mutationFn: () => command('preview_portable_export', { selection }, isPreview),
  })
  const save = useMutation<Exported, CommandError, Preview>({
    ...localWriteOptions,
    mutationFn: expectedPreview => command('write_portable_export', {
      request: { selection, expectedPreview, confirmed: true, includeSensitive },
    }, isExported),
  })
  const reveal = useMutation<null, CommandError>({
    ...localWriteOptions, mutationFn: () => command('reveal_portable_exports', undefined, isNull),
  })
  const pending = preview.isPending || save.isPending
  const error = preview.error ?? (save.error?.code === 'conflict' ? null : save.error) ?? reveal.error

  return <Card>
    <h2>Portable export</h2>
    <p>Save selected records as JSON in Homebase’s local Exports folder. Exports cover active records. Include attached files separately.</p>
    <fieldset disabled={pending}>
      <legend>Choose data</legend>
      {options.map(({ scope, label, detail }) => <label key={scope} className="check-row">
        <span>{label}<small className="muted"> · {detail}</small></span>
        <input type="checkbox" checked={scopes.includes(scope)} onChange={event => {
          const next = event.target.checked ? [...scopes, scope] : scopes.filter(value => value !== scope)
          setScopes(next)
          if (!next.includes('tasks') && !next.includes('journal')) setWithAttachments(false)
          setIncludeSensitive(false)
          preview.reset()
          save.reset()
        }} />
      </label>)}
      <label className="check-row">
        <span>Include files attached to selected tasks and journal entries</span>
        <input type="checkbox" disabled={!canIncludeAttachments} checked={includeAttachments} onChange={event => {
          setWithAttachments(event.target.checked)
          setIncludeSensitive(false)
          preview.reset()
          save.reset()
        }} />
      </label>
    </fieldset>
    <div className="form-actions">
      <Button disabled={!scopes.length || pending} onClick={() => {
        save.reset()
        setIncludeSensitive(false)
        preview.mutate()
      }}>{preview.isPending ? 'Preparing…' : 'Preview export'}</Button>
      <Button disabled={reveal.isPending} onClick={() => reveal.mutate()}>Show Exports in Finder</Button>
    </div>
    {preview.data && !save.data && <>
      <ul aria-label="Export preview">
        {preview.data.counts.map(({ scope, records }) => <li key={scope}>{labels[scope]} · {records}</li>)}
        {includeAttachments && <li>Attached files · {preview.data.files} ({formatBytes(preview.data.fileBytes)})</li>}
      </ul>
      {sensitive && <label className="check-row">
        <span>Allow the selected journal entries, financial data or files in this local export</span>
        <input type="checkbox" checked={includeSensitive} disabled={pending}
          onChange={event => setIncludeSensitive(event.target.checked)} />
      </label>}
      <Button className="primary" disabled={pending || (sensitive && !includeSensitive)}
        onClick={() => save.mutate(preview.data!)}>{save.isPending ? 'Saving…' : 'Save export'}</Button>
      {save.error?.code === 'conflict' && <p role="alert">The export counts or file sizes changed. Preview again before saving.</p>}
    </>}
    {save.data && <p role="status">Saved {save.data.records} records in <strong>{save.data.directory}</strong>.</p>}
    {error?.code === 'validation' && error.field === 'scopes'
      ? <p role="alert">Choose fewer data types. One export can contain up to 50,000 records and 32 MB of JSON.</p>
      : error?.code === 'validation' && error.field === 'attachmentFile'
        ? <p role="alert">An attachment is missing or damaged. Uncheck attached files to export the records.</p>
        : error?.code === 'validation' && error.field === 'attachments'
          ? <p role="alert">The attachment selection is too large. One export can include up to 1 GB of attached files.</p>
          : error && <ErrorNotice error={error} />}
  </Card>
}

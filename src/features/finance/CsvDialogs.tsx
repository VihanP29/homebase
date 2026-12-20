import { useRef, useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { Dialog } from '../home/Dialog'
import { downloadText } from '../timeline/ExportDialog'
import { columnNames, type CsvInput, type Mapping, type Preview } from './contracts'
import { monthEnd } from './format'
import { useCsvActions } from './query'

export function ImportFinanceCsv({ currency, onClose }: { currency: string; onClose: () => void }) {
  const { preview, importer } = useCsvActions()
  const [input, setInput] = useState<CsvInput>({ text: '', mapping: null, defaultCurrency: currency, direction: 'expense' })
  const [file, setFile] = useState('')
  const [fileError, setFileError] = useState('')
  const [display, setDisplay] = useState<Preview>()
  const [confirmed, setConfirmed] = useState<CsvInput>()
  const batch = useRef<string | null>(null)
  const load = useRef(0)
  const pending = preview.isPending || importer.isPending

  function inspect(draft: CsvInput) {
    setConfirmed(undefined)
    preview.mutate(draft, { onSuccess: value => {
      setInput({ ...draft, mapping: value.mapping })
      setDisplay(value)
      if (value.mapped) setConfirmed({ ...draft, mapping: value.mapping })
    } })
  }

  function update(changes: Partial<CsvInput>) {
    setInput(current => ({ ...current, ...changes }))
    setConfirmed(undefined)
    batch.current = null
    preview.reset()
    importer.reset()
  }

  function changeMapping(key: keyof Mapping, column: string) {
    if (!input.mapping) return
    const index = column === '' ? null : Number(column)
    const mapping = { ...input.mapping }
    for (const field of columnNames) {
      if (mapping[field] === index) mapping[field] = null
    }
    mapping[key] = index
    update({ mapping })
  }

  return <Dialog title="Import transactions" className="finance-csv" onClose={() => { if (!importer.isPending) onClose() }}>
    {importer.data ? <>
      <p role="status">Imported {importer.data.importedCount} · {importer.data.duplicateCount} duplicates · {importer.data.invalidCount} invalid</p>
      <Button className="primary" onClick={onClose}>Done</Button>
    </> : <>
      <label className="finance-file">CSV file<input type="file" accept=".csv,text/csv" disabled={pending} onChange={async event => {
        const chosen = event.target.files?.[0]
        const request = ++load.current
        setFileError('')
        setDisplay(undefined)
        setFile('')
        update({ text: '', mapping: null })
        if (!chosen) return
        if (chosen.size > 5_000_000) {
          setFileError('Choose a CSV file smaller than 5 MB.')
          return
        }
        try {
          const source = await chosen.text()
          if (load.current !== request) return
          setFile(chosen.name)
          const draft = { ...input, text: source, mapping: null }
          update(draft)
          inspect(draft)
        } catch {
          if (load.current === request) setFileError('Couldn’t read this CSV file.')
        }
      }} /></label>
      {fileError && <p role="alert">{fileError}</p>}
      <p className="muted">Use a header row and dates in YYYY-MM-DD format.</p>
      <form className="finance-form" onSubmit={event => { event.preventDefault(); inspect(input) }}>
        <label>Fallback currency<input value={input.defaultCurrency} pattern="[A-Z]{3}" maxLength={3} required disabled={pending}
          onChange={event => update({ defaultCurrency: event.target.value.toUpperCase() })} /></label>
        <label>When type is blank<select value={input.direction} disabled={pending}
          onChange={event => update({ direction: event.target.value as CsvInput['direction'] })}>
          <option value="expense">Treat as expense</option><option value="income">Treat as income</option>
          <option value="signed">Negative expenses, positive income</option>
        </select></label>
        {display && input.mapping && columnNames.map(key =>
          <label key={key}>{key[0].toUpperCase() + key.slice(1)}{key === 'date' || key === 'amount' ? ' (required)' : ''}
            <select value={input.mapping?.[key] ?? ''} disabled={pending} onChange={event => changeMapping(key, event.target.value)}>
              <option value="">Unmapped</option>
              {display.headers.map((header, index) => <option key={index} value={index}>{header || `Column ${index + 1}`}</option>)}
            </select>
          </label>)}
        <div className="finance-wide form-actions">
          <Button type="submit" disabled={!input.text || pending}>{preview.isPending ? 'Reading…' : 'Preview rows'}</Button>
        </div>
      </form>
      {preview.error && <ErrorNotice error={preview.error}><p>Check the CSV formatting and column mapping.</p></ErrorNotice>}
      {importer.error && <ErrorNotice error={importer.error} />}
      {display && <>
        <p role="status">{confirmed
          ? `${display.counts.importedCount} ready · ${display.counts.duplicateCount} duplicates · ${display.counts.invalidCount} invalid`
          : 'Map the date and amount columns, then preview your selections.'}</p>
        {display.rows.length > 0 && <div className="finance-scroll">
          <table><caption>First {display.rows.length} rows</caption><thead><tr>
            <th>Line</th><th>Status</th>{display.headers.map((header, index) => <th key={index}>{header || `Column ${index + 1}`}</th>)}
          </tr></thead><tbody>{display.rows.map(row =>
            <tr key={row.line}><th>{row.line}</th><td>{row.status}{row.field ? ` · ${row.field}` : ''}</td>
              {display.headers.map((_, index) => <td key={index}>{row.values[index]}</td>)}</tr>)}</tbody></table>
        </div>}
      </>}
      <div className="form-actions">
        <Button onClick={onClose} disabled={importer.isPending}>Cancel</Button>
        <Button className="primary" disabled={!confirmed || !display?.counts.importedCount || pending} onClick={() => {
          if (!confirmed) return
          batch.current ??= crypto.randomUUID()
          importer.mutate({ id: batch.current, fileName: file, input: confirmed })
        }}>{importer.isPending ? 'Importing…' : 'Confirm import'}</Button>
      </div>
    </>}
  </Dialog>
}

export function ExportFinanceCsv({ month, onClose }: { month: string; onClose: () => void }) {
  const { exporter } = useCsvActions()
  const [confirmed, setConfirmed] = useState(false)
  const [savedName, setSavedName] = useState('')
  return <Dialog title="Export transactions" onClose={onClose}>
    <form className="finance-form" onChange={() => setConfirmed(false)} onSubmit={event => {
      event.preventDefault()
      if (!confirmed) return
      const form = new FormData(event.currentTarget)
      const from = String(form.get('from'))
      const to = String(form.get('to'))
      exporter.mutate({ from, to }, { onSuccess: result => {
        const name = `homebase-transactions-${from}-to-${to}.csv`
        downloadText(result.text, name, 'csv')
        setSavedName(name)
      } })
    }}>
      <label>From<input type="date" name="from" defaultValue={`${month}-01`} required /></label>
      <label>Through<input type="date" name="to" defaultValue={monthEnd(month)} required /></label>
      <label className="finance-check finance-wide" onChange={event => event.stopPropagation()}>
        <input type="checkbox" checked={confirmed} onChange={event => setConfirmed(event.target.checked)} />
        Include transaction amounts, descriptions and notes in this CSV
      </label>
      {exporter.error && <div className="finance-wide"><ErrorNotice error={exporter.error} /></div>}
      <div className="finance-wide form-actions">
        <Button onClick={onClose}>{exporter.data ? 'Done' : 'Cancel'}</Button>
        <Button type="submit" className="primary" disabled={!confirmed || exporter.isPending}>
          {exporter.isPending ? 'Preparing…' : 'Download CSV'}
        </Button>
      </div>
    </form>
    {savedName && exporter.data && <>
      <p role="status">Downloaded {exporter.data.rowCount} transactions as {savedName}.</p>
      <label>CSV text<textarea className="finance-export-text" readOnly value={exporter.data.text}
        onFocus={event => event.currentTarget.select()} /></label>
    </>}
  </Dialog>
}

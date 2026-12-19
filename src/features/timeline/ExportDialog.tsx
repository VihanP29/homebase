// Owner: Agent P (M5). Historical export of a date range as JSON or CSV.
// Private titles are redacted natively; the user still confirms explicitly,
// because standard titles and notes are personal content.
import { useState } from 'react'
import { Button, ErrorNotice } from '../../components/ui'
import { Dialog } from '../home/Dialog'
import type { ExportFormat, Group } from './contracts'
import { groupLabels, timelineMessage, type Range } from './logic'
import { useExportTimeline } from './query'
import '../home/home.css'

const mimeTypes: Record<ExportFormat, string> = { json: 'application/json;charset=utf-8', csv: 'text/csv;charset=utf-8' }

export function downloadText(text: string, name: string, format: ExportFormat, doc: Document = document) {
  const url = URL.createObjectURL(new Blob([text], { type: mimeTypes[format] }))
  const link = doc.createElement('a')
  link.href = url
  link.download = name
  link.hidden = true
  doc.body.append(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 60_000)
}

export function ExportDialog({ range, label, timeZone, groups, onClose }: {
  range: Range; label: string; timeZone: string; groups: Group[]; onClose: () => void
}) {
  const [format, setFormat] = useState<ExportFormat>('csv')
  const [includeHidden, setIncludeHidden] = useState(false)
  const [onlyTab, setOnlyTab] = useState(groups.length > 0)
  const [confirmed, setConfirmed] = useState(false)
  const [result, setResult] = useState<{ text: string; name: string; count: number } | null>(null)
  const [copied, setCopied] = useState<boolean | null>(null)
  const exporter = useExportTimeline()
  const message = timelineMessage(exporter.error)

  function run() {
    if (!confirmed || exporter.isPending) return
    exporter.mutate({
      from: range.from, to: range.to, timeZone, format, includeHidden, groups: onlyTab ? groups : [], confirmed: true,
    }, {
      onSuccess: value => {
        setResult({ text: value.text, name: value.fileName, count: value.count })
        setCopied(null)
        downloadText(value.text, value.fileName, value.format)
      },
    })
  }

  const change = (apply: () => void) => { apply(); setResult(null); exporter.reset() }
  return <Dialog title="Export timeline" onClose={onClose} actions={<>
    <Button onClick={onClose}>Close</Button>
    <Button className="primary" disabled={!confirmed || exporter.isPending} onClick={run}>
      {exporter.isPending ? 'Exporting…' : `Export ${format.toUpperCase()}`}</Button>
  </>}>
    <p>Exports {label} ({range.from} to {range.to}) as a file you can keep.</p>
    <fieldset className="timeline-export-format">
      <legend>Format</legend>
      {(['csv', 'json'] as const).map(value => <label key={value} className="w-check">
        <input type="radio" name="timeline-format" checked={format === value} onChange={() => change(() => setFormat(value))} />
        {value === 'csv' ? 'CSV (spreadsheets)' : 'JSON (structured)'}</label>)}
    </fieldset>
    {groups.length > 0 && <label className="w-check"><input type="checkbox" checked={onlyTab}
      onChange={event => change(() => setOnlyTab(event.target.checked))} />
      Only {groups.map(group => groupLabels[group]).join(', ')}</label>}
    <label className="w-check"><input type="checkbox" checked={includeHidden}
      onChange={event => change(() => setIncludeHidden(event.target.checked))} />Include hidden entries</label>
    <div className="timeline-export-confirm">
      <p className="small">Private notes, captures, journal entries and private timeline entries appear only as
        “Private note”, “Journal entry” or “Private entry”, without their text. Titles of tasks, projects, topics and
        standard entries are included.</p>
      <label className="w-check"><input type="checkbox" checked={confirmed}
        onChange={event => change(() => setConfirmed(event.target.checked))} />
        I understand this file contains my personal activity history.</label>
    </div>
    {exporter.error && (message ? <p className="notice" role="alert">{message}</p> : <ErrorNotice error={exporter.error} />)}
    {result && <div className="timeline-export">
      <p className="muted small" role="status">{result.count === 0 ? 'Nothing to export in this range. ' : ''}
        Saved as {result.name} in your downloads folder. If no file appears, copy the text below into a file.</p>
      <textarea readOnly rows={5} value={result.text} aria-label="Exported timeline text" />
      <Button onClick={() => void navigator.clipboard?.writeText(result.text).then(() => setCopied(true), () => setCopied(false))}>
        {copied ? 'Copied' : 'Copy text'}</Button>
      {copied === false && <p className="danger-text small" role="alert">Copying failed. Select the text and copy it instead.</p>}
    </div>}
  </Dialog>
}

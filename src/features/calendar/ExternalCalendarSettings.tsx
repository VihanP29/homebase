import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { systemZone } from '../../lib/time'
import { localReadOptions, localWriteOptions } from '../settings/query'
import {
  externalCalendarClient as client, snapshotError, snapshotSummary,
  type ConnectInput, type ExternalCalendar, type Snapshot, type SnapshotChanges, type SnapshotResult,
} from './external'
import { readIcsFile } from './ics'
import { calendarKey } from './query'
import './calendar.css'

const sourceKey = [...calendarKey, 'external-sources'] as const
type SourceRevision = { id: string; expectedRevision: number }

function Errors({ error, refresh = false }: { error: CommandError | null; refresh?: boolean }) {
  if (!error) return null
  return <ErrorNotice error={error}>
    <p>{snapshotError(error)}{refresh ? ' Your last successful snapshot is still available.' : ''}</p>
  </ErrorNotice>
}

function ExternalSource({ source }: { source: ExternalCalendar }) {
  const cache = useQueryClient()
  const invalidate = () => cache.invalidateQueries({ queryKey: calendarKey })
  const fileLoad = useRef(0)
  const [pending, setPending] = useState<{ fileName: string; snapshot: Snapshot; changes: SnapshotChanges }>()
  const [result, setResult] = useState<SnapshotChanges>()
  const [fileError, setFileError] = useState('')
  const [reading, setReading] = useState(false)
  const [confirmRemove, setConfirmRemove] = useState(false)
  const preview = useMutation<SnapshotChanges, CommandError, Snapshot>({
    ...localWriteOptions, mutationFn: client.preview,
  })
  const refresh = useMutation<SnapshotResult, CommandError, Snapshot>({
    ...localWriteOptions, mutationFn: client.refresh, onSettled: invalidate,
  })
  const toggle = useMutation<ExternalCalendar, CommandError, SourceRevision & { enabled: boolean }>({
    ...localWriteOptions, mutationFn: client.setEnabled, onSettled: invalidate,
  })
  const remove = useMutation<boolean, CommandError, SourceRevision>({
    ...localWriteOptions, mutationFn: client.remove, onSettled: invalidate,
  })
  const identity = { id: source.id, expectedRevision: source.revision }
  const busy = reading || preview.isPending || refresh.isPending || toggle.isPending || remove.isPending

  async function pick(file: File) {
    const chosen = ++fileLoad.current
    setPending(undefined)
    setResult(undefined)
    setFileError('')
    setReading(true)
    preview.reset()
    refresh.reset()
    try {
      const content = await readIcsFile(file)
      if (chosen !== fileLoad.current) return
      const snapshot = { ...identity, content }
      preview.mutate(snapshot, { onSuccess: changes => setPending({ fileName: file.name, changes, snapshot }) })
    } catch (error) {
      if (chosen === fileLoad.current) setFileError(error instanceof Error && error.message === 'too_large'
        ? 'Choose an .ics file no larger than 2 MiB.'
        : 'Homebase couldn’t open the selected file. Your last successful snapshot is still available.')
    } finally {
      if (chosen === fileLoad.current) setReading(false)
    }
  }

  return <li className="external-calendar-source">
    <div className="external-calendar-heading">
      <div><h3>{source.name}</h3><p className="muted small">{source.enabled ? 'Enabled' : 'Disabled'} · {source.timeZone}</p></div>
      <Button disabled={busy} onClick={() => {
        setPending(undefined)
        setConfirmRemove(false)
        toggle.mutate({ ...identity, enabled: !source.enabled })
      }}>{source.enabled ? 'Disable' : 'Enable'}</Button>
    </div>
    <p className="muted small">{source.lastSyncedAt === null
      ? 'No snapshot yet.'
      : `Last synced ${new Date(source.lastSyncedAt).toLocaleString()} · ${source.eventCount} cached events`}</p>
    {source.enabled && <label className="external-calendar-file">Choose latest .ics export
      <input type="file" accept=".ics,text/calendar" disabled={busy} onChange={event => {
        const input = event.currentTarget
        const file = input.files?.[0]
        input.value = ''
        if (file) void pick(file)
      }} />
    </label>}
    {(reading || preview.isPending) && <p role="status">Reading snapshot…</p>}
    {fileError && <p role="alert">{fileError}</p>}
    <Errors error={preview.error ?? refresh.error} refresh />
    <Errors error={toggle.error ?? remove.error} />
    {pending && source.enabled && (pending.snapshot.expectedRevision === source.revision
      ? <div className="external-calendar-preview">
        <strong>{pending.fileName}</strong>
        <p>{snapshotSummary(pending.changes)}</p>
        {pending.changes.removed > 0 && <p>Events missing from this export will disappear from this external calendar.</p>}
        <div className="form-actions">
          <Button disabled={busy} onClick={() => setPending(undefined)}>Cancel preview</Button>
          <Button className="primary" disabled={busy} onClick={() => refresh.mutate(pending.snapshot, {
            onSuccess: value => { setResult(value.changes); setPending(undefined) },
          })}>{refresh.isPending ? 'Syncing…' : 'Apply snapshot'}</Button>
        </div>
      </div>
      : <p role="status">The calendar changed during preview. Choose your file again.</p>)}
    {result && <p role="status">Snapshot applied. {snapshotSummary(result)}</p>}
    {confirmRemove
      ? <div className="external-calendar-preview">
        <p>Remove this calendar and its cached events? Your Homebase events stay in place.</p>
        <div className="form-actions">
          <Button disabled={busy} onClick={() => setConfirmRemove(false)}>Cancel</Button>
          <Button className="danger" disabled={busy} onClick={() => remove.mutate(identity)}>Remove calendar</Button>
        </div>
      </div>
      : <Button disabled={busy} onClick={() => setConfirmRemove(true)}>Remove…</Button>}
  </li>
}

export function ExternalCalendarManager() {
  const cache = useQueryClient()
  const sources = useQuery<ExternalCalendar[], CommandError>({
    ...localReadOptions, queryKey: sourceKey, queryFn: client.list,
  })
  const connect = useMutation<ExternalCalendar, CommandError, ConnectInput>({
    ...localWriteOptions, mutationFn: client.connect,
    onSettled: () => cache.invalidateQueries({ queryKey: calendarKey }),
  })
  const [name, setName] = useState('')
  const [confirmed, setConfirmed] = useState(false)
  const clientId = useRef<string | undefined>(undefined)
  return <div className="external-calendars">
    <p>Sync a complete .ics export from another calendar. Refresh by choosing a newer export. The selected file stays on this device.</p>
    <p>External events are read-only in Homebase. A snapshot replaces that calendar’s cached events. Disabling hides its events and keeps the cache.</p>
    {sources.isPending && <p role="status">Loading external calendars…</p>}
    {sources.error && <ErrorNotice error={sources.error}><Button onClick={() => void sources.refetch()}>Retry</Button></ErrorNotice>}
    {sources.data && (sources.data.length > 0
      ? <ul className="external-calendar-list">{sources.data.map(source => <ExternalSource key={source.id} source={source} />)}</ul>
      : <p className="muted">No external calendars connected.</p>)}
    {sources.data && <form className="calendar-form compact" onSubmit={event => {
      event.preventDefault()
      if (!confirmed || !name.trim() || connect.isPending) return
      clientId.current ??= crypto.randomUUID()
      connect.mutate({ id: clientId.current, name, timeZone: systemZone(), confirmed }, {
        onSuccess: () => { clientId.current = undefined; setName(''); setConfirmed(false) },
      })
    }}>
      <label>Calendar name<input value={name} maxLength={80} required disabled={connect.isPending} onChange={event => {
        clientId.current = undefined
        setName(event.target.value)
      }} /></label>
      <label className="external-calendar-confirm"><input type="checkbox" checked={confirmed}
        disabled={connect.isPending} onChange={event => setConfirmed(event.target.checked)} /> Enable read-only file sync</label>
      <Errors error={connect.error} />
      <Button type="submit" className="primary" disabled={!confirmed || !name.trim() || connect.isPending}>
        {connect.isPending ? 'Adding…' : 'Add external calendar'}
      </Button>
    </form>}
  </div>
}

export function ExternalCalendarSettings() {
  return <Card className="settings-card"><h2>External calendars</h2><ExternalCalendarManager /></Card>
}

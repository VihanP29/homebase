import { useEffect, useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { CommandError } from '../../lib/contracts'
import { backupClient, formatBytes, kindLabels, type BackupInfo } from './backup'
import { localReadOptions, localWriteOptions } from './query'

const backupsKey = ['backups'] as const

function describe(backup: BackupInfo) {
  const parts = [formatBytes(backup.bytes + backup.attachmentBytes)]
  if (backup.attachments > 0) parts.push(`${backup.attachments} file${backup.attachments === 1 ? '' : 's'}`)
  return parts.join(' · ')
}

/** Confirmation before replacing all local data with a backup. */
function RestoreDialog({ backup, onCancel, onConfirm, pending, error }: {
  backup: BackupInfo; onCancel: () => void; onConfirm: () => void; pending: boolean; error: CommandError | null
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => { dialog.current?.showModal() }, [])
  return <dialog ref={dialog} className="card confirm-dialog" aria-labelledby="restore-title"
    onCancel={event => { event.preventDefault(); if (!pending) onCancel() }}>
    <h2 id="restore-title">Restore this backup?</h2>
    <p>All tasks, captures, notes, layout and settings will be replaced with the backup from
      {' '}<strong>{new Date(backup.createdAtMs).toLocaleString()}</strong>.</p>
    <p className="muted">Homebase first saves your current data as a new backup, so you can return to it.</p>
    {error && <ErrorNotice error={error} />}
    <div className="form-actions">
      <Button className="primary" disabled={pending} onClick={onConfirm}>{pending ? 'Restoring…' : 'Restore'}</Button>
      <Button disabled={pending} onClick={onCancel} autoFocus>Cancel</Button>
    </div>
  </dialog>
}

export default function DataSettings() {
  const client = useQueryClient()
  const backups = useQuery<BackupInfo[], CommandError>({ ...localReadOptions, queryKey: backupsKey, queryFn: backupClient.list })
  const create = useMutation<BackupInfo, CommandError>({
    ...localWriteOptions, mutationFn: backupClient.create,
    onSettled: () => client.invalidateQueries({ queryKey: backupsKey }),
  })
  const reveal = useMutation<null, CommandError>({ ...localWriteOptions, mutationFn: backupClient.reveal })
  const [confirming, setConfirming] = useState<BackupInfo | null>(null)
  const restore = useMutation<null, CommandError, string>({
    ...localWriteOptions, mutationFn: backupClient.restore,
    // Every cached view came from the replaced profile: start over.
    onSuccess: () => { client.clear(); location.reload() },
    onError: () => client.invalidateQueries(),
  })

  return <Card className="data-settings">
    <h2>Backups</h2>
    <p className="muted">A backup holds your tasks, captures, notes, attached files, Home layout and settings.
      Backups stay on this Mac in Homebase’s data folder. Copy them elsewhere for safekeeping.</p>
    <div className="form-actions">
      <Button className="primary" disabled={create.isPending} onClick={() => create.mutate()}>
        {create.isPending ? 'Backing up…' : 'Back up now'}</Button>
      <Button disabled={reveal.isPending} onClick={() => reveal.mutate()}>Show in Finder</Button>
      {create.data && !create.isPending && <span role="status" className="muted">
        Backup saved{create.data.missingAttachments > 0
          ? `. ${create.data.missingAttachments} attached file${create.data.missingAttachments === 1 ? ' was' : 's were'} missing or damaged and isn’t included.` : '.'}
      </span>}
    </div>
    {(create.error || reveal.error) && <ErrorNotice error={(create.error ?? reveal.error)!} />}
    {!backups.data ? backups.error
      ? <ErrorNotice error={backups.error}><Button onClick={() => void backups.refetch()}>Retry</Button></ErrorNotice>
      : <p role="status" className="muted">Loading backups…</p>
      : backups.data.length === 0
        ? <p className="muted">No backups yet.</p>
        : <ul className="backup-list" aria-label="Backups">
          {backups.data.map(backup => <li key={backup.id}>
            <span>
              <strong>{new Date(backup.createdAtMs).toLocaleString()}</strong>
              <span className="muted small"> · {kindLabels[backup.kind]} · {describe(backup)}</span>
              {backup.missingAttachments > 0 && <span className="small warning-text"> · {backup.missingAttachments} file(s) not included</span>}
            </span>
            <Button aria-label={`Restore backup from ${new Date(backup.createdAtMs).toLocaleString()}`}
              disabled={restore.isPending} onClick={() => { restore.reset(); setConfirming(backup) }}>Restore…</Button>
          </li>)}
        </ul>}
    {confirming && <RestoreDialog backup={confirming} pending={restore.isPending} error={restore.error}
      onCancel={() => setConfirming(null)} onConfirm={() => restore.mutate(confirming.id)} />}
  </Card>
}

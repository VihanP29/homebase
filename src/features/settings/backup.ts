import { isRevision, object } from '../../lib/contracts'
import { command, isNull } from '../../lib/native'

export type BackupKind = 'manual' | 'pre-restore' | 'upgrade' | 'snapshot'
export type BackupInfo = {
  id: string; kind: BackupKind; createdAtMs: number; schemaVersion: number; bytes: number
  attachments: number; attachmentBytes: number; missingAttachments: number
}

const kinds: readonly string[] = ['manual', 'pre-restore', 'upgrade', 'snapshot']
const backupId = /^(manual|pre-restore|upgrade|snapshot)-[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/

export function isBackupInfo(value: unknown): value is BackupInfo {
  return object(value) && Object.keys(value).length === 8
    && typeof value.id === 'string' && backupId.test(value.id)
    && typeof value.kind === 'string' && kinds.includes(value.kind)
    && [value.createdAtMs, value.schemaVersion, value.bytes, value.attachments, value.attachmentBytes,
      value.missingAttachments].every(isRevision)
}

const isBackupList = (value: unknown): value is BackupInfo[] => Array.isArray(value) && value.every(isBackupInfo)

export const backupClient = {
  list: () => command('list_backups', undefined, isBackupList),
  create: () => command('create_backup', undefined, isBackupInfo),
  restore: (id: string) => command('restore_backup', { request: { id, confirmed: true } }, isNull),
  reveal: () => command('reveal_backups', undefined, isNull),
}

export const kindLabels: Record<BackupKind, string> = {
  manual: 'Manual backup',
  'pre-restore': 'Saved before a restore',
  upgrade: 'Saved before an update',
  snapshot: 'Recovery snapshot',
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1 }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`
}

import { describe, expect, it } from 'vitest'
import { formatBytes, isBackupInfo } from '../features/settings/backup'

const valid = {
  id: 'manual-6f1d2b40-3c4e-4c8b-9a51-0d2b7f1e9a10', kind: 'manual', createdAtMs: 1_800_000_000_000,
  schemaVersion: 8, bytes: 98_304, attachments: 2, attachmentBytes: 2048, missingAttachments: 0,
}

describe('backup contract', () => {
  it('accepts native backup listings and rejects unsafe ids or shapes', () => {
    expect(isBackupInfo(valid)).toBe(true)
    for (const patch of [{ id: '../manual' }, { id: 'manual-x' }, { kind: 'other' }, { bytes: -1 },
      { attachments: 1.5 }, { extra: true }]) {
      expect(isBackupInfo({ ...valid, ...patch })).toBe(false)
    }
  })

  it('formats sizes', () => {
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1536)).toBe('1.5 KB')
    expect(formatBytes(50 * 1024 * 1024)).toBe('50 MB')
  })
})

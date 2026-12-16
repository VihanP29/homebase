import { QueryClient, QueryObserver, onlineManager } from '@tanstack/react-query'
import { afterEach, describe, expect, it, vi } from 'vitest'
import fixtures from '../../contracts/fixtures/settings.json'
import { localReadOptions, localWriteOptions, newest, settingsReadOptions, settingsWriteOptions } from '../features/settings/query'
import { resolveSettingsDraft } from '../features/settings/draft'
import type { Settings } from '../lib/contracts'

afterEach(() => onlineManager.setOnline(true))

describe('local settings synchronization', () => {
  it('reads and writes with TanStack Query offline', async () => {
    onlineManager.setOnline(false)
    const client = new QueryClient()
    const queryFn = vi.fn(async () => fixtures.default)
    await expect(client.fetchQuery({ ...localReadOptions, queryKey: ['settings'], queryFn }))
      .resolves.toEqual(fixtures.default)
    const mutationFn = vi.fn(async () => fixtures.updated)
    await expect(client.getMutationCache().build(client, { ...localWriteOptions, mutationFn })
      .execute(fixtures.update)).resolves.toEqual(fixtures.updated)
    expect(queryFn).toHaveBeenCalledOnce()
    expect(mutationFn).toHaveBeenCalledOnce()
    client.clear()
  })

  it('ignores reads older than a confirmed write', () => {
    const before: Settings = { theme: 'system', recordActivity: false, revision: 0 }
    const after: Settings = { theme: 'dark', recordActivity: true, revision: 1 }
    expect(newest(after, before)).toBe(after)
    expect(newest(before, after)).toBe(after)
  })

  it('updates both widget observers through the shared key while offline', async () => {
    onlineManager.setOnline(false)
    const client = new QueryClient()
    const initial: Settings = { theme: 'system', recordActivity: false, revision: 0 }
    const committed: Settings = { theme: 'dark', recordActivity: true, revision: 1 }
    // Simulate a stale IPC read arriving after the successful write response.
    const options = { ...settingsReadOptions(), queryFn: async () => initial }
    const first = new QueryObserver(client, options)
    const second = new QueryObserver(client, options)
    const unsubscribeFirst = first.subscribe(() => {})
    const unsubscribeSecond = second.subscribe(() => {})
    try {
      await client.fetchQuery(options)
      expect(first.getCurrentResult().data).toEqual(initial)
      expect(second.getCurrentResult().data).toEqual(initial)
      await client.getMutationCache().build(client, {
        ...settingsWriteOptions(client),
        mutationFn: async () => committed,
      }).execute({ theme: 'dark', recordActivity: true, expectedRevision: 0 })
      await client.fetchQuery(options)
      expect(first.getCurrentResult().data).toEqual(committed)
      expect(second.getCurrentResult().data).toEqual(committed)
    } finally {
      unsubscribeFirst()
      unsubscribeSecond()
      client.clear()
    }
  })

  it('confirms a committed draft after a lost reply and separates a conflicting second client', async () => {
    onlineManager.setOnline(false)
    const writer = new QueryClient()
    const other = new QueryClient()
    const original: Settings = { theme: 'system', recordActivity: false, revision: 0 }
    const localDraft: Settings = { ...original, theme: 'dark' }
    const otherDraft: Settings = { ...original, theme: 'light' }
    let native = original
    const options = { ...settingsReadOptions(), queryFn: async () => native }
    const observer = new QueryObserver(writer, options)
    const unsubscribe = observer.subscribe(() => {})
    try {
      await Promise.all([writer.fetchQuery(options), other.fetchQuery(options)])
      await expect(writer.getMutationCache().build(writer, {
        ...settingsWriteOptions(writer),
        mutationFn: async () => {
          native = { ...localDraft, revision: 1 }
          throw { code: 'unavailable', retryable: false }
        },
      }).execute({ theme: 'dark', recordActivity: false, expectedRevision: 0 })).rejects.toMatchObject({ code: 'unavailable' })

      expect(resolveSettingsDraft(observer.getCurrentResult().data!, localDraft)).toEqual({
        displayed: native, changed: false, conflict: false, reconciled: true,
      })
      expect(other.getQueryData(options.queryKey)).toEqual(original)
      // A focus-triggered read recovers a change even when this client missed the event.
      const caughtUp = await other.fetchQuery(options)
      expect(resolveSettingsDraft(caughtUp, otherDraft)).toEqual({
        displayed: otherDraft, changed: true, conflict: true, reconciled: false,
      })
      expect(native.revision).toBe(1)
    } finally {
      unsubscribe()
      writer.clear()
      other.clear()
    }
  })
})

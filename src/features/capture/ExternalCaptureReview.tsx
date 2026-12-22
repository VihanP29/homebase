import { useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { href } from '../../app/routes'
import { Button } from '../../components/ui'
import { object, type CommandError } from '../../lib/contracts'
import { command, isNull } from '../../lib/native'
import { Dialog } from '../home/Dialog'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { captureMessage } from './CaptureForm'
import { isCaptureResult, type CaptureResult } from './contracts'
import { captureKey } from './query'
import './capture.css'

type Handoff = {
  id: string
  sender: 'browser' | 'share'
  text: string | null
  url: string | null
}

function isHandoff(value: unknown): value is Handoff {
  return object(value) && typeof value.id === 'string'
    && (value.sender === 'browser' || value.sender === 'share')
    && (value.text === null || typeof value.text === 'string')
    && (value.url === null || typeof value.url === 'string')
    && (value.text !== null || value.url !== null)
}

function isHandoffs(value: unknown): value is Handoff[] {
  return Array.isArray(value) && value.every(isHandoff)
}

const handoffKey = ['capture-handoffs'] as const

export function HandoffDialog({ entry, remaining, onLater, onSaved }: {
  entry: Handoff; remaining: number; onLater: () => void; onSaved?: (result: CaptureResult) => void
}) {
  const client = useQueryClient()
  const [privateCapture, setPrivateCapture] = useState(false)
  const action = useMutation<void, CommandError, 'save' | 'discard'>({
    ...localWriteOptions,
    mutationFn: async (intent) => {
      if (intent === 'save') {
        const result = await command('save_capture_handoff', { id: entry.id, private: privateCapture }, isCaptureResult)
        onSaved?.(result)
        await client.invalidateQueries({ queryKey: captureKey })
      } else {
        await command('discard_capture_handoff', { id: entry.id }, isNull)
      }
    },
    onSettled: () => client.invalidateQueries({ queryKey: handoffKey }),
  })
  return <Dialog title="Review shared capture" onClose={() => { if (!action.isPending) onLater() }}
    actions={<>
      <Button disabled={action.isPending} onClick={onLater} autoFocus>Review later</Button>
      <Button disabled={action.isPending} onClick={() => action.mutate('discard')}>Discard</Button>
      <Button className="primary" disabled={action.isPending} onClick={() => action.mutate('save')}>Save to Inbox</Button>
    </>}>
    <p className="muted small">
      {entry.sender === 'browser' ? 'Shared from a browser' : 'Shared from the macOS Share menu'}
      {remaining > 1 && ` · ${remaining} pending captures`}
    </p>
    {entry.text && <p className="capture-handoff-content">{entry.text}</p>}
    {entry.url && <p className="capture-handoff-content" dir="ltr">{entry.url}</p>}
    <label className="check-row">
      Private capture
      <input type="checkbox" disabled={action.isPending} checked={privateCapture}
        onChange={event => setPrivateCapture(event.currentTarget.checked)} />
    </label>
    {action.error && <p className="field-error" role="alert">{captureMessage(action.error)}</p>}
  </Dialog>
}

export function ExternalCaptureReview() {
  const client = useQueryClient()
  const query = useQuery({
    ...localReadOptions,
    queryKey: handoffKey,
    queryFn: () => command('get_capture_handoffs', undefined, isHandoffs),
    enabled: isTauri(),
  })
  const [later, setLater] = useState<string>()
  const [saved, setSaved] = useState<CaptureResult>()
  useEffect(() => {
    if (!isTauri()) return
    let disposed = false
    let remove: (() => void) | undefined
    const refresh = () => { void client.invalidateQueries({ queryKey: handoffKey }) }
    void getCurrentWebviewWindow().listen('homebase://capture-handoff', refresh).then(unlisten => {
      if (disposed) unlisten()
      else {
        remove = unlisten
        refresh()
      }
    }).catch(() => { /* Focus refresh still reconciles the queue. */ })
    return () => { disposed = true; remove?.() }
  }, [client])
  const entry = query.data?.[0]
  if (!entry) return saved ? <aside className="capture-handoff-reminder" aria-label="Shared capture saved">
    <span role="status">Saved to Inbox.{saved.duplicate && ' A similar capture already exists.'}</span>
    <a href={href('inbox', saved.item.id)} onClick={() => setSaved(undefined)}>Open capture</a>
    <Button onClick={() => setSaved(undefined)}>Dismiss</Button>
  </aside> : null
  if (later === entry.id) return <aside className="capture-handoff-reminder" aria-label="Pending capture review">
    <Button onClick={() => setLater(undefined)}>Review shared capture</Button>
    <a href={href('inbox')}>Open Inbox</a>
  </aside>
  return <HandoffDialog key={entry.id} entry={entry} remaining={query.data?.length ?? 1}
    onLater={() => setLater(entry.id)} onSaved={setSaved} />
}

// Owner: Agent B. Mounted in Settings; configures the global capture shortcut.
// Registration happens natively: a refused shortcut is reported and the
// previous working shortcut stays active.
import { useState, type FormEvent, type KeyboardEvent } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { CaptureError } from './client'
import { acceleratorFromKey, acceleratorLabel, type ShortcutStatus } from './contracts'
import { useShortcut, useUpdateShortcut } from './query'
import './capture.css'

export const DEFAULT_ACCELERATOR = 'CommandOrControl+Shift+Space'

export function shortcutMessage(error: CaptureError): string | undefined {
  if (error.code === 'conflict' && error.field === 'accelerator')
    return 'macOS or another app refused this shortcut. Choose a different one; your previous shortcut still works.'
  if (error.code === 'validation') return 'Use Command, Control or Option with one letter, number, function key or Space.'
  if (error.code === 'conflict') return 'The shortcut changed in another window. Reload to see the saved value.'
}

function ShortcutForm({ saved }: { saved: ShortcutStatus }) {
  const [draft, setDraft] = useState({ enabled: saved.enabled, accelerator: saved.accelerator })
  const [recording, setRecording] = useState(false)
  const [status, setStatus] = useState('')
  const update = useUpdateShortcut()
  const changed = draft.enabled !== saved.enabled || draft.accelerator !== saved.accelerator
  const notRegistered = saved.enabled && saved.active !== saved.accelerator
  const message = update.error && shortcutMessage(update.error)

  const edit = (patch: Partial<typeof draft>) => { setDraft(current => ({ ...current, ...patch })); setStatus(''); update.reset() }

  function record(event: KeyboardEvent<HTMLButtonElement>) {
    if (!recording) return
    event.preventDefault()
    if (event.key === 'Escape') { setRecording(false); return }
    if (['Meta', 'Control', 'Alt', 'Shift'].includes(event.key)) return
    const accelerator = acceleratorFromKey(event.nativeEvent)
    if (accelerator) { edit({ accelerator }); setRecording(false) }
    else setStatus('Include Command, Control or Option, plus one key.')
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    if (!changed || update.isPending) return
    update.mutate({ ...draft, expectedRevision: saved.revision }, {
      onSuccess: next => {
        setDraft({ enabled: next.enabled, accelerator: next.accelerator })
        setStatus(next.enabled ? `Quick Capture opens with ${acceleratorLabel(next.accelerator)}.` : 'Global shortcut turned off.')
      },
    })
  }

  return <form onSubmit={submit}>
    <fieldset disabled={update.isPending}>
      <legend>Quick Capture shortcut</legend>
      <p className="muted">Open Quick Capture from any app while Homebase is running. It doesn’t work after you quit Homebase.</p>
      <label className="check-row">
        <span>Enable global shortcut</span>
        <input type="checkbox" checked={draft.enabled} onChange={event => edit({ enabled: event.currentTarget.checked })} />
      </label>
      <div className="shortcut-row">
        <button type="button" className={`button shortcut-recorder${recording ? ' recording' : ''}`} disabled={!draft.enabled}
          aria-label={recording ? 'Press the new shortcut, or Escape to cancel' : `Shortcut ${draft.accelerator}. Press to record a new one`}
          onClick={() => { setRecording(true); setStatus('') }} onKeyDown={record} onBlur={() => setRecording(false)}>
          {recording ? 'Press keys…' : <kbd>{acceleratorLabel(draft.accelerator)}</kbd>}
        </button>
        <Button disabled={!draft.enabled || draft.accelerator === DEFAULT_ACCELERATOR}
          onClick={() => edit({ accelerator: DEFAULT_ACCELERATOR })}>Use default</Button>
      </div>
      {notRegistered && !changed && <p className="field-error" role="alert">
        {saved.active
          ? `${acceleratorLabel(saved.accelerator)} isn’t registered; ${acceleratorLabel(saved.active)} still opens Quick Capture.`
          : `${acceleratorLabel(saved.accelerator)} couldn’t be registered. Another app may be using it; choose a different shortcut.`}
      </p>}
    </fieldset>
    {update.error && (message ? <div className="notice"><p role="alert">{message}</p></div> : <ErrorNotice error={update.error} />)}
    <div className="form-actions">
      <Button type="submit" className="primary" disabled={!changed || update.isPending}>{update.isPending ? 'Saving…' : 'Save shortcut'}</Button>
      {changed && <Button onClick={() => edit({ enabled: saved.enabled, accelerator: saved.accelerator })}>Discard</Button>}
      <span className="muted" role="status">{status}</span>
    </div>
  </form>
}

export default function ShortcutSettings() {
  const query = useShortcut()
  return <Card className="shortcut-settings">
    {query.data ? <ShortcutForm key={query.data.revision} saved={query.data} />
      : query.error ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p className="muted" role="status">Loading shortcut…</p>}
  </Card>
}

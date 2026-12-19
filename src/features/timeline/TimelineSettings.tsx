// Settings → Activity and timeline (owner: Agent P, M5). Per-kind recording
// toggles under the global Record activity setting. Mounted by the lead in
// SettingsPage with `<TimelineSettings />`. Turning a kind off affects new
// events only; existing history stays until the user hides or deletes it.
import { useState } from 'react'
import { href } from '../../app/routes'
import { Button, Card, ErrorNotice } from '../../components/ui'
import type { Group, KindPolicy, PolicyUpdate, TimelineSettings as Saved } from './contracts'
import { groupLabels, timelineMessage } from './logic'
import { useTimelineSettings, useUpdateTimelineSettings } from './query'
import './timeline.css'

type Draft = Record<string, boolean>

export const draftOf = (saved: Saved): Draft => Object.fromEntries(saved.kinds.map(kind => [kind.eventType, kind.recording]))

/** Only the kinds whose choice differs from the saved policy. */
export function changesOf(saved: Saved, draft: Draft): PolicyUpdate['kinds'] {
  return saved.kinds.filter(kind => draft[kind.eventType] !== undefined && draft[kind.eventType] !== kind.recording)
    .map(kind => ({ eventType: kind.eventType, recording: draft[kind.eventType] }))
}

export function groupKinds(kinds: KindPolicy[]): [Group, KindPolicy[]][] {
  const grouped = new Map<Group, KindPolicy[]>()
  for (const kind of kinds) grouped.set(kind.group, [...(grouped.get(kind.group) ?? []), kind])
  return [...grouped]
}

function Form({ saved }: { saved: Saved }) {
  const update = useUpdateTimelineSettings()
  const [draft, setDraft] = useState<Draft>()
  const [status, setStatus] = useState('')
  const shown = draft ?? draftOf(saved)
  const changes = changesOf(saved, shown)
  const message = timelineMessage(update.error)

  function toggle(eventType: string, recording: boolean) {
    update.reset()
    setStatus('')
    setDraft({ ...shown, [eventType]: recording })
  }
  function setAll(recording: boolean) {
    update.reset()
    setStatus('')
    setDraft(Object.fromEntries(saved.kinds.map(kind => [kind.eventType, recording])))
  }
  function save() {
    if (changes.length === 0 || update.isPending) return
    update.mutate({ expectedRevision: saved.revision, kinds: changes }, {
      onSuccess: () => { setDraft(undefined); setStatus('Activity choices saved. They apply to new activity from now on.') },
      onError: error => { if (error.code === 'conflict') setDraft(undefined) },
    })
  }

  return <fieldset disabled={update.isPending}>
    <legend>Activity and timeline</legend>
    <p className="muted">Choose which moments Homebase records in your <a href={href('timeline')}>timeline</a>.
      Nothing is recorded outside Homebase, and private notes, captures and journal entries never show their text.</p>
    {!saved.recordActivity && <p className="notice small" role="status">
      Record activity is off, so nothing is recorded. Turn it on under Activity history; these choices apply once it is on.</p>}
    <div className="form-actions">
      <Button onClick={() => setAll(true)}>Record all</Button>
      <Button onClick={() => setAll(false)}>Record none</Button>
    </div>
    <div className="timeline-settings-groups">
      {groupKinds(saved.kinds).map(([group, kinds]) => <fieldset key={group} className="timeline-settings-group">
        <legend>{groupLabels[group]}</legend>
        {kinds.map(kind => <label key={kind.eventType} className="check-row">
          <span>{kind.label}</span>
          <input type="checkbox" checked={shown[kind.eventType] ?? kind.recording}
            onChange={event => toggle(kind.eventType, event.currentTarget.checked)} />
        </label>)}
      </fieldset>)}
    </div>
    <p className="muted small">Turning a kind off stops new entries only. To remove past entries, hide or delete them in the timeline.</p>
    {update.error && (message ? <p className="notice" role="alert">{message}</p> : <ErrorNotice error={update.error} />)}
    <div className="form-actions">
      <Button className="primary" disabled={changes.length === 0} onClick={save}>{update.isPending ? 'Saving…' : 'Save activity choices'}</Button>
      {changes.length > 0 && <Button onClick={() => { setDraft(undefined); update.reset() }}>Discard changes</Button>}
      {status && <span className="muted small" role="status">{status}</span>}
    </div>
  </fieldset>
}

export default function TimelineSettings() {
  const query = useTimelineSettings()
  return <Card>
    {query.data ? <Form saved={query.data} />
      : query.error ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
        : <p role="status" className="muted">Loading activity settings…</p>}
  </Card>
}

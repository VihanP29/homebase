// Settings → Recommendations (owner: Agent M). Mounted by the lead in
// SettingsPage with `<RecommendationSettings />`.
import { useState } from 'react'
import { Button, Card, ErrorNotice } from '../../components/ui'
import { categories, frequencies, type Category, type RecommendationSettings as Saved, type SettingsUpdate } from './contracts'
import { useHiddenRecommendations, useRecommendationSettings, useResetHistory, useRestoreRecommendation, useUpdateRecommendationSettings } from './query'
import { categoryLabels, frequencyLabels } from './rules'
import './freetime.css'

type Draft = Omit<SettingsUpdate, 'expectedRevision'>

export const draftOf = (saved: Saved): Draft => ({
  enabled: saved.enabled, frequency: saved.frequency, cooldownDays: saved.cooldownDays,
  excludedCategories: [...saved.excludedCategories].sort(),
})

export const draftChanged = (saved: Saved, draft: Draft) =>
  JSON.stringify(draftOf(saved)) !== JSON.stringify({ ...draft, excludedCategories: [...draft.excludedCategories].sort() })

export const validCooldown = (days: number) => Number.isInteger(days) && days >= 1 && days <= 365

export function toggleCategory(list: Category[], category: Category, excluded: boolean): Category[] {
  const without = list.filter(item => item !== category)
  return excluded ? [...without, category].sort() : without
}

function HiddenList() {
  const query = useHiddenRecommendations()
  const restore = useRestoreRecommendation()
  if (!query.data) return query.error
    ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
    : <p role="status" className="muted small">Loading hidden items…</p>
  if (query.data.length === 0) return <p className="muted small">Nothing is hidden.</p>
  return <ul className="ft-hidden-list">
    {query.data.map(item => <li key={`${item.entity.entityType}:${item.entity.entityId}`}>
      <span>{item.title ?? 'A removed item'}
        <span className="small muted"> · {item.kind === 'experienced' ? 'experienced' : item.kind === 'hidden' ? 'hidden' : 'no longer relevant'}</span></span>
      {item.title !== null && <Button disabled={restore.isPending} onClick={() => restore.mutate(item.entity)}>Bring back</Button>}
    </li>)}
    {restore.error && <li role="alert" className="danger-text small">That item couldn’t be brought back. Try again.</li>}
  </ul>
}

function Form({ saved }: { saved: Saved }) {
  const update = useUpdateRecommendationSettings()
  const reset = useResetHistory()
  const [draft, setDraft] = useState<Draft>()
  const [status, setStatus] = useState('')
  const [confirming, setConfirming] = useState(false)
  const [clearDismissals, setClearDismissals] = useState(false)
  const [showHidden, setShowHidden] = useState(false)
  const shown = draft ?? draftOf(saved)
  const changed = draft !== undefined && draftChanged(saved, draft)
  const valid = validCooldown(shown.cooldownDays)

  function edit(patch: Partial<Draft>) {
    update.reset()
    setStatus('')
    setDraft({ ...shown, ...patch })
  }

  function save() {
    if (!changed || !valid) return
    update.mutate({ ...shown, expectedRevision: saved.revision }, {
      onSuccess: () => { setDraft(undefined); setStatus('Recommendation settings saved.') },
    })
  }

  function confirmReset() {
    reset.mutate({ clearDismissals }, {
      onSuccess: result => {
        setConfirming(false)
        setClearDismissals(false)
        setDraft(undefined)
        setStatus(result.removed === 0 ? 'There was no history to reset.'
          : `History reset. ${clearDismissals ? 'Hidden items can be suggested again.' : 'Hidden items stay hidden.'}`)
      },
    })
  }

  return <fieldset disabled={update.isPending || reset.isPending}>
    <legend>Recommendations</legend>
    <p className="muted">Free-Time Mode and Rediscover suggest things you saved, using simple rules on this Mac. Nothing leaves your device.</p>
    <label className="check-row">
      <span>Suggest things to do and resurface forgotten items</span>
      <input type="checkbox" checked={shown.enabled} onChange={event => edit({ enabled: event.currentTarget.checked })} />
    </label>
    <fieldset className="ft-settings-group" disabled={!shown.enabled}>
      <legend>How often forgotten items come back</legend>
      {frequencies.map(frequency => <label key={frequency} className="ft-radio">
        <input type="radio" name="recommendation-frequency" checked={shown.frequency === frequency}
          onChange={() => edit({ frequency })} />
        <span>{frequencyLabels[frequency].label} <span className="small muted">{frequencyLabels[frequency].detail}</span></span>
      </label>)}
    </fieldset>
    <label className="ft-field ft-cooldown">
      <span>Rest an item you passed on or saved for later for</span>
      <span><input type="number" min={1} max={365} step={1} disabled={!shown.enabled} aria-invalid={!valid}
        value={Number.isFinite(shown.cooldownDays) ? shown.cooldownDays : ''}
        onChange={event => edit({ cooldownDays: event.target.value === '' ? NaN : Number(event.target.value) })} /> days</span>
      {!valid && <span className="danger-text small">Enter a whole number of days from 1 to 365.</span>}
    </label>
    <fieldset className="ft-settings-group" disabled={!shown.enabled}>
      <legend>Never suggest</legend>
      <div className="ft-category-grid">
        {categories.map(category => <label key={category} className="ft-check">
          <input type="checkbox" checked={shown.excludedCategories.includes(category)}
            onChange={event => edit({ excludedCategories: toggleCategory(shown.excludedCategories, category, event.currentTarget.checked) })} />
          {categoryLabels[category]}
        </label>)}
      </div>
    </fieldset>
    <div className="form-actions">
      <Button className="primary" disabled={!changed || !valid} onClick={save}>{update.isPending ? 'Saving…' : 'Save recommendation settings'}</Button>
      {draft && <Button onClick={() => { setDraft(undefined); update.reset() }}>Discard</Button>}
      <span className="muted" role="status">{status}</span>
    </div>
    {update.error && <ErrorNotice error={update.error}>
      {update.error.code === 'conflict' && <Button onClick={() => { setDraft(undefined); update.reset() }}>Load saved settings</Button>}
    </ErrorNotice>}

    <div className="ft-settings-section">
      <p><strong>History</strong></p>
      <p className="muted small">Resetting forgets what was shown, started, saved for later or snoozed.
        {saved.historyResetAt !== null && ` Last reset ${new Date(saved.historyResetAt).toLocaleDateString()}.`}</p>
      {confirming ? <div className="ft-confirm" role="group" aria-label="Confirm reset">
        <label className="ft-check"><input type="checkbox" checked={clearDismissals}
          onChange={event => setClearDismissals(event.currentTarget.checked)} />
          Also forget hidden, no-longer-relevant and experienced items</label>
        <div className="form-actions">
          <Button className="danger" onClick={confirmReset}>{reset.isPending ? 'Resetting…' : 'Reset history'}</Button>
          <Button onClick={() => { setConfirming(false); setClearDismissals(false) }}>Cancel</Button>
        </div>
      </div> : <Button onClick={() => setConfirming(true)}>Reset recommendation history…</Button>}
      {reset.error && <ErrorNotice error={reset.error} />}
    </div>
    <div className="ft-settings-section">
      <p><strong>Hidden items</strong> <span className="muted small">({saved.dismissedCount})</span></p>
      <Button aria-expanded={showHidden} onClick={() => setShowHidden(open => !open)}>{showHidden ? 'Hide list' : 'Show hidden items'}</Button>
      {showHidden && <HiddenList />}
    </div>
  </fieldset>
}

export default function RecommendationSettings() {
  const query = useRecommendationSettings()
  return <Card className="ft-settings">
    {query.data ? <Form saved={query.data} /> : query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p className="muted" role="status">Loading recommendation settings…</p>}
  </Card>
}

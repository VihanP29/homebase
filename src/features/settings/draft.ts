import type { Settings } from '../../lib/contracts'

export function resolveSettingsDraft(saved: Settings, draft?: Settings) {
  if (!draft) return { displayed: saved, changed: false, conflict: false, reconciled: false }

  const changed = draft.theme !== saved.theme || draft.recordActivity !== saved.recordActivity
  const reconciled = !changed && saved.revision > draft.revision
  return {
    displayed: reconciled ? saved : draft,
    changed,
    conflict: changed && saved.revision !== draft.revision,
    reconciled,
  }
}

import { useState } from 'react'
import { Button } from '../../components/ui'
import type { Loaded, WidgetConfig } from '../../widgets/catalog'
import { TitleField } from '../../widgets/common'

/**
 * Per-type configuration form. The candidate is validated by the type's
 * registry decoder; Save stays disabled until it decodes.
 */
export function ConfigureDialogBody({ loaded, onSave, onCancel }: {
  loaded: Loaded; onSave: (config: WidgetConfig) => void; onCancel: () => void
}) {
  const [candidate, setCandidate] = useState<WidgetConfig>(loaded.config)
  const decoded = loaded.type.decode(loaded.type.version, candidate)
  return <>
    <div className="home-config-fields">
      {loaded.type.renderSettings
        ? loaded.type.renderSettings(candidate, setCandidate)
        : <TitleField value={candidate.title} onChange={title => setCandidate({ ...candidate, title })} />}
    </div>
    {!decoded && <p className="w-field-error" role="alert">Fix the highlighted values to save.</p>}
    <div className="form-actions home-dialog-actions">
      <Button onClick={onCancel}>Cancel</Button>
      <Button className="primary" disabled={!decoded} onClick={() => decoded && onSave(decoded)}>Apply</Button>
    </div>
  </>
}

import { Button, Card, ErrorNotice } from '../../components/ui'
import type { Settings } from './contracts'
import { useFinanceAction, useFinanceSettings } from './query'
import './finance.css'

function Form({ settings }: { settings: Settings }) {
  const mutation = useFinanceAction()
  return <form className="finance-form" onSubmit={event => {
    event.preventDefault()
    const data = new FormData(event.currentTarget)
    mutation.mutate({ action: 'update_settings', request: {
      defaultCurrency: String(data.get('currency')).toUpperCase(),
      hideAmountsOnHome: data.has('hideAmounts'),
      expectedRevision: settings.revision,
    } })
  }}>
    <label>Default currency<input name="currency" maxLength={3} minLength={3} pattern="[A-Za-z]{3}" required defaultValue={settings.defaultCurrency} /></label>
    <label className="finance-check finance-wide"><input name="hideAmounts" type="checkbox" defaultChecked={settings.hideAmountsOnHome} /> Hide amounts on Home</label>
    {mutation.error && <div className="finance-wide"><ErrorNotice error={mutation.error} /></div>}
    <div className="finance-wide form-actions"><Button type="submit" className="primary" disabled={mutation.isPending}>
      {mutation.isPending ? 'Saving…' : 'Save finance preferences'}
    </Button></div>
  </form>
}

export function FinanceSettings() {
  const query = useFinanceSettings()
  return <Card>
    <h2>Finance</h2>
    {query.data ? <Form key={query.data.revision} settings={query.data} /> : query.error
      ? <ErrorNotice error={query.error}><Button onClick={() => void query.refetch()}>Retry</Button></ErrorNotice>
      : <p role="status">Loading finance preferences…</p>}
  </Card>
}

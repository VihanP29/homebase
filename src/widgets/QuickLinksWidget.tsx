import { useState, type FormEvent } from 'react'
import { Button, ErrorNotice } from '../components/ui'
import type { CommandError } from '../lib/contracts'
import { openExternal } from '../lib/native'
import { TitleField } from './common'
import { MAX_QUICK_LINKS, validLinkLabel, validLinkUrl, type QuickLink, type QuickLinksConfig, type WidgetSettingsProps, type WidgetViewProps } from './registry'

/** Adds a scheme when the user typed a bare host, e.g. "example.com". */
export function normalizeUrl(value: string): string {
  const trimmed = value.trim()
  return /^[a-z][a-z0-9+.-]*:/i.test(trimmed) ? trimmed : `https://${trimmed}`
}

export const hostOf = (url: string) => { try { return new URL(url).host } catch { return url } }

function LinkForm({ onAdd, disabled }: { onAdd: (link: QuickLink) => void; disabled?: boolean }) {
  const [label, setLabel] = useState('')
  const [url, setUrl] = useState('')
  const [touched, setTouched] = useState(false)
  const normalized = normalizeUrl(url)
  const urlValid = url.trim() !== '' && validLinkUrl(normalized)
  const labelValue = label.trim() || hostOf(normalized)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    setTouched(true)
    if (!urlValid || !validLinkLabel(labelValue)) return
    onAdd({ label: labelValue.slice(0, 60), url: normalized })
    setLabel(''); setUrl(''); setTouched(false)
  }
  return <form className="w-link-form" onSubmit={submit}>
    <input aria-label="Link address" placeholder="https://…" value={url} maxLength={2048} disabled={disabled}
      aria-invalid={touched && !urlValid} onChange={event => setUrl(event.target.value)} />
    <input aria-label="Link label (optional)" placeholder="Label" value={label} maxLength={60} disabled={disabled}
      onChange={event => setLabel(event.target.value)} />
    <Button type="submit" disabled={disabled || url.trim() === ''}>Add link</Button>
    {touched && !urlValid && <p className="w-field-error" role="alert">Enter a web address starting with http:// or https://.</p>}
  </form>
}

/** Saved web links opened in the default browser through the native command. */
export function QuickLinksWidget({ config, onConfigChange }: WidgetViewProps<QuickLinksConfig>) {
  const [error, setError] = useState<CommandError | null>(null)
  const [adding, setAdding] = useState(false)
  const open = (url: string) => {
    setError(null)
    openExternal(url).catch((failure: CommandError) => setError(failure))
  }
  const full = config.links.length >= MAX_QUICK_LINKS
  return <>
    {config.links.length === 0 ? <p className="muted">No links yet. Add sites you open often.</p>
      : <ul className="w-links">
        {config.links.map((link, index) => <li key={`${index}-${link.url}`}>
          <button type="button" className="w-link" onClick={() => open(link.url)} title={link.url}>
            <span>{link.label}</span><span className="muted small">{hostOf(link.url)}</span>
          </button>
          {onConfigChange && <Button className="w-icon" aria-label={`Remove link ${link.label}`}
            onClick={() => onConfigChange({ ...config, links: config.links.filter((_, i) => i !== index) })}>×</Button>}
        </li>)}
      </ul>}
    {error && <ErrorNotice error={error}><Button onClick={() => setError(null)}>Dismiss</Button></ErrorNotice>}
    {onConfigChange && (adding || config.links.length === 0
      ? full ? <p className="muted small">You can keep up to {MAX_QUICK_LINKS} links.</p>
        : <LinkForm onAdd={link => { onConfigChange({ ...config, links: [...config.links, link] }); setAdding(false) }} />
      : !full && <Button className="w-add" onClick={() => setAdding(true)}>+ Add link</Button>)}
  </>
}

export function QuickLinksSettings({ config, onChange }: WidgetSettingsProps<QuickLinksConfig>) {
  return <>
    <TitleField value={config.title} onChange={title => onChange({ ...config, title })} />
    <fieldset className="w-field">
      <legend>Links ({config.links.length} of {MAX_QUICK_LINKS})</legend>
      {config.links.length > 0 && <ul className="w-links">
        {config.links.map((link, index) => <li key={`${index}-${link.url}`}>
          <span className="w-link-static"><span>{link.label}</span><span className="muted small">{hostOf(link.url)}</span></span>
          <Button className="w-icon" aria-label={`Move ${link.label} up`} disabled={index === 0}
            onClick={() => { const links = config.links.slice(); [links[index - 1], links[index]] = [links[index], links[index - 1]]; onChange({ ...config, links }) }}>↑</Button>
          <Button className="w-icon" aria-label={`Remove link ${link.label}`}
            onClick={() => onChange({ ...config, links: config.links.filter((_, i) => i !== index) })}>×</Button>
        </li>)}
      </ul>}
      {config.links.length < MAX_QUICK_LINKS && <LinkForm onAdd={link => onChange({ ...config, links: [...config.links, link] })} />}
    </fieldset>
  </>
}

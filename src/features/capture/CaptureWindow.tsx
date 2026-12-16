// Owner: Agent B. Rendered by main.tsx when the page loads with ?window=capture.
// The native shell creates this window hidden and shows it from the global
// shortcut or the main window; closing or Esc hides it, keeping any draft.
import { useEffect, useRef, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { captureClient } from './client'
import { CaptureForm } from './CaptureForm'
import { useCaptureEvents } from './query'

export default function CaptureWindow() {
  const input = useRef<HTMLTextAreaElement>(null)
  const [prefill, setPrefill] = useState<{ text: string; key: number }>()
  const [hideError, setHideError] = useState(false)
  useCaptureEvents()

  useEffect(() => {
    // The capture window follows the system appearance.
    document.documentElement.dataset.theme = 'system'
    document.title = 'Quick Capture · Homebase'
    input.current?.focus()
    if (!isTauri()) return
    let disposed = false
    let remove: (() => void) | undefined
    getCurrentWebviewWindow().listen<{ text: string | null }>('homebase://capture-opened', ({ payload }) => {
      setPrefill({ text: payload?.text ?? '', key: Date.now() })
      window.setTimeout(() => input.current?.focus(), 0)
    }).then(unlisten => {
      if (disposed) unlisten()
      else remove = unlisten
    }).catch(() => { /* The window still works; focus falls back to click. */ })
    return () => { disposed = true; remove?.() }
  }, [])

  const hide = () => {
    setHideError(false)
    captureClient.hideWindow().catch(() => setHideError(true))
  }

  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) { event.preventDefault(); hide() }
    }
    window.addEventListener('keydown', escape)
    return () => window.removeEventListener('keydown', escape)
  }, [])

  return <main className="capture-window">
    <header className="capture-header">
      <h1><span className="capture-dot" aria-hidden="true" />Quick Capture</h1>
      <span className="muted small">Enter saves · Shift+Enter new line · Esc closes</span>
    </header>
    <CaptureForm source="quick_capture" classify showTags inputRef={input} prefill={prefill}
      onSaved={(_result, duplicate) => { if (!duplicate) window.setTimeout(hide, 900) }} />
    {hideError && <p className="field-error" role="alert">Couldn’t close the window. Use the window’s close button.</p>}
  </main>
}
